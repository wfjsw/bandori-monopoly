//! A warm pool of `rules-worker` processes.
//!
//! Workers are long-running and hold no match state between requests -- every
//! request carries the whole match -- so any worker can serve any room, there is
//! nothing to synchronise, and N processes give N-way parallelism. The pool
//! keeps them warm, hands each call to one, and restarts one that dies or
//! overruns its deadline.
//!
//! [`Pool::call`] is **blocking**. On the async runtime that means going through
//! `tokio::task::spawn_blocking` (see `state.rs`: critical sections are short and
//! never await). The deadline is what keeps a wedged worker from holding a room
//! lock forever -- it is killed and replaced instead.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use game_core::data::GameData;
use game_core::engine::CardRules;
use game_core::msg::Msg;
use game_core::net::{NetMessage, RoomMember};
use game_core::scoring::ScoreWeights;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// How long one round-trip may take before the worker is treated as wedged.
/// A routine replay from a snapshot re-runs every seat's earlier hooks, so a
/// late prompt in a ten-seat event card can take several seconds while the
/// state is large; 5 s killed those attempts before [`crate::room::MatchHandle`]
/// could store the result. Kept below [`crate::store::LOCK_TTL_MS`].
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// One round-trip of the state-cache protocol over `exchange`: the body moves
/// out of `req` and is put back only when the responder needs it (a cold
/// entry, or a named state it missed). `cached` is the pair this worker was
/// last known to hold; the returned pair is what it holds after the call, or
/// `None` when the op named no state and returned none. Kept apart from
/// [`Worker`] so the wire shape is testable without a child process.
fn exchange_cached(
    cached: Option<(u64, usize)>,
    mut req: Value,
    mut exchange: impl FnMut(&Value) -> Result<Value, String>,
) -> Result<(Value, Option<(u64, usize)>), String> {
    // The body moves out instead of being copied: it is the bulk of every
    // frame. A non-object request, or a non-string `state`, is sent as-is.
    let mut body = match req.as_object_mut().and_then(|o| o.remove("state")) {
        Some(Value::String(s)) => Some(s),
        Some(other) => {
            if let Some(obj) = req.as_object_mut() {
                obj.insert("state".into(), other);
            }
            None
        }
        None => None,
    };
    let mut hit = false;
    let mut cached_after = None;
    if let Some(state) = &body {
        let hash = game_core::record::fnv1a64(state.as_bytes());
        let len = state.len();
        if let Some(obj) = req.as_object_mut() {
            obj.insert("stateHash".into(), json!(hash));
            obj.insert("stateLen".into(), json!(len));
        }
        hit = cached == Some((hash, len));
        cached_after = Some((hash, len));
    }
    let restore = |req: &mut Value, body: &mut Option<String>| {
        if let (Some(state), Some(obj)) = (body.take(), req.as_object_mut()) {
            obj.insert("state".into(), Value::String(state));
        }
    };
    let mut resp = if hit {
        exchange(&req)?
    } else {
        restore(&mut req, &mut body);
        exchange(&req)?
    };
    if hit && resp.get("ok").and_then(Value::as_bool) == Some(false) {
        let miss = matches!(
            resp.get("error").and_then(Value::as_str),
            Some("state cache miss") | Some("state cache empty")
        );
        if miss {
            restore(&mut req, &mut body);
            resp = exchange(&req)?;
        }
    }
    // What the process holds after this call: the state it returned, else
    // the one it was sent (a read-only op keeps it). An op with no state at
    // all (`info`, the mount-time stamp) leaves the pair untouched. Prefer the
    // pair returned by a current worker; older workers need one local FNV pass.
    if let Some(s) = resp.get("state").and_then(Value::as_str) {
        let len = s.len();
        let hash = resp.get("stateHash").and_then(Value::as_u64);
        let returned_len = resp
            .get("stateLen")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok());
        cached_after = match (hash, returned_len) {
            (Some(hash), Some(returned_len)) if returned_len == len => Some((hash, len)),
            _ => Some((game_core::record::fnv1a64(s.as_bytes()), len)),
        };
    }
    Ok((resp, cached_after))
}

