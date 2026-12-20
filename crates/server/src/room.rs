//! A room: members, readiness, bots, and its match.
//!
//! The match itself lives in a `rules-worker` process, not here: `game` is the
//! `Match::save` blob and every operation is a round-trip through the pool. The
//! room therefore holds no engine state -- only the blob the caller must keep.
//!
//! Beside the blob lives the **record log** (`docs/REPLAY.md` §4): every input
//! the match took, with a checkpoint at each turn boundary. It is appended
//! after a successful store put and sealed into a [`StoredRecord`] when the
//! match ends. The open tick run and the counters are in the store too
//! ([`store::RecordMeta`]), so a process that dies mid-match (or a second server
//! that takes over) continues the same log; `gaps` is set only when something
//! was actually lost.

use std::collections::HashMap;
use std::sync::Arc;

use game_core::MatchMode;
use game_core::fair::{self, CanonSettings, FairPublic, Fairness, NonceEntry};
use game_core::msg::Msg;
use game_core::net::{self, NetMessage, RoomInfo, RoomMember};
use game_core::record::{
    Init, Input, MAGIC, MatchSetup, Origin, RecordBody, RecordFile, RecordHeader, SeatInfo,
    body_check, hash_save,
};
use game_core::rng::Seed256;
use game_core::scoring::ScoreWeights;
use serde_json::Value;
use tokio::sync::broadcast;

use crate::error::{ApiError, ApiResult};
use crate::pool::{Out, Pool};
use crate::store::{self, CrossState, LogEntry, RecordHead, RoomFair, RoomRecord, StoredRecord};

/// A room's commit-reveal slot (`docs/FAIRNESS.md`): the openings of the
/// **next** match this room will deal, drawn at room creation and redrawn
/// after every match -- always published before that match's nonces can
/// arrive, so the server is already committed when a client posts one.
///
/// There is no window and no wait: a nonce is collected as its member enters
/// the room, the ones that do not sit down for the match are dropped at the
/// start, and the match is created immediately.
///
/// In-memory beside the store's [`RoomFair`] copy (a restart picks the same
/// slot back up). The openings also reach the server-side record log head
/// when the match is created and the sealed record when it ends; they never
/// enter a client-facing payload.
#[derive(Debug, Clone)]
struct FairState {
    /// Server secret 256-bit seed. Hex in the sealed record; never in a view.
    seed: [u8; 32],
    /// Server secret 256-bit salt. Same.
    salt: [u8; 32],
    /// The commitment shown in the room (hex).
    commit: String,
    /// Human nonces collected for the next match (member -> 32 bytes). Last
    /// write wins; locked when the match starts.
    nonces: std::collections::BTreeMap<i32, [u8; 32]>,
    /// A match has consumed this slot. The commit still shows for the running
    /// match (people copy it from there); no nonce is accepted, and the next
    /// match waits for a fresh slot rolled when this one ends.
    consumed: bool,
}

impl FairState {
    /// Draw a fresh slot over the engine identity `stamp` names.
    fn fresh(stamp: &game_core::record::EngineStamp) -> Self {
        let seed = crate::state::random_32();
        let salt = crate::state::random_32();
        Self {
            seed,
            salt,
            commit: fair::commit_hex(&seed, &salt, &stamp.bundle, &stamp.ruleset_sha256),
            nonces: std::collections::BTreeMap::new(),
            consumed: false,
        }
    }

    fn to_record(&self) -> RoomFair {
        RoomFair {
            seed: fair::hex32(&self.seed),
            salt: fair::hex32(&self.salt),
            commit: self.commit.clone(),
            nonces: self
                .nonces
                .iter()
                .map(|(&m, n)| (m, fair::hex32(n)))
                .collect(),
            consumed: self.consumed,
        }
    }

    fn from_record(r: &RoomFair) -> Option<Self> {
        let seed = fair::unhex32(&r.seed).ok()?;
        let salt = fair::unhex32(&r.salt).ok()?;
        let mut nonces = std::collections::BTreeMap::new();
        for (m, n) in &r.nonces {
            nonces.insert(*m, fair::unhex32(n).ok()?);
        }
        Some(Self {
            seed,
            salt,
            commit: r.commit.clone(),
            nonces,
            consumed: r.consumed,
        })
    }
}

/// Bookkeeping for one match's record log. Lives beside the blob rather than
/// inside it: the blob is the engine's, this is the driver's -- and it is in
/// the [`CrossState`] too ([`crate::store::RecordMeta`]), so a match that changes
/// hands mid-run loses nothing. Every read and write happens under the match
/// lock (see [`MatchHandle::run`]).
///
/// The open tick run (`buf`) is part of that record: consecutive ticks with
/// the same `k` run-length merge into one `Input::Ticks`, exactly as
/// `RecordedMatch` does, and the run survives a crash because it is persisted
/// rather than buffered in a process.
/// A running match: just the room id. The blob and its record log live in the
/// [`CrossState`]; this handle only sequences operations on them.
///
/// **Every operation takes the cross-process match lock** (`match:{room}`,
/// [`crate::store::with_lock`]) around get-blob -> worker -> put-blob -> log
/// append, so two servers -- or two requests on one -- cannot interleave on
/// the same match. A lock failure is an error and never proceeds unlocked.
/// The lock is held for exactly one round-trip, which the pool bounds with its
/// deadline.
///
/// **No match state is held here** -- any worker serves any request, and a
/// restart (or a second process) keeps every live match.
pub struct MatchHandle {
    id: String,
    store: Arc<dyn CrossState>,
    engine: Arc<Pool>,
}

impl MatchHandle {
    /// Start of a match: `head` becomes the log's first line, and `members` are
    /// the seats that may download the record once it is sealed.
    pub fn start(
        id: String,
        store: Arc<dyn CrossState>,
        engine: Arc<Pool>,
        blob: String,
        head: RecordHead,
        members: Vec<i32>,
    ) -> Result<Self, String> {
        let key = match_key(&id);
        store::with_lock(
            store.as_ref(),
            &key,
            &lock_owner(),
            store::LOCK_TTL_MS,
            store::LOCK_DEADLINE,
            || {
                store.match_put(&id, &blob).map_err(|e| e.to_string())?;
                // A stale log / meta from a match that never sealed must not
                // mix with this one.
                let _ = store.record_log_del(&id);
                let _ = store.rec_meta_del(&id);
                let _ = store.record_log_append(&id, &LogEntry::Head(head).to_line());
                store
                    .rec_meta_put(
                        &id,
                        &crate::store::RecordMeta {
                            members,
                            ..crate::store::RecordMeta::default()
                        },
                    )
                    .map_err(|e| e.to_string())?;
                Ok(())
            },
        )?;
        Ok(Self { id, store, engine })
    }

    /// A match already in progress, picked up by another process (or after a
    /// restart). Bookkeeping comes from the store's [`crate::store::RecordMeta`];
    /// only if that is missing (a match started before the meta existed) are
    /// the counters rebuilt from the log -- and the `dirty` flag of an
    /// operation that never finished becomes `gaps`.
    pub fn restore(
        id: String,
        store: Arc<dyn CrossState>,
        engine: Arc<Pool>,
        blob: String,
    ) -> Result<Self, String> {
        // The blob is already the source of truth; writing it back is a no-op
        // kept out on purpose. `blob` is accepted so call sites that just read
        // one can pass it through.
        let _ = blob;
        Self::attach(id, store, engine)
    }

    /// [`Self::restore`] without a blob in hand: look it up in the store.
    pub fn attach(
        id: String,
        store: Arc<dyn CrossState>,
        engine: Arc<Pool>,
    ) -> Result<Self, String> {
        let h = Self { id, store, engine };
        h.snapshot()?;
        // Promote a leftover `dirty` from a crashed operation to `gaps`, under
        // the match lock so it cannot race a live writer.
        let key = match_key(&h.id);
        store::with_lock(
            h.store.as_ref(),
            &key,
            &lock_owner(),
            store::LOCK_TTL_MS,
            store::LOCK_DEADLINE,
            || {
                let mut meta = h.load_meta()?;
                if meta.dirty {
                    meta.gaps = true;
                    meta.dirty = false;
                    h.save_meta(&meta)?;
                }
                Ok(())
            },
        )?;
        Ok(h)
    }