/// One worker process plus the reader thread that owns its stdout.
struct Worker {
    child: Child,
    stdin: ChildStdin,
    /// Lines from the reader thread. The sender drops on exit, which is how a
    /// dead worker is noticed (`RecvTimeoutError::Disconnected`).
    rx: Receiver<String>,
    /// `(fnv1a64, len)` of the state this worker already holds, so the next
    /// request for the same blob sends the pair instead of the blob. Reset on
    /// spawn: the new process holds nothing.
    cached: Option<(u64, usize)>,
}

impl Worker {
    fn spawn(
        exe: &std::path::Path,
        data: &std::path::Path,
        rules: &std::path::Path,
    ) -> Result<Self, String> {
        let mut child = Command::new(exe)
            .arg("--data")
            .arg(data)
            .arg("--rules")
            .arg(rules)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("spawn {}: {e}", exe.display()))?;
        let stdin = child.stdin.take().ok_or("worker has no stdin")?;
        let stdout = child.stdout.take().ok_or("worker has no stdout")?;
        let (tx, rx) = mpsc::channel();
        // The reader thread lives as long as the worker; it exits on EOF, which
        // drops `tx` and closes the channel.
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(l) => {
                        if tx.send(l).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            rx,
            cached: None,
        })
    }

    /// Write one request, read one response. Errors mean the worker is unusable.
    fn exchange(&mut self, req: &Value, timeout: Duration) -> Result<Value, String> {
        let line = serde_json::to_string(req).map_err(|e| e.to_string())?;
        writeln!(self.stdin, "{line}").map_err(|e| format!("write: {e}"))?;
        self.stdin.flush().map_err(|e| format!("flush: {e}"))?;
        let resp = self.rx.recv_timeout(timeout).map_err(|e| match e {
            RecvTimeoutError::Timeout => format!("worker did not answer within {timeout:?}"),
            RecvTimeoutError::Disconnected => "worker exited".to_string(),
        })?;
        serde_json::from_str(&resp).map_err(|e| format!("bad worker response: {e}"))
    }

    /// One round-trip with the state-cache protocol: the body is sent only
    /// when this worker does not already hold that exact string. A miss (the
    /// worker was respawned between the bookkeeping and the call) is retried
    /// once with the full body.
    fn roundtrip(&mut self, req: Value, timeout: Duration) -> Result<Value, String> {
        let cached = self.cached;
        let exchange = |req: &Value| self.exchange(req, timeout);
        let (resp, cached_after) = exchange_cached(cached, req, exchange)?;
        // No pair means the op named no state and returned none (`info`, the
        // mount-time stamp): the process still holds what it held before.
        if let Some(c) = cached_after {
            self.cached = Some(c);
        }
        Ok(resp)
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// One mutating round-trip: the new blob, the op's own value, the turn-boundary
/// checkpoint it crossed (if any), and whether the match has just ended.
#[derive(Debug, Clone)]
pub struct Out<T> {
    pub state: String,
    pub value: T,
    /// The worker's turn-boundary checkpoint: `{round, turn, hash}` at a turn boundary.
    pub checkpoint: Option<Checkpoint>,
    pub ended: bool,
    /// False when the op left the state byte-identical (a no-op `anim_done`,
    /// a refused `act`): the caller skips the blob write.
    pub changed: bool,
    /// False when the op needs no record-log line. Only a no-op `anim_done`
    /// sets it: a refused `act` writes no state but must stay in the log --
    /// the replay re-runs it and flags a divergence if the outcome moved
    /// (`record.rs`, `Input::Act`).
    pub recorded: bool,
}

impl Out<()> {
    fn unit(v: Value) -> Result<Self, String> {
        let (state, checkpoint, ended) = split(&v)?;
        Ok(Self {
            state,
            value: (),
            checkpoint,
            ended,
            changed: true,
            recorded: true,
        })
    }
}

/// The worker's turn-boundary checkpoint. [`crate::store::Checkpoint`] is the same
/// thing once the server has filled in the input count and tick total.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub round: i32,
    pub turn: i32,
    pub hash: String,
}