    /// The blob, straight from the store.
    pub fn snapshot(&self) -> Result<String, String> {
        self.store
            .match_get(&self.id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "no match".to_string())
    }

    fn load_meta(&self) -> Result<crate::store::RecordMeta, String> {
        match self
            .store
            .record_meta_get(&self.id)
            .map_err(|e| e.to_string())?
        {
            Some(m) => Ok(m),
            None => {
                // Pre-meta match: rebuild the counters from the log, the same
                // way a restore used to. `members` come from the head.
                let lines = self
                    .store
                    .record_log_get(&self.id)
                    .map_err(|e| e.to_string())?;
                let mut st = crate::store::RecordMeta::default();
                for line in &lines {
                    match LogEntry::parse_line(line) {
                        Some(LogEntry::Head(h)) => {
                            st.members = match &h.init {
                                Init::Seed(s) => s.members.iter().map(|m| m.id).collect(),
                                Init::Snapshot { .. } => vec![],
                            };
                        }
                        Some(LogEntry::Input(i)) => {
                            st.inputs += 1;
                            if let Input::Ticks { n, .. } = i {
                                st.ticks += n as u64;
                            }
                        }
                        Some(LogEntry::Checkpoint(c)) => st.last_checkpoint_at = c.at,
                        None => {}
                    }
                }
                // No meta means we cannot know whether the old in-memory tick
                // buffer was lost -- be honest and mark it.
                st.gaps = !lines.is_empty();
                Ok(st)
            }
        }
    }

    fn save_meta(&self, meta: &crate::store::RecordMeta) -> Result<(), String> {
        self.store
            .rec_meta_put(&self.id, meta)
            .map_err(|e| e.to_string())
    }

    /// One **recorded** operation. `f` gets the current blob and returns the
    /// new one; the match lock is held for the whole call. Only a successful
    /// round-trip **and** a successful store put reaches the log -- a failure
    /// leaves no trace, because there is no matching engine state to replay
    /// it against.
    fn run<T>(
        &self,
        log: impl FnOnce(&Out<T>) -> Input,
        f: impl FnOnce(&str, &Pool) -> Result<Out<T>, String>,
    ) -> Result<T, String> {
        self.run_with(log, f, |_| Ok(true))
    }

    /// `run` with a final predicate evaluated under the match lock, after the
    /// worker returns and before the blob is written. A false predicate drops
    /// both the state write and the record input, which is useful for
    /// transport races (a reconnect opened a stream during the worker call).
    fn run_with<T>(
        &self,
        log: impl FnOnce(&Out<T>) -> Input,
        f: impl FnOnce(&str, &Pool) -> Result<Out<T>, String>,
        keep: impl FnOnce(&Out<T>) -> Result<bool, String>,
    ) -> Result<T, String> {
        let key = match_key(&self.id);
        store::with_lock(
            self.store.as_ref(),
            &key,
            &lock_owner(),
            store::LOCK_TTL_MS,
            store::LOCK_DEADLINE,
            || {
                let mut meta = self.load_meta()?;
                if meta.done {
                    return Err("match already sealed".to_string());
                }
                // A previous holder died mid-op: its log line may be missing.
                if meta.dirty {
                    meta.gaps = true;
                }
                let before = self.snapshot()?;
                let mut out = f(&before, &self.engine)?;
                if out.changed && !keep(&out)? {
                    out.changed = false;
                    out.recorded = false;
                }
                // Persist the in-flight marker only when the op actually
                // writes: a crash inside a no-op (nothing stored yet) loses
                // nothing and must not stamp `gaps` on the record.
                let writes = out.changed || out.recorded;
                if writes {
                    meta.dirty = true;
                    self.save_meta(&meta)?;
                }
                // A refused `act` / a no-op `anim_done` leaves the blob
                // byte-identical: skip the ~40 KB write. A refused act still
                // gets its log line (the replay re-runs it and flags a
                // divergence if the outcome moved); a no-op ack gets none.
                if out.changed {
                    self.store
                        .match_put(&self.id, &out.state)
                        .map_err(|e| e.to_string())?;
                }
                if out.recorded {
                    self.note(&mut meta, log(&out), &out);
                }
                if writes {
                    meta.dirty = false;
                    self.save_meta(&meta)?;
                }
                if out.ended {
                    self.seal(&mut meta)?;
                }
                Ok(out.value)
            },
        )
    }

    /// One read-only operation: nothing is appended to the log. Still under
    /// the match lock, so it cannot interleave with a write.
    fn peek<T>(&self, f: impl FnOnce(&str, &Pool) -> Result<T, String>) -> Result<T, String> {
        let key = match_key(&self.id);
        store::with_lock(
            self.store.as_ref(),
            &key,
            &lock_owner(),
            store::LOCK_TTL_MS,
            store::LOCK_DEADLINE,
            || {
                let before = self.snapshot()?;
                f(&before, &self.engine)
            },
        )
    }

    /// `(error message if the command was rejected)`. The blob moves on either
    /// way: a rejected command may still have changed the match -- and it is
    /// recorded either way, with `ok: false`.
    pub fn act(&self, member: i32, cmd: &NetMessage) -> Result<Option<Msg>, String> {
        let for_log = cmd.clone();
        self.run(
            move |out: &Out<Option<Msg>>| Input::Act {
                m: member,
                msg: for_log.clone(),
                ok: out.value.is_none(),
            },
            |s, e| e.act(s, member, cmd),
        )
    }

    /// Advance the clock by `dt` (`k` quanta of `header.step`). Returns
    /// `(changed, drive, ended)`: whether the match changed, the drive list
    /// from the same reply (a beat needs one worker round-trip instead of
    /// `tick` plus `drive`), and whether it has just ended. `k` is what the
    /// record's `Ticks` run-length counts.
    pub fn tick(&self, dt: f32, k: u8) -> Result<(bool, Vec<i32>, bool), String> {
        self.run(
            |_| Input::Ticks { k, n: 1 },
            |s, e| {
                e.tick(s, dt).map(|(out, drive)| Out {
                    state: out.state,
                    value: (out.value, drive, out.ended),
                    checkpoint: out.checkpoint,
                    ended: out.ended,
                    // Always true even when the engine says "unchanged": the hold
                    // budget (`clock_hold.elapsed`) and the wait beat live in the
                    // blob and move every tick, so a skipped write would rewind
                    // them on the next load.
                    changed: true,
                    recorded: true,
                })
            },
        )
    }

    /// Members a driver must move now (`MatchState::drive`), without building
    /// a per-viewer frame -- the tick loop asks every playing room per tick.
    pub fn drive(&self) -> Result<Vec<i32>, String> {
        self.peek(|s, e| e.drive(s))
    }

    pub fn ended(&self) -> Result<bool, String> {
        self.peek(|s, e| e.ended(s))
    }

    pub fn quick_start(&self) -> Result<(), String> {
        self.run(|_| Input::QuickStart, |s, e| e.quick_start(s))
    }

    pub fn finish(&self) -> Result<(), String> {
        self.run(|_| Input::Finish, |s, e| e.finish(s))
    }

    pub fn member_left(&self, member: i32, can_return: bool) -> Result<(), String> {
        self.run(
            |_| Input::Left {
                m: member,
                can_return,
            },
            |s, e| e.member_left(s, member, can_return),
        )
    }

    pub fn member_back(&self, member: i32) -> Result<(), String> {
        self.run(
            |_| Input::Back { m: member },
            |s, e| e.member_back(s, member),
        )
    }

    pub fn presentation_lost(&self, member: i32, match_id: i32) -> Result<bool, String> {
        self.run_with(
            |_| Input::PresentationLost { m: member },
            |s, e| e.presentation_lost(s, member, match_id),
            |_| {
                self.store
                    .presence_stream_count(&self.id, member)
                    .map(|n| n == 0)
                    .map_err(|e| e.to_string())
            },
        )
    }

    /// The acting seat's animation queue drained for state version `seq`.
    /// Recorded as [`Input::AnimDone`] so replays reproduce the clock hold.
    /// Returns whether the ack was accepted (it clears that seat from the
    /// hold; a stale / foreign ack is a no-op and is not recorded).
    pub fn anim_done(&self, member: i32, seq: i32) -> Result<bool, String> {
        self.run(
            |_| Input::AnimDone { m: member, seq },
            |s, e| e.anim_done(s, member, seq),
        )
    }

    /// Seat `member`'s client has the rolled turn order on screen. The order
    /// phase ends when every seat with a client has acked (4s cap otherwise).
    /// Recorded as [`Input::OrderReady`] so replays reproduce the shortened
    /// phase. Returns whether the ack registered (a repeat / stale ack does
    /// not).
    pub fn order_ready(&self, member: i32) -> Result<bool, String> {
        self.run(
            |_| Input::OrderReady { m: member },
            |s, e| e.order_ready(s, member),
        )
    }

    /// One member's view frame. `need_extras` = the caller wants the
    /// per-viewer `view_extras` fields (the bot service does; a human client
    /// computes them itself from the seat view).
    pub fn view(&self, member: i32, need_extras: bool, need_quotes: bool) -> Result<Value, String> {
        self.peek(|s, e| e.view(s, member, need_extras, need_quotes))
    }

    pub fn events(&self, since: i32) -> Result<Vec<Value>, String> {
        self.peek(|s, e| e.events(s, since))
    }

    // ---------------------------------------------------------------- record log

    /// Append `input` (and the checkpoint its op crossed) to the log. Mirrors
    /// `RecordedMatch`: consecutive ticks with the same `k` run-length merge
    /// into one `Ticks` input, and a turn boundary closes the run so the
    /// checkpoint sits between two inputs.
    fn note<T>(&self, rec: &mut crate::store::RecordMeta, input: Input, out: &Out<T>) {
        if rec.done {
            return;
        }
        match &input {
            Input::Ticks { k, .. } => {
                rec.ticks += 1;
                let closed = rec.last_checkpoint_at == rec.inputs;
                match rec.buf {
                    Some((k2, n)) if k2 == *k && !closed => rec.buf = Some((k2, n + 1)),
                    _ => {
                        self.flush_buf(rec);
                        rec.buf = Some((*k, 1));
                        rec.inputs += 1;
                    }
                }
                // Bound how much a crash can lose (the buf itself is in the
                // store now; this bounds how stale a flushed run can look).
                if rec.ticks.is_multiple_of(100) {
                    self.flush_buf(rec);
                }
            }
            other => {
                // The tick run comes first, so the log remains ordered.
                self.flush_buf(rec);
                let line = LogEntry::Input(other.clone()).to_line();
                if self.store.record_log_append(&self.id, &line).is_err() {
                    rec.gaps = true;
                    return;
                }
                rec.inputs += 1;
            }
        }
        if let Some(ckpt) = &out.checkpoint {
            self.flush_buf(rec);
            let entry = crate::store::Checkpoint {
                at: rec.inputs,
                tick: rec.ticks,
                round: ckpt.round,
                turn: ckpt.turn,
                hash: ckpt.hash.clone(),
            };
            let line = LogEntry::Checkpoint(entry).to_line();
            if self.store.record_log_append(&self.id, &line).is_err() {
                rec.gaps = true;
            } else {
                rec.last_checkpoint_at = rec.inputs;
            }
        }
    }

    fn flush_buf(&self, rec: &mut crate::store::RecordMeta) {
        if let Some((k, n)) = rec.buf.take() {
            let line = LogEntry::Input(Input::Ticks { k, n }).to_line();
            if self.store.record_log_append(&self.id, &line).is_err() {
                rec.gaps = true;
            }
        }
    }

    /// Seal the record: seats from the final view, `final_hash` from the blob
    /// the server kept. Idempotent -- the first caller under the match lock
    /// wins, and `RecordMeta::done` is what every other instance sees. The log is
    /// cleared afterwards so the next match in this room starts clean; the
    /// `done` meta remains until [`Self::start`] replaces it.
    pub fn finalize(&self) {
        let key = match_key(&self.id);
        let r = store::with_lock(
            self.store.as_ref(),
            &key,
            &lock_owner(),
            store::LOCK_TTL_MS,
            store::LOCK_DEADLINE,
            || {
                let mut meta = self.load_meta()?;
                if meta.done {
                    return Ok(());
                }
                if meta.dirty {
                    meta.gaps = true;
                    meta.dirty = false;
                }
                self.seal(&mut meta)
            },
        );
        if let Err(e) = r {
            eprintln!("room {}: record seal failed: {e}", self.id);
        }
    }

    /// Under the match lock: flush the open run, write the sealed record, and
    /// mark the meta `done`. Idempotent across instances.
    fn seal(&self, meta: &mut crate::store::RecordMeta) -> Result<(), String> {
        self.flush_buf(meta);
        meta.dirty = false;
        meta.done = true;
        self.save_meta(meta)?;
        let lines = self
            .store
            .record_log_get(&self.id)
            .map_err(|e| e.to_string())?;
        let members = meta.members.clone();
        let ticks = meta.ticks;
        let gaps = meta.gaps;
        let sealed = self.build_record(&lines, &members, ticks, gaps)?;
        self.store
            .record_put(&self.id, &sealed)
            .map_err(|e| e.to_string())?;
        // The durable copy: the store's above is the expiring cache.
        if let Some(meta) = &sealed.meta {
            if let Err(e) = self.store.archive_put(meta, &sealed.record) {
                // The store copy still serves the match; only the durable
                // download is missing. Not `gaps` -- the record itself is fine.
                eprintln!("room {}: record archive failed: {e}", self.id);
            }
        }
        let _ = self.store.record_log_del(&self.id);
        Ok(())
    }