fn split(v: &Value) -> Result<(String, Option<Checkpoint>, bool), String> {
    let state = v
        .get("state")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "worker returned no state".to_string())?;
    let checkpoint = match v.get("ckpt") {
        None | Some(Value::Null) => None,
        Some(c) => Some(serde_json::from_value(c.clone()).map_err(|e| format!("checkpoint: {e}"))?),
    };
    let ended = v.get("ended").and_then(Value::as_bool).unwrap_or(false);
    Ok((state, checkpoint, ended))
}

/// N warm workers, shared across rooms.
pub struct Pool {
    workers: Vec<Mutex<Option<Worker>>>,
    next: AtomicUsize,
    exe: PathBuf,
    data: PathBuf,
    rules: PathBuf,
    timeout: Duration,
    /// When set, requests run in this process through the same protocol the
    /// worker binary speaks. That is the tests, and a fallback when no worker
    /// binary is installed -- not the production path.
    local: Option<rules_worker::Ctx>,
    /// The engine stamp, cached after the first [`Pool::info`]. It names the
    /// worker binary's identity and is fixed for the life of this process, so
    /// the commit-reveal slot can bind it at room creation without a
    /// round-trip per room (`docs/FAIRNESS.md` §1.1).
    stamp: OnceLock<game_core::record::EngineStamp>,
}

impl Pool {
    /// Start `n` workers. `exe` is the `rules-worker` binary; `data`/`rules` are
    /// forwarded to it (they are the immutable game tables it loads once).
    pub fn start(n: usize, exe: PathBuf, data: PathBuf, rules: PathBuf) -> Arc<Self> {
        let n = n.max(1);
        let pool = Arc::new(Self {
            workers: (0..n).map(|_| Mutex::new(None)).collect(),
            next: AtomicUsize::new(0),
            exe,
            data,
            rules,
            timeout: DEFAULT_TIMEOUT,
            local: None,
            stamp: OnceLock::new(),
        });
        for slot in &pool.workers {
            *slot.lock().unwrap() = Worker::spawn(&pool.exe, &pool.data, &pool.rules).ok();
        }
        let live = pool
            .workers
            .iter()
            .filter(|w| w.lock().unwrap().is_some())
            .count();
        eprintln!("rules pool: {live}/{n} workers from {}", pool.exe.display());
        if live == 0 {
            eprintln!("WARNING: no rule workers started -- matches cannot run");
        }
        pool
    }

    /// The `rules-worker` binary next to this executable, or `BM_WORKER`.
    pub fn default_exe() -> PathBuf {
        if let Ok(p) = std::env::var("BM_WORKER") {
            return PathBuf::from(p);
        }
        let mut p = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
        p.pop();
        p.push(if cfg!(windows) {
            "rules-worker.exe"
        } else {
            "rules-worker"
        });
        p
    }

    /// The engine in this process -- no child workers. Tests and the fallback
    /// for a missing `rules-worker` binary use this; production uses [`Pool::start`].
    pub fn in_process(data: Arc<GameData>, rules: Arc<dyn CardRules>) -> Arc<Self> {
        Arc::new(Self {
            workers: vec![],
            next: AtomicUsize::new(0),
            exe: PathBuf::new(),
            data: PathBuf::new(),
            rules: PathBuf::new(),
            timeout: DEFAULT_TIMEOUT,
            local: Some(rules_worker::Ctx::new(data, rules)),
            stamp: OnceLock::new(),
        })
    }

    /// One round-trip. Blocking; see the module docs for why that is deliberate.
    pub fn call(&self, req: Value) -> Result<Value, String> {
        if let Some(ctx) = &self.local {
            let v = rules_worker::handle(ctx, req);
            return if v.get("ok").and_then(Value::as_bool) == Some(false) {
                Err(v
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("worker error")
                    .to_string())
            } else {
                Ok(v)
            };
        }
        let i = self.next.fetch_add(1, Ordering::Relaxed) % self.workers.len();
        let mut slot = self.workers[i].lock().unwrap();
        let out = match slot.as_mut() {
            Some(w) => w.roundtrip(req, self.timeout),
            None => Err("worker not running".to_string()),
        };
        match out {
            Ok(v) => {
                if v.get("ok").and_then(Value::as_bool) == Some(false) {
                    Err(v
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("worker error")
                        .to_string())
                } else {
                    Ok(v)
                }
            }
            Err(e) => {
                // Dead or wedged: throw it away and bring up a fresh one. The
                // caller retries; the match blob it holds is still valid.
                if let Some(w) = slot.as_mut() {
                    w.kill();
                }
                *slot = Worker::spawn(&self.exe, &self.data, &self.rules).ok();
                Err(e)
            }
        }
    }

    // -------------------------------------------------- typed operations
    //
    // Each is one request. `state` is `Match::save`; the `String` in the Ok is
    // the new blob the caller must store. Mutating ops come back as an [`Out`],
    // which also carries the turn-boundary checkpoint and the `ended` bit the
    // record log needs (`docs/REPLAY.md` §4).

    /// The engine's identity: the [`EngineStamp`] a record should be sealed
    /// with. From the worker's `info` op, so a worker binary and the in-process
    /// fallback report the same thing. Cached after the first call -- the
    /// stamp is the worker binary's identity and cannot change under a running
    /// pool.
    pub fn info(&self) -> Result<game_core::record::EngineStamp, String> {
        if let Some(s) = self.stamp.get() {
            return Ok(s.clone());
        }
        let v = self.call(json!({"op": "info"}))?;
        let s = v
            .get("stamp")
            .cloned()
            .ok_or_else(|| "worker returned no stamp".to_string())?;
        let s: game_core::record::EngineStamp =
            serde_json::from_value(s).map_err(|e| format!("stamp: {e}"))?;
        let _ = self.stamp.set(s.clone());
        Ok(s)
    }

    /// Build a match from the derived 256-bit seed (`docs/FAIRNESS.md`). The
    /// worker keys its ChaCha12 stream from `seed256`; the legacy `seed`
    /// field is no longer sent (a worker that only understands it is older
    /// than this scheme and must not run a fair match).
    ///
    /// Returns `(save, board)`: the match's opening `save()` blob and the tile
    /// table in force, which the record's `MatchSetup::board` must carry so a
    /// replay is self-contained.
    pub fn new_match(
        &self,
        members: &[RoomMember],
        seed256: [u8; 32],
        mode: i32,
        weights: &ScoreWeights,
        clock: game_core::clock::ClockSettings,
    ) -> Result<(String, Vec<game_core::data::TileData>), String> {
        let hex: String = seed256.iter().map(|b| format!("{b:02x}")).collect();
        let v = self.call(json!({"op": "new", "members": members, "seed256": hex, "mode": mode, "weights": weights, "clock": clock}))?;
        let state = v
            .get("state")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "worker returned no state".to_string())?;
        let board = match v.get("board") {
            None | Some(Value::Null) => Vec::new(),
            Some(b) => serde_json::from_value(b.clone()).map_err(|e| format!("board: {e}"))?,
        };
        Ok((state, board))
    }

    /// `Ok` on a rejected command too: the state is returned either way (a
    /// rejected command may still have moved the match). `value` is the `Msg`
    /// that rejected it, or `None`.
    pub fn act(
        &self,
        state: &str,
        member: i32,
        cmd: &NetMessage,
    ) -> Result<Out<Option<Msg>>, String> {
        let v = self.call(json!({"op": "act", "state": state, "member": member, "cmd": cmd}))?;
        let (state, checkpoint, ended) = split(&v)?;
        let err = match v.get("error") {
            None | Some(Value::Null) => None,
            Some(e) => Some(serde_json::from_value(e.clone()).map_err(|e| e.to_string())?),
        };
        // The worker compares the blob: an accepted no-op (an empty
        // `preselect`, a duplicate `end`) is `Ok` with an identical state just
        // like a refusal, so `err` alone is not the answer. Older workers sent
        // no field; assume the write then.
        let changed = v.get("changed").and_then(Value::as_bool).unwrap_or(true);
        Ok(Out {
            state,
            value: err,
            checkpoint,
            ended,
            changed,
            recorded: true,
        })
    }

    /// `value` is whether the match changed (`"changed"` in the reply).
    /// `value` is whether the match changed; the second half is the drive
    /// list for this state, so the tick loop does not need a second call.
    pub fn tick(&self, state: &str, dt: f32) -> Result<(Out<bool>, Vec<i32>), String> {
        let v = self.call(json!({"op": "tick", "state": state, "dt": dt}))?;
        let (state, checkpoint, ended) = split(&v)?;
        let changed = v.get("changed").and_then(Value::as_bool).unwrap_or(false);
        let drive = v
            .get("drive")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_i64)
                    .map(|n| n as i32)
                    .collect()
            })
            .unwrap_or_default();
        Ok((
            Out {
                state,
                value: changed,
                checkpoint,
                ended,
                // Always write: the hold budget moves every tick even when
                // the engine reports "unchanged" (see `Room::tick`).
                changed: true,
                recorded: true,
            },
            drive,
        ))
    }

    pub fn quick_start(&self, state: &str) -> Result<Out<()>, String> {
        let v = self.call(json!({"op": "quick_start", "state": state}))?;
        Out::unit(v)
    }

    /// `value` is whether the ack was accepted (it clears that seat from the
    /// clock hold). An accepted ack is the only variant that changes anything;
    /// a stale / foreign one leaves the blob byte-identical, so it carries
    /// `changed: false` / `recorded: false` and the server skips the write and
    /// the log line.
    pub fn anim_done(&self, state: &str, member: i32, seq: i32) -> Result<Out<bool>, String> {
        let v =
            self.call(json!({"op": "anim_done", "state": state, "member": member, "seq": seq}))?;
        let (state, checkpoint, ended) = split(&v)?;
        let released = v.get("released").and_then(Value::as_bool).unwrap_or(false);
        Ok(Out {
            state,
            value: released,
            checkpoint,
            ended,
            changed: released,
            recorded: released,
        })
    }

    /// `value` is whether the ack registered (a repeat / stale one is a no-op).
    pub fn order_ready(&self, state: &str, member: i32) -> Result<Out<bool>, String> {
        let v = self.call(json!({"op": "order_ready", "state": state, "member": member}))?;
        let (state, checkpoint, ended) = split(&v)?;
        let ready = v.get("ready").and_then(Value::as_bool).unwrap_or(false);
        Ok(Out {
            state,
            value: ready,
            checkpoint,
            ended,
            // `ready` is exactly "the flag moved": a repeat / foreign ack
            // leaves the blob identical and needs no log line.
            changed: ready,
            recorded: ready,
        })
    }

    pub fn finish(&self, state: &str) -> Result<Out<()>, String> {
        let v = self.call(json!({"op": "finish", "state": state}))?;
        Out::unit(v)
    }

    pub fn member_left(
        &self,
        state: &str,
        member: i32,
        can_return: bool,
    ) -> Result<Out<()>, String> {
        let v = self.call(
            json!({"op": "member_left", "state": state, "member": member, "canReturn": can_return}),
        )?;
        Out::unit(v)
    }

    pub fn member_back(&self, state: &str, member: i32) -> Result<Out<()>, String> {
        let v = self.call(json!({"op": "member_back", "state": state, "member": member}))?;
        Out::unit(v)
    }

    /// A last-SSE close, guarded by the stream's match id. No-op losses skip
    /// both the blob write and record input.
    pub fn presentation_lost(
        &self,
        state: &str,
        member: i32,
        match_id: i32,
    ) -> Result<Out<bool>, String> {
        let v = self.call(
            json!({"op": "presentation_lost", "state": state, "member": member, "matchId": match_id}),
        )?;
        let (state, checkpoint, ended) = split(&v)?;
        let changed = v.get("changed").and_then(Value::as_bool).unwrap_or(false);
        Ok(Out {
            state,
            value: changed,
            checkpoint,
            ended,
            changed,
            recorded: changed,
        })
    }

    /// One member's view frame. `need_extras` asks for the per-viewer
    /// `view_extras` fields (`aiAnswer` / `playable` / `estCost` / `skills`).
    /// Human clients compute those themselves from the seat view (the
    /// seat-view engine, `docs/BOT.md` §1) -- pass `false` and the worker
    /// skips the work. The bot service passes `true`.
    pub fn view(
        &self,
        state: &str,
        member: i32,
        need_extras: bool,
        need_quotes: bool,
    ) -> Result<Value, String> {
        let v = self.call(json!({
            "op": "view",
            "state": state,
            "member": member,
            "needExtras": need_extras,
            "needQuotes": need_quotes,
        }))?;
        v.get("view")
            .cloned()
            .ok_or_else(|| "worker returned no view".to_string())
    }

    pub fn events(&self, state: &str, since: i32) -> Result<Vec<Value>, String> {
        let v = self.call(json!({"op": "events", "state": state, "since": since}))?;
        Ok(v.get("events")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    /// `MatchState::drive` without a per-viewer frame (the tick loop's claim).
    pub fn drive(&self, state: &str) -> Result<Vec<i32>, String> {
        let v = self.call(json!({"op": "drive", "state": state}))?;
        Ok(v.get("drive")
            .and_then(|d| serde_json::from_value(d.clone()).ok())
            .unwrap_or_default())
    }

    pub fn ended(&self, state: &str) -> Result<bool, String> {
        Ok(self
            .call(json!({"op": "ended", "state": state}))?
            .get("ended")
            .and_then(Value::as_bool)
            .unwrap_or(false))
    }

    pub fn changed(&self, state: &str) -> Result<bool, String> {
        Ok(self
            .call(json!({"op": "changed", "state": state}))?
            .get("changed")
            .and_then(Value::as_bool)
            .unwrap_or(false))
    }

    /// Re-run a `.bdrec` on the worker: `(final_hash, diverged)`. `record` is
    /// the sealed file's bytes -- a zstd frame today, plain JSON from an older
    /// store -- and the worker decodes any framing. `final_hash` is the hash of
    /// the `save()` the replay **produced**, so the caller can compare it
    /// against the blob it kept.
    pub fn replay(&self, record: &[u8]) -> Result<(String, bool), String> {
        let bytes: Vec<Value> = record.iter().map(|&b| Value::from(b)).collect();
        let v = self.call(json!({"op": "replay", "record": bytes}))?;
        let hash = v
            .get("final_hash")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "worker returned no final_hash".to_string())?;
        let diverged = v.get("diverged").and_then(Value::as_bool).unwrap_or(false);
        Ok((hash, diverged))
    }
}