    fn build_record(
        &self,
        lines: &[String],
        members: &[i32],
        ticks: u64,
        gaps: bool,
    ) -> Result<StoredRecord, String> {
        let mut head: Option<RecordHead> = None;
        let mut inputs = Vec::new();
        let mut checkpoints = Vec::new();
        for line in lines {
            match LogEntry::parse_line(line) {
                Some(LogEntry::Head(h)) => head = Some(h),
                Some(LogEntry::Input(i)) => inputs.push(i),
                Some(LogEntry::Checkpoint(c)) => checkpoints.push(game_core::record::Checkpoint {
                    at: c.at,
                    tick: c.tick,
                    round: c.round,
                    turn: c.turn,
                    hash: c.hash,
                }),
                None => {}
            }
        }
        let Some(head) = head else {
            return Err("record log has no head".into());
        };
        let blob = self.snapshot()?;
        // Any seated view carries the whole public `MatchState`; the seats'
        // ranks and scores are what the results screen showed.
        let member = members.first().copied().unwrap_or(0);
        let view = self.engine.view(&blob, member, false, true)?;
        let st: game_core::state::MatchState =
            serde_json::from_value(view.get("state").cloned().unwrap_or(Value::Null))
                .map_err(|e| format!("final view: {e}"))?;
        let seats: Vec<SeatInfo> = st
            .players
            .iter()
            .map(|p| SeatInfo {
                member: p.member,
                player: p.player.clone(),
                bot: p.bot,
                mentality: p.mentality,
                persona: p.persona.clone(),
                rank: p.rank,
                score: p.score,
            })
            .collect();
        // The archive sidecar is written beside the durable bytes; build it
        // while the final view is in hand. `match_id` comes from the head (a
        // head written before the archive gets one here).
        let match_id = if head.match_id.is_empty() {
            crate::state::random_hex(8)
        } else {
            head.match_id.clone()
        };
        let meta = crate::archive::ArchiveMeta {
            id: match_id,
            room: self.id.clone(),
            created: head.created.clone(),
            ended: true,
            reason: st.end_reason.clone(),
            rounds: st.round,
            total_ticks: ticks,
            seats: seats
                .iter()
                .map(|p| crate::archive::ArchiveSeat {
                    member: p.member,
                    player: p.player.clone(),
                    bot: p.bot,
                    persona: p.persona.clone(),
                    rank: p.rank,
                    score: p.score,
                })
                .collect(),
            members: members.to_vec(),
        };
        let body = RecordBody {
            init: head.init.clone(),
            inputs,
            checkpoints,
            final_hash: hash_save(&blob),
            events: None,
        };
        let header = RecordHeader {
            engine: head.stamp.clone(),
            mode: MatchMode::from_i32(head.mode).unwrap_or_default(),
            step: head.step,
            origin: Origin::Online {
                room: self.id.clone(),
            },
            created: head.created.clone(),
            seats,
            partial: matches!(head.init, Init::Snapshot { .. }),
            ended: true,
            reason: st.end_reason.clone(),
            rounds: st.round,
            total_ticks: ticks,
            gaps,
            fair: head.fair.clone(),
        };
        let check = body_check(&body);
        let file = RecordFile {
            magic: MAGIC.to_string(),
            header,
            body,
            check,
        };
        // Sealed compressed: `record:{room}:last` holds the zstd-framed
        // `.bdrec` the endpoint serves as-is (`docs/SERVER.md` "Match records").
        Ok(StoredRecord {
            record: game_core::record::encode_record_zst(&file),
            members: members.to_vec(),
            meta: Some(meta),
        })
    }
}

/// The cross-process lock key for one match's operations.
fn match_key(id: &str) -> String {
    format!("match:{id}")
}

/// A fresh owner token for one lock acquisition. Unique per call, so a
/// crashed holder can never be confused with a later one.
fn lock_owner() -> String {
    crate::state::random_hex(8)
}

/// What stream tasks are told.
#[derive(Debug, Clone)]
pub enum Note {
    Changed,
    Dissolved(Msg),
}

pub struct Room {
    // A read-through cache of the store's [`RoomRecord`]: `info` / `password` /
    // `tokens` / `next_member` / `fair` are re-read at the start of every
    // operation under the room lock ([`crate::state::Server::with_room`]) and
    // written back on change. What is *only* here is the genuinely
    // per-connection half -- the broadcast channel (`tx`). Presence is in the
    // store's TTL keys (one per live SSE stream), so a stream on another
    // process counts just the same.
    pub info: RoomInfo,
    password: String,
    /// Human member id -> session token.
    pub tokens: HashMap<i32, String>,
    /// Seat -> stable account id; legacy seats use token fallback.
    pub stable_ids: HashMap<i32, String>,
    next_member: i32,
    /// The running match. Stateless handle over the store's blob (any process
    /// may hold one; the match lock sequences operations).
    pub game: Option<Arc<MatchHandle>>,
    /// The rule build the room was opened under (its engine is below).
    pub build: String,
    /// That build's game tables (bot names etc.).
    pub data: Arc<game_core::data::GameData>,
    pub engine: Arc<Pool>,
    pub store: Arc<dyn CrossState>,
    pub tx: broadcast::Sender<Note>,
    pub dissolved: Option<Msg>,
    /// Does this server have a `bot-service` to drive Advanced bots
    /// (`docs/BOT.md` B5)? When false, [`Room::start`] rewrites those seats to
    /// Standard before the match is built, so they play as ordinary engine
    /// bots instead of waiting on answers nobody will send. Per-process: a
    /// deployment's processes should agree.
    pub bot_search: bool,
    /// How long a member may have no live stream before they count as away
    /// ([`crate::state::PRESENCE_TIMEOUT`], overridable in tests). Mirrors the
    /// server's knob so the presence TTLs this room sets are the same number
    /// the reaper uses. A live match keeps the longer reconnect grace; the
    /// lobby uses [`Self::lobby_presence_timeout`].
    pub presence_timeout: std::time::Duration,
    /// How long a member may be silent in the lobby (not playing) before the
    /// reaper drops them. Shorter than [`Self::presence_timeout`] so a closed
    /// host tab does not leave the room listed for five minutes; the match
    /// grace is unchanged so a mid-match refresh can reconnect.
    pub lobby_presence_timeout: std::time::Duration,
    /// The commit-reveal slot (`docs/FAIRNESS.md`): drawn at room creation and
    /// redrawn after every match. `None` only until the first [`Room::roll_fair`]
    /// (or when a stored room carries none and the re-roll has not run yet).
    fair: Option<FairState>,
    /// Last time the spectator stale-scan ran. Process-local, like `tx`: a
    /// watcher is only ever dropped, never handed to an AI, so the scan does
    /// not need the tick cadence the seat scan gets.
    last_spectator_scan: std::time::Instant,
}

pub struct NewMember<'a> {
    pub token: &'a str,
    pub stable_id: &'a str,
    pub account_aliases: &'a [String],
    pub player: &'a str,
    pub persona: &'a str,
    pub cn_id: &'a str,
}

impl Room {
    pub fn new(
        id: String,
        name: &str,
        ranked: bool,
        max_players: i32,
        password: &str,
        weights: ScoreWeights,
        clock: game_core::clock::ClockSettings,
        build: &str,
        data: Arc<game_core::data::GameData>,
        engine: Arc<Pool>,
        store: Arc<dyn CrossState>,
    ) -> Self {
        let max = if ranked {
            max_players.clamp(2, 6)
        } else {
            max_players.clamp(2, 10)
        };
        let (tx, _) = broadcast::channel(64);
        Self {
            info: RoomInfo {
                id,
                name: name.trim().chars().take(24).collect(),
                ranked,
                max_players: max,
                locked: !password.is_empty(),
                playing: false,
                theme: String::new(),
                weights,
                clock: clock.sanitized(),
                build: build.to_string(),
                members: vec![],
                spectators: vec![],
                fair: None,
            },
            password: password.to_string(),
            tokens: HashMap::new(),
            stable_ids: HashMap::new(),
            next_member: 1,
            game: None,
            build: build.to_string(),
            data,
            engine,
            store,
            tx,
            dissolved: None,
            bot_search: false,
            presence_timeout: crate::state::PRESENCE_TIMEOUT,
            lobby_presence_timeout: crate::state::PRESENCE_LOBBY_TIMEOUT,
            fair: None,
            last_spectator_scan: std::time::Instant::now(),
        }
    }

    /// The durable half of this room, for the store.
    pub fn record(&self) -> RoomRecord {
        RoomRecord {
            info: self.info.clone(),
            password: self.password.clone(),
            next_member: self.next_member,
            tokens: self.tokens.iter().map(|(&k, v)| (k, v.clone())).collect(),
            stable_ids: self
                .stable_ids
                .iter()
                .map(|(&k, v)| (k, v.clone()))
                .collect(),
            fair: self.fair.as_ref().map(|f| f.to_record()),
        }
    }

    /// Write the durable half back. Called after anything that changes it, so a
    /// restart can rebuild the room (see [`Room::from_record`]).
    pub(crate) fn persist(&self) {
        if let Err(e) = self.store.room_put(&self.record()) {
            eprintln!("room {} persist failed: {e}", self.info.id);
        }
    }