#[cfg(test)]
mod timeout_tests {
    use super::DEFAULT_TIMEOUT;

    /// One operation holds the match lock for the whole round-trip. If the
    /// worker deadline outlives the lock TTL, a second op enters while the
    /// first still runs and whichever stores last wins -- the 2026-11-22
    /// freeze. The waiter deadline also has to stay below the TTL.
    #[test]
    fn worker_timeout_fits_inside_the_lock_ttl() {
        assert!(crate::store::LOCK_TTL_MS > (DEFAULT_TIMEOUT.as_millis() as u64));
        assert!((crate::store::LOCK_DEADLINE.as_millis() as u64) < crate::store::LOCK_TTL_MS);
    }
}

#[cfg(test)]
mod cache_tests {
    use super::exchange_cached;
    use serde_json::{Value, json};

    fn pair(state: &str) -> (u64, usize) {
        (game_core::record::fnv1a64(state.as_bytes()), state.len())
    }

    #[test]
    fn a_cold_request_sends_the_full_body_and_the_pair() {
        let state = "{\"turn\":1}";
        let (h, l) = pair(state);
        let mut sent: Vec<Value> = Vec::new();
        let (resp, cached) = exchange_cached(None, json!({"op": "tick", "state": state}), |r| {
            sent.push(r.clone());
            Ok(json!({"ok": true, "state": state}))
        })
        .unwrap();
        assert_eq!(resp["ok"], json!(true));
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["state"], json!(state), "the body is sent on a miss");
        assert_eq!(sent[0]["stateHash"], json!(h));
        assert_eq!(sent[0]["stateLen"], json!(l));
        assert_eq!(cached, Some((h, l)), "the sent state is what it holds");
    }

    #[test]
    fn a_hit_omits_the_body() {
        let state = "{\"turn\":1}";
        let (h, l) = pair(state);
        let mut sent: Vec<Value> = Vec::new();
        let (resp, cached) =
            exchange_cached(Some((h, l)), json!({"op": "tick", "state": state}), |r| {
                sent.push(r.clone());
                Ok(json!({"ok": true, "state": "{\"turn\":2}"}))
            })
            .unwrap();
        assert_eq!(resp["ok"], json!(true));
        assert!(
            sent[0].get("state").is_none(),
            "the body is omitted on a hit"
        );
        assert_eq!(sent[0]["stateHash"], json!(h));
        assert_eq!(sent[0]["stateLen"], json!(l));
        assert_eq!(
            cached,
            Some(pair("{\"turn\":2}")),
            "the returned state replaces the pair"
        );
    }

    #[test]
    fn a_valid_returned_pair_avoids_rehashing_the_response_state() {
        let before = "{\"turn\":1}";
        let after = "{\"turn\":2}";
        let actual = pair(after);
        let returned = (actual.0.wrapping_add(1), actual.1);
        let (_, cached) = exchange_cached(None, json!({"op": "tick", "state": before}), |_| {
            Ok(json!({
                "ok": true,
                "state": after,
                "stateHash": returned.0,
                "stateLen": returned.1,
            }))
        })
        .unwrap();
        assert_eq!(cached, Some(returned), "the returned hash is trusted");
        assert_ne!(cached, Some(actual), "no second FNV scan replaced it");
    }

    #[test]
    fn missing_or_malformed_returned_pairs_fall_back_to_fnv() {
        let before = "{\"turn\":1}";
        let after = "{\"turn\":2}";
        let (h, l) = pair(after);
        let responses = [
            json!({"ok": true, "state": after}),
            json!({"ok": true, "state": after, "stateHash": h}),
            json!({"ok": true, "state": after, "stateHash": h, "stateLen": "bad"}),
            json!({"ok": true, "state": after, "stateHash": "bad", "stateLen": l}),
            json!({"ok": true, "state": after, "stateHash": h, "stateLen": l + 1}),
        ];
        for response in responses {
            let (_, cached) = exchange_cached(None, json!({"op": "tick", "state": before}), |_| {
                Ok(response.clone())
            })
            .unwrap();
            assert_eq!(cached, Some((h, l)), "response: {response}");
        }
    }

    #[test]
    fn a_forced_miss_retries_with_the_exact_body() {
        let state = "{\"turn\":1,\"pad\":\"xx\"}";
        let (h, l) = pair(state);
        let mut sent: Vec<Value> = Vec::new();
        let (resp, _) = exchange_cached(Some((h, l)), json!({"op": "tick", "state": state}), |r| {
            sent.push(r.clone());
            if sent.len() == 1 {
                Ok(json!({"ok": false, "error": "state cache miss"}))
            } else {
                Ok(json!({"ok": true, "state": state}))
            }
        })
        .unwrap();
        assert_eq!(resp["ok"], json!(true));
        assert_eq!(sent.len(), 2, "one retry, no more");
        assert!(sent[0].get("state").is_none());
        assert_eq!(sent[1]["state"], json!(state), "the exact body is restored");
        assert_eq!(sent[1]["stateHash"], json!(h));
        assert_eq!(sent[1]["stateLen"], json!(l));
    }

    #[test]
    fn a_non_object_request_is_sent_unchanged() {
        let req = json!(["state", 1]);
        let mut sent: Vec<Value> = Vec::new();
        let (resp, cached) = exchange_cached(Some((1, 2)), req.clone(), |r| {
            sent.push(r.clone());
            Ok(json!({"ok": true}))
        })
        .unwrap();
        assert_eq!(resp["ok"], json!(true));
        assert_eq!(sent, vec![req]);
        assert_eq!(cached, None);
    }

    #[test]
    fn a_non_string_state_is_sent_unchanged_without_a_pair() {
        let req = json!({"op": "tick", "state": 42});
        let mut sent: Vec<Value> = Vec::new();
        let (_, cached) = exchange_cached(Some((1, 2)), req.clone(), |r| {
            sent.push(r.clone());
            Ok(json!({"ok": true}))
        })
        .unwrap();
        assert_eq!(sent, vec![req], "a non-string state is not moved");
        assert_eq!(cached, None);
    }
}