    /// Rebuild a room the store already knows about -- what a restart does for
    /// every [`RoomRecord`], and what [`crate::state::Server::room`] does the
    /// first time this process touches a room. The match blob is picked up
    /// separately by [`MatchHandle`]; presence starts at zero streams, so
    /// everyone is briefly `away` until their SSE reconnects (well inside the
    /// presence timeout).
    ///
    /// The commit-reveal slot rides the record (`docs/FAIRNESS.md`): same
    /// commitment, same already-collected nonces, so a restart is invisible to
    /// the fairness scheme. A record from before the slot was persisted falls
    /// back to a fresh one on [`Room::restore_game`].
    pub fn from_record(
        rec: RoomRecord,
        build: &str,
        data: Arc<game_core::data::GameData>,
        engine: Arc<Pool>,
        store: Arc<dyn CrossState>,
    ) -> Self {
        let tokens: HashMap<i32, String> = rec.tokens.clone().into_iter().collect();
        let (tx, _) = broadcast::channel(64);
        let mut this = Self {
            info: rec.info.clone(),
            password: rec.password.clone(),
            tokens,
            stable_ids: HashMap::new(),
            next_member: rec.next_member,
            game: None,
            build: build.to_string(),
            data,
            engine,
            store,
            tx,
            dissolved: None,
            bot_search: false,
            presence_timeout: crate::state::PRESENCE_TIMEOUT,
            lobby_presence_timeout: crate::state::PRESENCE_LOBBY_TIMEOUT,
            fair: None,
            last_spectator_scan: std::time::Instant::now(),
        };
        this.apply_record(&rec);
        this
    }

    /// Refresh the durable half from the store's current [`RoomRecord`].
    /// Called at the start of every operation under the room lock, so this
    /// process never mutates a stale copy (another server may have joined,
    /// started, or consumed the fair slot in between).
    pub fn reload(&mut self) -> Result<(), String> {
        let rec = self
            .store
            .room_get(&self.info.id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "room gone".to_string())?;
        self.apply_record(&rec);
        Ok(())
    }

    /// Fold a [`RoomRecord`] into this cache. The commit-reveal slot rides the
    /// record: same commitment, same already-collected nonces. Also picks up
    /// a match another instance started (the handle is stateless over the
    /// store's blob).
    fn apply_record(&mut self, rec: &RoomRecord) {
        self.info = rec.info.clone();
        // A record from before builds existed resolves to this room's build.
        self.info.build = self.build.clone();
        self.password = rec.password.clone();
        self.tokens = rec.tokens.iter().map(|(k, v)| (*k, v.clone())).collect();
        self.stable_ids = rec
            .stable_ids
            .iter()
            .map(|(k, v)| (*k, v.clone()))
            .collect();
        self.next_member = rec.next_member;
        self.fair = rec.fair.as_ref().and_then(FairState::from_record);
        if let Some(f) = &self.fair {
            self.info.fair = Some(FairPublic {
                commit: f.commit.clone(),
            });
        }
        if self.game.is_none() {
            if let Ok(Some(_)) = self.store.match_get(&self.info.id) {
                match MatchHandle::attach(
                    self.info.id.clone(),
                    self.store.clone(),
                    self.engine.clone(),
                ) {
                    Ok(m) => self.game = Some(Arc::new(m)),
                    Err(e) => eprintln!("room {} match attach failed: {e}", self.info.id),
                }
            }
        }
    }

    /// The running match as the store holds it, for restore. Also brings the
    /// commit-reveal slot up: a room record written before the slot was
    /// persisted (or a corrupt one) gets a fresh commitment here, before
    /// anybody can post a nonce against it.
    pub fn restore_game(&mut self) {
        if self.fair.is_none() {
            if let Err(e) = self.roll_fair() {
                eprintln!("room {}: fair slot roll failed: {e}", self.info.id);
            }
        }
        let blob = match self.store.match_get(&self.info.id) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("room {} match restore failed: {e}", self.info.id);
                return;
            }
        };
        if let Some(blob) = blob {
            match MatchHandle::restore(
                self.info.id.clone(),
                self.store.clone(),
                self.engine.clone(),
                blob,
            ) {
                Ok(m) => self.game = Some(Arc::new(m)),
                Err(e) => eprintln!("room {} match restore failed: {e}", self.info.id),
            }
        }
    }

    /// Tell every local SSE pump, and every *other* process's, that this room
    /// changed. The store publish is best-effort and lossy by design: pumps
    /// also re-poll the store, so a dropped note is latency, never correctness.
    pub fn notify(&self) {
        let _ = self.tx.send(Note::Changed);
        let _ = self.store.publish(
            crate::store::NOTE_CHANNEL,
            &serde_json::json!({ "room": self.info.id, "kind": "changed" }).to_string(),
        );
    }

    pub fn member_of(&self, token: &str) -> Option<i32> {
        self.tokens
            .iter()
            .find(|(_, t)| t.as_str() == token)
            .map(|(&m, _)| m)
    }

    /// Seat authorization is stable account identity first, then the legacy
    /// per-seat token. Nicknames and client-supplied account ids are display
    /// data only. Old bearers remain valid after account binding.
    pub fn member_of_session(
        &self,
        token: &str,
        account_id: &str,
        aliases: &[String],
    ) -> Option<i32> {
        self.tokens.iter().find_map(|(&member, seat_token)| {
            let stable = self
                .stable_ids
                .get(&member)
                .map(String::as_str)
                .unwrap_or("");
            if seat_token == token
                || (!stable.is_empty()
                    && (stable == account_id || aliases.iter().any(|id| id == stable)))
            {
                Some(member)
            } else if stable.is_empty() && seat_token == token {
                Some(member)
            } else {
                None
            }
        })
    }

    /// Is this member id a watcher rather than a seat?
    pub fn is_spectator(&self, member: i32) -> bool {
        self.info.spectator(member).is_some()
    }

    pub fn is_host(&self, member: i32) -> bool {
        self.info.members.iter().any(|m| m.id == member && m.host)
    }

    fn humans(&self) -> usize {
        self.info.members.iter().filter(|m| !m.bot).count()
    }

    /// A human takes a seat under `id` (fresh join, or a spectator upgrading).
    /// The host flag follows the same rule on both paths: first human seat.
    fn push_human_seat(&mut self, id: i32, who: &NewMember<'_>) {
        let host = self.humans() == 0;
        self.info.members.push(RoomMember {
            id,
            player: net::clean_name(who.player),
            persona: who.persona.into(),
            cn_id: who.cn_id.into(),
            ready: false,
            host,
            bot: false,
            away: false,
            mentality: Default::default(),
        });
    }

    /// `hello` handling: version, full, playing, password. Rejoining is always allowed.
    ///
    /// `spectate` joins as a watcher: no seat, so `playing` and `full` do not
    /// apply (that is the point), but the password still does. Spectators never
    /// take host and never contribute a fair nonce. A spectator who asks for a
    /// seat (`spectate: false`) **upgrades in place** -- same member id, same
    /// token -- once one is free; they already passed the password when they
    /// sat down to watch.
    pub fn join(
        &mut self,
        who: NewMember,
        password: &str,
        version: &str,
        spectate: bool,
    ) -> ApiResult<i32> {
        let existing = self.member_of_session(who.token, who.stable_id, who.account_aliases);
        // A seat asking to spectate stays seated; only a watcher can move up.
        let upgrading = existing.is_some_and(|m| self.is_spectator(m)) && !spectate;
        if let Some(m) = existing {
            if !upgrading {
                if who.token != self.tokens.get(&m).map(String::as_str).unwrap_or("") {
                    self.tokens.insert(m, who.token.into());
                    self.persist();
                }
                // A rejoin is live presence too: refresh the idle backstop so
                // a returning member is not reaped between join and stream.
                self.presence_touch(m, "idle", self.silence_grace());
                return Ok(m);
            }
        }
        if !upgrading {
            if !version.is_empty() && version != net::VERSION {
                return Err(ApiError::reject(net::reject::VERSION));
            }
            if self.info.locked && password != self.password {
                return Err(ApiError::reject(net::reject::PASSWORD));
            }
        }
        if !spectate {
            if self.info.playing {
                return Err(ApiError::reject(net::reject::PLAYING));
            }
            if self.info.is_full() {
                return Err(ApiError::reject(net::reject::FULL));
            }
        }
        if upgrading {
            let id = existing.expect("upgrading implies existing");
            self.info.spectators.retain(|s| s.id != id);
            self.push_human_seat(id, &who);
            self.persist();
            // Same `idle` backstop a fresh join gets: the upgrade may be the
            // only request this member makes before the next reaper pass.
            self.presence_touch(id, "idle", self.silence_grace());
            self.notify();
            return Ok(id);
        }
        let id = self.next_member;
        self.next_member += 1;
        if spectate {
            self.info.spectators.push(net::RoomSpectator {
                id,
                player: net::clean_name(who.player),
                persona: who.persona.into(),
                cn_id: who.cn_id.into(),
            });
        } else {
            self.push_human_seat(id, &who);
        }
        self.tokens.insert(id, who.token.into());
        if !who.stable_id.is_empty() {
            self.stable_ids.insert(id, who.stable_id.into());
        }
        self.persist();
        // Presence: an `idle` key covers "joined but no stream yet"; a live
        // SSE stream adds its own. Either keeps the member present. In the
        // lobby the grace is short, so a closed tab does not hold the room.
        self.presence_touch(id, "idle", self.silence_grace());
        self.notify();
        Ok(id)
    }

    /// Leave the room. Mid-match this forfeits -- the caller runs the leave
    /// command on the handle first (see [`Room::match_handle`]), then calls
    /// this. A spectator never forfeits; the caller skips the engine command.
    /// Returns the token that left.
    pub fn leave(&mut self, member: i32) -> Option<String> {
        let token = self.tokens.remove(&member);
        self.stable_ids.remove(&member);
        let _ = self.store.presence_clear(&self.info.id, member);
        // A leaver's nonce goes with them (`docs/FAIRNESS.md`): only the
        // members who actually sit down for the match contribute.
        if let Some(f) = self.fair.as_mut() {
            f.nonces.remove(&member);
        }
        let was_host = self.is_host(member);
        self.info.members.retain(|m| m.id != member);
        self.info.spectators.retain(|s| s.id != member);
        if was_host {
            // The original dissolved the room (the host *was* the server). A dedicated
            // server can keep it alive: hosting passes to the next human.
            if let Some(m) = self.info.members.iter_mut().find(|m| !m.bot) {
                m.host = true;
                m.ready = false;
            }
        }
        // Spectators alone cannot start a game, so they do not keep a room
        // alive -- but a spectator leaving a room that still has players never
        // dissolves it (`humans()` counts seats only).
        if self.humans() == 0 {
            self.dissolve(Msg::new("room.dissolved_empty"));
        } else {
            self.persist();
        }
        self.notify();
        token
    }

    pub fn dissolve(&mut self, reason: Msg) {
        if self.dissolved.is_none() {
            self.dissolved = Some(reason.clone());
            // A dissolved room leaves no trace: the room record, its match blob
            // and any in-progress record log go, so a restart does not
            // resurrect it. The **sealed** record (`record:{id}:last`) remains
            // until its TTL -- a participant may still want last match's replay.
            let _ = self.store.room_del(&self.info.id);
            let _ = self.store.match_del(&self.info.id);
            let _ = self.store.record_log_del(&self.info.id);
            let _ = self.store.rec_meta_del(&self.info.id);
            let _ = self.tx.send(Note::Dissolved(reason.clone()));
            let _ = self.store.publish(
                crate::store::NOTE_CHANNEL,
                &serde_json::json!({ "room": self.info.id, "kind": "dissolved", "reason": reason })
                    .to_string(),
            );
        }
    }

    pub fn set_ready(&mut self, member: i32, on: bool) -> ApiResult<()> {
        if self.info.playing {
            return Err(ApiError::bad("err.room.playing"));
        }
        let m = self
            .info
            .members
            .iter_mut()
            .find(|m| m.id == member)
            .ok_or_else(|| ApiError::bad("err.room.not_member"))?;
        m.ready = on;
        self.persist();
        self.notify();
        Ok(())
    }

    /// `names`: the data's bot name list (`match_rules.json`). `mentality` is
    /// the bot's decision policy; it rides the room record and is applied when
    /// the match starts (`Match::new` copies it onto the seat).
    pub fn add_bot(
        &mut self,
        member: i32,
        names: &[String],
        mentality: game_core::state::BotMentality,
    ) -> ApiResult<()> {
        self.host_only(member)?;
        if self.info.playing {
            return Err(ApiError::bad("err.room.bot_add_playing"));
        }
        if self.info.is_full() {
            return Err(ApiError::reject(net::reject::FULL));
        }
        let id = self.next_member;
        self.next_member += 1;
        let player = net::bot_name(names, self.info.members.iter().map(|m| m.player.as_str()));
        self.info.members.push(RoomMember {
            id,
            player,
            ready: true,
            bot: true,
            mentality,
            ..Default::default()
        });
        self.persist();
        self.notify();
        Ok(())
    }

    pub fn remove_bot(&mut self, member: i32, bot: i32) -> ApiResult<()> {
        self.host_only(member)?;
        if self.info.playing {
            return Err(ApiError::bad("err.room.bot_remove_playing"));
        }
        let before = self.info.members.len();
        self.info.members.retain(|m| !(m.id == bot && m.bot));
        if self.info.members.len() == before {
            return Err(ApiError::bad("err.room.no_such_bot"));
        }
        self.persist();
        self.notify();
        Ok(())
    }

    pub fn set_weights(
        &mut self,
        member: i32,
        w: ScoreWeights,
        rules_default: ScoreWeights,
    ) -> ApiResult<()> {
        self.host_only(member)?;
        if self.info.playing {
            return Err(ApiError::bad("err.room.playing"));
        }
        self.info.weights = w.sanitized(rules_default);
        self.persist();
        self.notify();
        Ok(())
    }

    /// Host-only edit of the match clock / timer settings (the `weights`
    /// sibling). Sanitized server-side to `ClockSettings::MIN..=MAX`.
    pub fn set_clock(&mut self, member: i32, c: game_core::clock::ClockSettings) -> ApiResult<()> {
        self.host_only(member)?;
        if self.info.playing {
            return Err(ApiError::bad("err.room.playing"));
        }
        self.info.clock = c.sanitized();
        self.persist();
        self.notify();
        Ok(())
    }

    fn host_only(&self, member: i32) -> ApiResult<()> {
        if self.is_host(member) {
            Ok(())
        } else {
            Err(ApiError::forbidden("err.room.host_only"))
        }
    }

    /// Start a match. Without `force`, everyone must be ready and the player count
    /// must fit the mode (Casual 3-10, Ranked 5-6).
    ///
    /// `step` is the tick quantum this match will run on (`0.05 * time_scale`,
    /// see `docs/REPLAY.md` §1): the record seals it into its header so a
    /// replay reproduces the same `tick(dt)` f32s.
    ///
    /// This creates the match, immediately (`docs/FAIRNESS.md`). The
    /// commitment was published at **room creation** -- before any nonce could
    /// exist -- and the player nonces were collected as their members entered
    /// the room. The nonces of exactly the members who sit down are mixed in;
    /// anything else (a leaver, a kicked member) is dropped. A member without
    /// a nonce is simply absent. Nothing waits on anybody.
    pub fn start(&mut self, member: i32, force: bool, step: f32) -> ApiResult<()> {
        self.host_only(member)?;
        if self.info.playing {
            return Err(ApiError::bad("err.room.started"));
        }
        let n = self.info.members.len();
        let (lo, hi) = self.info.player_range();
        if n > hi {
            return Err(ApiError::bad(
                Msg::new("err.room.too_many").i("max", hi as i64),
            ));
        }
        if n < 2 {
            return Err(ApiError::bad("err.room.too_few"));
        }
        if !force {
            if n < lo {
                return Err(ApiError::bad(
                    Msg::new(if self.info.ranked {
                        "err.room.short_ranked"
                    } else {
                        "err.room.short_casual"
                    })
                    .i("min", lo as i64),
                ));
            }
            if self
                .info
                .members
                .iter()
                .any(|m| !m.host && !m.bot && !m.ready)
            {
                return Err(ApiError::bad("err.room.not_ready"));
            }
        }
        let mode = self.info.mode();
        // Advanced bots are answered by the server's `bot-service`
        // (`docs/BOT.md` B5). With no service attached they play as standard
        // engine bots instead -- the rewrite covers both the match and its
        // record, so a replay starts the same table.
        let mut members = self.info.members.clone();
        if !self.bot_search {
            for m in &mut members {
                if m.bot && m.mentality == game_core::state::BotMentality::Advanced {
                    m.mentality = game_core::state::BotMentality::Standard;
                }
            }
        }
        // Commit-reveal (`docs/FAIRNESS.md`): the slot was drawn at room
        // creation and is already published. Take the nonces of exactly the
        // members in this match (ascending member id -- the derivation sorts,
        // and the record stores them sorted too) and drop the rest.
        let f = self
            .fair
            .as_ref()
            .filter(|f| !f.consumed)
            .ok_or_else(|| ApiError::bad("err.fair.closed"))?;
        let (seed, salt, commit) = (f.seed, f.salt, f.commit.clone());
        let seated: std::collections::BTreeSet<i32> = members.iter().map(|m| m.id).collect();
        let nonces: Vec<(i32, [u8; 32])> = f
            .nonces
            .iter()
            .filter(|(m, _)| seated.contains(m))
            .map(|(&m, &n)| (m, n))
            .collect();
        let derived = fair::derive_match_seed(&seed, &nonces);
        // Clock settings are part of the canonical room settings the record
        // header binds (`docs/FAIRNESS.md` §1.3). When they are default the
        // canon string remains byte-identical to pre-settings records.
        let mut canon = CanonSettings::new(mode, step, &self.info.weights, &members);
        canon.clock = self.info.clock;
        let settings = canon.canon();
        let (blob, board) = self
            .engine
            .new_match(
                &members,
                derived,
                mode as i32,
                &self.info.weights,
                self.info.clock,
            )
            .map_err(|e| ApiError::bad(e.as_str()))?;
        // The record starts from the same inputs `new_match` got, plus the
        // engine's own identity (`docs/REPLAY.md` §4) and the full
        // commit-reveal material (`docs/FAIRNESS.md`). The openings are in
        // this server-side log line only; the sealed record copies them out
        // after the match.
        let stamp = self.engine.info().map_err(|e| ApiError::bad(e.as_str()))?;
        let entries: Vec<NonceEntry> = nonces
            .iter()
            .map(|(m, n)| NonceEntry {
                member: *m,
                nonce: fair::hex32(n),
            })
            .collect();
        let head = RecordHead {
            match_id: crate::state::random_hex(8),
            init: Init::Seed(MatchSetup {
                members,
                seed: 0,
                seed256: Some(Seed256(derived)),
                weights: self.info.weights,
                clock: Some(self.info.clock),
                // Fresh match: code-default rule params (empty map). The board
                // rides in the record so a replay does not re-read host tables.
                rule_params: Default::default(),
                board: Some(board),
            }),
            stamp,
            step,
            created: crate::state::now_stamp(),
            mode: mode as i32,
            fair: Some(Fairness {
                v: fair::FAIR_VERSION,
                commit,
                seed: fair::hex32(&seed),
                salt: fair::hex32(&salt),
                nonces: entries,
                settings,
            }),
        };
        let participants = self.info.members.iter().map(|m| m.id).collect();
        let m = MatchHandle::start(
            self.info.id.clone(),
            self.store.clone(),
            self.engine.clone(),
            blob,
            head,
            participants,
        )
        .map_err(|e| ApiError::bad(e.as_str()))?;
        self.game = Some(Arc::new(m));
        // The slot is consumed: its commit remains up for the running match
        // (people copy it from there), and the next one is rolled when this
        // match ends.
        if let Some(f) = self.fair.as_mut() {
            f.consumed = true;
        }
        self.info.playing = true;
        self.persist();
        for m in &mut self.info.members {
            m.away = false;
            if !m.host && !m.bot {
                m.ready = false;
            }
        }
        self.extend_match_presence();
        self.notify();
        Ok(())
    }

    /// One human's entropy contribution (`docs/FAIRNESS.md`): 32 bytes as
    /// hex, collected as the member enters the room and re-accepted (last
    /// write wins) until a match consumes the slot. A member that never posts
    /// is simply absent from the derived seed; one that leaves before the
    /// start has its nonce dropped with it. Nobody sees anyone else's nonce
    /// until the sealed record -- and the server's seed was committed at room
    /// creation, before any nonce existed, so it cannot adapt either.
    pub fn submit_nonce(&mut self, member: i32, nonce_hex: &str) -> ApiResult<()> {
        let Some(f) = self.fair.as_mut() else {
            return Err(ApiError::bad("err.fair.closed"));
        };
        if f.consumed {
            return Err(ApiError::bad("err.fair.closed"));
        }
        if self.info.members.iter().any(|m| m.id == member && m.bot) {
            return Err(ApiError::bad("err.fair.not_human"));
        }
        let nonce = fair::unhex32(nonce_hex)
            .map_err(|e| ApiError::bad(Msg::new("err.fair.nonce").text("detail", e)))?;
        f.nonces.insert(member, nonce);
        self.persist();
        Ok(())
    }

    /// Test-only: the openings of this room's commit-reveal state (hex seed,
    /// hex salt), so a leak scan can assert they never appear in a
    /// client-facing payload. Server-side; never in a RoomInfo / view / SSE frame.
    #[doc(hidden)]
    pub fn debug_fair_openings(&self) -> Option<(String, String)> {
        self.fair
            .as_ref()
            .map(|f| (fair::hex32(&f.seed), fair::hex32(&f.salt)))
    }

    /// Test-only: replace the consumed commit-reveal slot with a fresh,
    /// unconsumed one (persisted) -- the post-roll shape a finished match
    /// leaves behind, where `fair_needs_roll()` is already false. Proves the
    /// end reset is not carried by `roll_fair`'s own persist.
    #[doc(hidden)]
    pub fn debug_fresh_fair(&mut self) {
        let Ok(stamp) = self.engine.info() else {
            return;
        };
        let f = FairState::fresh(&stamp);
        self.info.fair = Some(FairPublic {
            commit: f.commit.clone(),
        });
        self.fair = Some(f);
        self.persist();
    }

    /// Draw a fresh commit-reveal slot for the next match and publish its
    /// commitment (`docs/FAIRNESS.md`). Called at room creation and again
    /// whenever a match ends -- always before that match's nonces can arrive,
    /// so the server is committed first. Clients re-submit automatically when
    /// they see the new commit; nobody waits.
    pub fn roll_fair(&mut self) -> Result<(), String> {
        let stamp = self.engine.info()?;
        let f = FairState::fresh(&stamp);
        self.info.fair = Some(FairPublic {
            commit: f.commit.clone(),
        });
        self.fair = Some(f);
        self.persist();
        self.notify();
        Ok(())
    }

    /// True when the last match consumed the slot and the next one has not
    /// been rolled yet -- what the room ticker uses to roll it the moment the
    /// match ends (and to recover if a roll failed).
    pub fn fair_needs_roll(&self) -> bool {
        self.fair.as_ref().is_some_and(|f| f.consumed) && !self.info.playing
    }

    /// The running match, if play is live. Clone it out and **drop the room
    /// lock** before calling into it -- the round-trip must not hold the lock.
    pub fn match_handle(&self) -> Option<Arc<MatchHandle>> {
        self.game.clone().filter(|_| self.info.playing)
    }

    /// The match a **viewer frame** may be built from: the live one, or the
    /// sealed one the room still holds after the end reset. `playing = false`
    /// lands before the SSE pump's next poll, so `match_handle` alone would
    /// stop the final `ended` frame -- the results screen, its reward write
    /// and the replay download with it. The handle is stateless over the
    /// store's blob, so a stale one still reads the current match. No
    /// worker round-trip; the caller drops the room lock before `frames`.
    pub fn frame_handle(&self) -> Option<Arc<MatchHandle>> {
        self.game.clone()
    }

    // ---------------------------------------------------------------- presence

    /// Refresh one presence key of `member` (a live stream id, or `"idle"` for
    /// the join / post-stream grace period). The TTL is what makes a stream a
    /// dead process stopped refreshing vanish on its own.
    fn presence_touch(&self, member: i32, stream: &str, ttl: std::time::Duration) {
        let _ =
            self.store
                .presence_set(&self.info.id, member, stream, ttl.as_millis().max(1) as u64);
    }

    /// Note a stream opening. `stream` is this connection's presence key (the
    /// SSE pump refreshes it on its keep-alive). Returns true when the member
    /// had been marked away and is back -- the caller then runs `member_back`
    /// on the handle (with the room lock dropped).
    pub fn stream_opened(&mut self, member: i32, stream: &str) -> bool {
        self.presence_touch(member, stream, self.sse_presence_ttl());
        // The idle key is a backstop only; a live stream is the real presence.
        // Refreshing it costs nothing and keeps the count honest if the stream
        // key races its TTL.
        self.presence_touch(member, "idle", self.silence_grace());
        let mut back = false;
        if let Some(m) = self.info.members.iter_mut().find(|m| m.id == member) {
            if m.away {
                m.away = false;
                back = true;
            }
        }
        if back {
            self.persist();
            self.notify();
        }
        back
    }

    /// That stream closed. The `idle` key takes over for the room's silence
    /// grace, so a member whose last stream just dropped is not reaped
    /// instantly. In the lobby that grace is [`Self::lobby_presence_timeout`]
    /// (shorter, so a closed tab does not leave the room listed); a live match
    /// keeps [`Self::presence_timeout`] for reconnect. Returns true only when
    /// no other active stream remains.
    pub fn stream_closed(&mut self, member: i32, stream: &str) -> bool {
        let _ = self.store.presence_del(&self.info.id, member, stream);
        let grace = self.silence_grace();
        self.presence_touch(member, "idle", grace);
        self.store
            .presence_stream_count(&self.info.id, member)
            .unwrap_or(1)
            == 0
    }

    /// Silence grace for a member with no live stream: the short lobby grace
    /// while the room is not playing, the longer match grace while it is (so
    /// a refresh/dropped connection can reconnect). Never longer than the
    /// configured `presence_timeout` (tests set it short).
    fn silence_grace(&self) -> std::time::Duration {
        if self.info.playing {
            self.presence_timeout
        } else {
            self.lobby_presence_timeout.min(self.presence_timeout)
        }
    }

    /// How long one SSE stream's key lives without a refresh. The pump
    /// refreshes it every loop (~2 s); this bound is what drops a stream a
    /// dead process stopped refreshing. Deliberately **not** the presence
    /// timeout -- that is the `idle` key's job (the away timer).
    fn sse_presence_ttl(&self) -> std::time::Duration {
        std::time::Duration::from_secs(60)
    }

    /// A match just ended: members that are still streamless keep only the
    /// short lobby grace instead of the long match reconnect grace, so an
    /// offline member is removed promptly now that the room is back in the
    /// lobby. Streams that are live are left untouched.
    pub fn trim_lobby_presence(&mut self) {
        if self.info.playing {
            return;
        }
        let grace = self.silence_grace();
        let ids: Vec<i32> = self
            .info
            .members
            .iter()
            .filter(|m| !m.bot)
            .map(|m| m.id)
            .chain(self.info.spectators.iter().map(|s| s.id))
            .collect();
        for id in ids {
            if self.store.presence_count(&self.info.id, id).unwrap_or(0) > 0
                && self
                    .store
                    .presence_stream_count(&self.info.id, id)
                    .unwrap_or(1)
                    == 0
            {
                self.presence_touch(id, "idle", grace);
            }
        }
    }

    /// A match just started: a streamless human who was present in the lobby
    /// keeps the longer match reconnect grace rather than the short lobby one.
    pub fn extend_match_presence(&mut self) {
        if !self.info.playing {
            return;
        }
        let ids: Vec<i32> = self
            .info
            .members
            .iter()
            .filter(|m| !m.bot)
            .map(|m| m.id)
            .collect();
        for id in ids {
            if self.store.presence_count(&self.info.id, id).unwrap_or(0) > 0
                && self
                    .store
                    .presence_stream_count(&self.info.id, id)
                    .unwrap_or(1)
                    == 0
            {
                self.presence_touch(id, "idle", self.presence_timeout);
            }
        }
    }

    /// Apply presence time-outs. Returns the members dropped mid-match (the
    /// caller runs `member_left` on the handle and clears them) and, outside a
    /// match, the tokens removed from the room.
    ///
    /// A member is stale when **no** presence key of theirs is alive -- no
    /// live stream on any process, and the post-drop grace has expired. The
    /// timeout is baked into the keys' TTLs ([`Self::presence_touch`]); the
    /// argument here is the reaper's own view of it and must agree.
    ///
    /// A seat marked `away` during a match is **not** skipped for ever: once
    /// the match ends (`playing = false`) and they still have no live presence,
    /// the same stale scan removes them (dissolving the room if they were the
    /// last human, or passing host to the next human). This is what keeps an
    /// offline host from parking a finished room in the lobby indefinitely.
    ///
    /// Spectators are never marked `away` and never handed to the AI: a stale
    /// one is simply removed from the room.
    pub fn tick_presence(&mut self, timeout: std::time::Duration) -> (Vec<i32>, Vec<String>) {
        let _ = timeout; // the TTLs set at stream_opened/join carry it
        let mut dropped = vec![];
        let mut removed = vec![];
        let stale: Vec<i32> = self
            .info
            .members
            .iter()
            .filter(|m| {
                !m.bot
                    && !(self.info.playing && m.away)
                    && self.store.presence_count(&self.info.id, m.id).unwrap_or(1) == 0
            })
            .map(|m| m.id)
            .collect();
        for m in stale {
            if self.info.playing {
                if let Some(x) = self.info.members.iter_mut().find(|x| x.id == m) {
                    x.away = true;
                }
                dropped.push(m);
            } else if let Some(t) = self.leave(m) {
                removed.push(t);
            }
        }
        // A disconnected spectator has no seat to hand over: drop them the way
        // a silent lobby member is dropped. `leave` is safe here because a
        // spectator never dissolves a room that still has players.
        //
        // Unlike the seat scan (which must notice an away seat promptly so the
        // AI can take it), nothing waits on a watcher -- presence keys expire
        // after `presence_timeout`, so a 1 s cadence is plenty and keeps this
        // off the per-tick store round-trip.
        if self.last_spectator_scan.elapsed() >= std::time::Duration::from_secs(1) {
            self.last_spectator_scan = std::time::Instant::now();
            let stale_spec: Vec<i32> = self
                .info
                .spectators
                .iter()
                .filter(|s| self.store.presence_count(&self.info.id, s.id).unwrap_or(1) == 0)
                .map(|s| s.id)
                .collect();
            for s in stale_spec {
                if let Some(t) = self.leave(s) {
                    removed.push(t);
                }
            }
        }
        if !dropped.is_empty() {
            // `away` rides the room record so a restart still knows who is on
            // the AI (and so another instance's SSE sees the change).
            self.persist();
        }
        (dropped, removed)
    }
}
