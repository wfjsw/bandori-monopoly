//! The rules worker: one operation on one match, given the whole match.
//!
//! This is the library form -- [`handle`] is the whole protocol, so both the
//! `rules-worker` binary (stdio) and the server's in-process backend drive the
//! same code. Nothing is retained between calls; see the binary's docs for the
//! request shape.
//!
//! Recording (`docs/REPLAY.md` §4) rides on top of the same protocol: `info`
//! hands out the [`EngineStamp`], every **mutating** op carries a turn-boundary
//! checkpoint when the turn key moved, and `replay` re-runs a `.bdrec` and
//! reports the hash it ended on.

use game_core::data::GameData;
use game_core::engine::{CardRules, Match, StubRules, SAVE_VERSION};
use game_core::net::{NetMessage, RoomMember};
use game_core::record::{decode_record, hash_save, EngineStamp, Replayer, RECORD_VERSION};
use game_core::scoring::ScoreWeights;
use game_core::MatchMode;
use game_rules::WasmRules;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Immutable content loaded once: game tables and card modules. Read-only
/// across requests -- this is the crate's only cross-request data, and it is
/// never written.
pub struct Ctx {
    pub data: Arc<GameData>,
    pub rules: Arc<dyn CardRules>,
    /// `EngineStamp::data_sha256`. Always empty on this build: the tables a
    /// replay depends on ride in `MatchSetup`, not in a host-side hash.
    pub data_sha256: String,
    /// The last state blob this process was sent, for the hash-only protocol
    /// ([`Ctx::resolve_state`]). One entry is enough: the pool sends the new
    /// blob with every mutating reply, so consecutive ops carry the same
    /// string and a hit stays hot; a miss costs one full frame, never
    /// correctness.
    state: Mutex<Option<CachedState>>,
}

struct CachedState {
    hash: u64,
    len: usize,
    state: Arc<String>,
}

impl Ctx {
    /// Wrap already-loaded tables. Used by the server's in-process backend.
    pub fn new(data: Arc<GameData>, rules: Arc<dyn CardRules>) -> Self {
        Self {
            data,
            rules,
            data_sha256: String::new(),
            state: Mutex::new(None),
        }
    }

    /// Record where the game tables came from, so the [`EngineStamp`] can name
    /// them. Kept for API compatibility; this build always writes `""`.
    pub fn with_data_sha(mut self, sha: impl Into<String>) -> Self {
        self.data_sha256 = sha.into();
        self
    }

    /// Load the game tables and card modules once. Read-only from here on.
    /// `data_sha256` remains empty -- the record carries its own board and rule
    /// parameters (`MatchSetup`), so host tables are not part of a record's
    /// identity.
    ///
    /// Order matters: the ruleset loads first (it does not need the tables) and
    /// its [`game_rules::Ruleset::roster`] supplies the tables' roster (ABI v63).
    pub fn load(data_dir: &std::path::Path, rules_dir: &std::path::Path) -> Self {
        let ruleset = match game_rules::Ruleset::load_dir(rules_dir) {
            Ok(Some(set)) => {
                eprintln!(
                    "card modules: {} loaded from {}",
                    set.module_count(),
                    rules_dir.display()
                );
                Some(set)
            }
            Ok(None) => {
                eprintln!(
                    "no card modules in {} -- cards have no effect",
                    rules_dir.display()
                );
                None
            }
            Err(e) => {
                eprintln!("card modules failed to load: {e:?} -- falling back to no effects");
                None
            }
        };
        let roster = ruleset.as_ref().map(|s| s.roster()).unwrap_or_default();
        let data = Arc::new(
            GameData::load(
                |f| std::fs::read_to_string(data_dir.join(f)).map_err(|e| e.to_string()),
                roster,
            )
            .unwrap_or_else(|e| panic!("cannot load game data from {}: {e}", data_dir.display())),
        );
        let rules: Arc<dyn CardRules> = match ruleset {
            Some(set) => Arc::new(WasmRules::new(set, data.clone())),
            None => Arc::new(StubRules),
        };
        Self {
            data,
            rules,
            data_sha256: String::new(),
            state: Mutex::new(None),
        }
    }

    /// Resolve the state a request names. A body carries `state` inline (and
    /// optionally its `stateHash` / `stateLen` for the check) or, when the
    /// sender knows this process already holds that exact string, only the
    /// hash pair. A mismatched or unknown pair errors so the sender can retry
    /// with the body -- it never guesses. The returned body is passed to `run`
    /// separately, allowing a full body to move out of the request unchanged.
    fn resolve_state(&self, req: &mut Value) -> Result<Option<Arc<String>>, String> {
        let Some(obj) = req.as_object_mut() else {
            return Ok(None);
        };
        let hash = obj.get("stateHash").and_then(Value::as_u64);
        let len = obj
            .get("stateLen")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok());
        let body = match obj.remove("state") {
            Some(Value::String(state)) => Some(state),
            Some(other) => {
                obj.insert("state".into(), other);
                None
            }
            None => None,
        };
        if let Some(state) = body {
            let (h, l) = (game_core::record::fnv1a64(state.as_bytes()), state.len());
            if let (Some(want), Some(want_len)) = (hash, len) {
                if want != h || want_len != l {
                    return Err("state hash mismatch".into());
                }
            }
            let state = Arc::new(state);
            *self.state.lock().unwrap() = Some(CachedState {
                hash: h,
                len: l,
                state: state.clone(),
            });
            return Ok(Some(state));
        }
        let (Some(want), Some(want_len)) = (hash, len) else {
            return Ok(None); // the op names no state (`new`, `replay`, `info`)
        };
        let guard = self.state.lock().unwrap();
        match guard.as_ref() {
            Some(c) if c.hash == want && c.len == want_len => Ok(Some(c.state.clone())),
            Some(_) => Err("state cache miss".into()),
            None => Err("state cache empty".into()),
        }
    }

    /// The [`EngineStamp`] of the engine this worker is running. `format` /
    /// `save_version` come from game-core, `abi` from `card-sdk`, the ruleset
    /// hash from the loaded card modules (`"stub"` without any) and the data
    /// hash from [`Ctx::load`] / [`Ctx::with_data_sha`].
    ///
    /// `bundle` names the engine bundle a browser can replay the record with
    /// (`docs/REPLAY.md` §9). The server binary is not the browser glue, so
    /// the glue identity comes from the build it was deployed with: the
    /// `BD_GLUE_SHA` env var, or the `glueSha256` in the file `BD_ENGINE_ID`
    /// (default `webui/src/wasm/engine_id.json`, written by
    /// `tools/build-glue.mjs`). Same deploy, same ruleset and data -- the
    /// same stamp a browser session of that build seals. With neither, the
    /// bundle is empty ("unknown") and the loader falls back to matching the
    /// other fields.
    pub fn stamp(&self) -> EngineStamp {
        let stamp = EngineStamp {
            format: RECORD_VERSION,
            save_version: SAVE_VERSION,
            abi: game_rules::ABI_VERSION as u32,
            ruleset_sha256: self.rules.ruleset_sha256().unwrap_or("stub").to_string(),
            data_sha256: self.data_sha256.clone(),
            engine: "game-core".into(),
            build: env!("CARGO_PKG_VERSION").into(),
            bundle: String::new(),
        };
        let bundle = game_core::record::bundle_id(&deployed_glue_sha(), &stamp);
        EngineStamp { bundle, ..stamp }
    }
}

/// Where the glue identity file is looked for when neither env var names it,
/// most specific first:
///
/// 1. `engine_id.json` beside this worker binary -- what a production deploy
///    ships (`tools/deploy-production.sh`); the live working directory has no
///    source tree, so the repo path alone never resolved there;
/// 2. `webui/src/wasm/engine_id.json` in the repo -- a dev or in-repo server,
///    and the in-process backend started from the checkout.
fn default_identity_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            paths.push(dir.join("engine_id.json"));
        }
    }
    paths.push(PathBuf::from("webui/src/wasm/engine_id.json"));
    paths
}

/// The deployed build's glue identity (see [`Ctx::stamp`]). Cached: the
/// environment and the file do not move under a running server.
fn deployed_glue_sha() -> String {
    use std::sync::OnceLock;
    static SHA: OnceLock<String> = OnceLock::new();
    SHA.get_or_init(|| {
        if let Ok(s) = std::env::var("BD_GLUE_SHA") {
            let s = s.trim().to_string();
            if !s.is_empty() {
                return s;
            }
        }
        // An explicit path is authoritative: do not silently fall back to
        // another file when the operator named one.
        let candidates = match std::env::var("BD_ENGINE_ID") {
            Ok(p) if !p.trim().is_empty() => vec![PathBuf::from(p.trim())],
            _ => default_identity_paths(),
        };
        let mut problems = Vec::new();
        for path in candidates {
            let text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    problems.push(format!("{}: {e}", path.display()));
                    continue;
                }
            };
            let v: serde_json::Value = match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(e) => {
                    problems.push(format!("{}: {e}", path.display()));
                    continue;
                }
            };
            return v
                .get("glueSha256")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string();
        }
        eprintln!(
            "no BD_GLUE_SHA and no readable engine identity ({}) -- records get an empty engine bundle id",
            problems.join("; ")
        );
        String::new()
    })
    .clone()
}

/// One request. `req` is trusted only to be JSON -- every field is validated
/// here and a problem becomes an error response, never a panic.
pub fn handle(ctx: &Ctx, req: Value) -> Value {
    // Every request rebuilds its match from the blob (`new` / `restore` /
    // `replay`), so the Rust stack that held a paused prompt's resolving
    // frames is gone by now. The store is a thread-local on a process that
    // round-robins rooms, so without this the next request -- possibly
    // another room's -- inherits them.
    game_rules::reset_resolving();
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let mut req = req;
    let resolved_state = match ctx.resolve_state(&mut req) {
        Ok(state) => state,
        Err(e) => {
            let mut v = json!({"ok": false, "error": e});
            if !id.is_null() {
                v["id"] = id;
            }
            return v;
        }
    };
    let state = resolved_state.as_ref().map(|s| s.as_str());
    let reply = match run(ctx, &req, state) {
        Ok(v) => v,
        Err(e) => json!({"ok": false, "error": e}),
    };
    // Echo the caller's id so responses can be matched to requests out of order.
    let mut obj = reply.as_object().cloned().unwrap_or_default();
    obj.insert("id".into(), id);
    if let Some(state) = obj.get("state").and_then(Value::as_str) {
        let hash = game_core::record::fnv1a64(state.as_bytes());
        let len = state.len();
        obj.insert("stateHash".into(), json!(hash));
        obj.insert("stateLen".into(), json!(len));
    }
    Value::Object(obj)
}

/// `MatchState`'s turn key `(round, turn)`. A change opens a checkpoint.
fn turn_key(m: &Match) -> (i32, i32) {
    let st = m.state();
    (st.round, st.turn)
}

fn run(ctx: &Ctx, req: &Value, state: Option<&str>) -> Result<Value, String> {
    let op = req.get("op").and_then(Value::as_str).unwrap_or("");
    match op {
        // Liveness / observability. No match state is involved.
        "ping" => Ok(json!({"ok": true})),

        // The engine's identity, for a record's `EngineStamp` (docs/REPLAY.md §4).
        "info" => Ok(json!({"ok": true, "stamp": ctx.stamp()})),

        "new" => {
            let members: Vec<RoomMember> = parse(req, "members")?;
            let mode = req.get("mode").and_then(Value::as_i64).unwrap_or(0) as i32;
            let weights: ScoreWeights = match req.get("weights") {
                None | Some(Value::Null) => ScoreWeights::default(),
                Some(w) => {
                    serde_json::from_value(w.clone()).map_err(|e| format!("weights: {e}"))?
                }
            };
            // Optional match clock / timer settings (camelCase `ClockSettings`).
            // Absent = defaults with the new semantics (the pre-settings
            // legacy path is record restore only -- `MatchSetup::clock: None`).
            let clock: game_core::clock::ClockSettings = match req.get("clock") {
                None | Some(Value::Null) => Default::default(),
                Some(c) => serde_json::from_value::<game_core::clock::ClockSettings>(c.clone())
                    .map_err(|e| format!("clock: {e}"))?
                    .sanitized(),
            };
            // Prefer the derived 256-bit seed (every new match,
            // `docs/FAIRNESS.md`); a bare u64 `seed` is the legacy path, kept
            // for pre-fairness callers and tests only.
            // G-FLOW-12 / G-FLOW-14: refuse a seat count the book forbids.
            let mode = MatchMode::from_i32(mode).unwrap_or_default();
            mode.check_seats(members.len())?;
            let mut m = match req.get("seed256").and_then(Value::as_str) {
                Some(hex) => {
                    let key = game_core::fair::unhex32(hex).map_err(|e| format!("seed256: {e}"))?;
                    Match::new_seeded_with_clock(
                        ctx.data.clone(),
                        ctx.rules.clone(),
                        &members,
                        game_core::rng::Seed256(key),
                        mode,
                        weights,
                        clock,
                        false,
                    )
                }
                None => {
                    let seed = req.get("seed").and_then(Value::as_u64).unwrap_or(1);
                    Match::new_with_clock(
                        ctx.data.clone(),
                        ctx.rules.clone(),
                        &members,
                        seed,
                        mode,
                        weights,
                        clock,
                        false,
                    )
                }
            };
            // Fresh match: code-default rule params. Stamp the host board onto
            // the match so `save()` (and the record's `MatchSetup::board`) is
            // self-contained for replay.
            m.set_board(ctx.data.tiles.clone());
            Ok(json!({
                "ok": true,
                "state": m.save(),
                "board": ctx.data.tiles,
            }))
        }

        // Mutating ops: restore -> op -> save. The caller gets the new blob and
        // is responsible for keeping it; the worker forgets it here. Each one
        // also reports the turn-boundary checkpoint when the turn key
        // moved, so the server can append it to the record log
        // (`docs/REPLAY.md` §4).
        "act" | "tick" | "quick_start" | "finish" | "anim_done" | "order_ready" => {
            let mut m = restore(ctx, state)?;
            let before = turn_key(&m);
            // The drive list is what the tick loop claims for the bot service;
            // it rides the tick reply so a beat costs one round-trip, not two.
            let mut drive: Option<Vec<i32>> = None;
            // The pre-op blob, for the one op whose "changed" is not the
            // engine's broadcast flag: a refused act returns `Ok` too, and so
            // do a couple of accepted no-ops (an empty `preselect`, a
            // duplicate `end`). Only a byte comparison answers "did the state
            // move" for all of them; `take_changed()` would miss `preselect`,
            // which mutates the hidden pick intent without setting it.
            let mut act_before: Option<String> = None;
            let out = match op {
                "act" => {
                    let member = req.get("member").and_then(Value::as_i64).unwrap_or(0) as i32;
                    let cmd: NetMessage = parse(req, "cmd")?;
                    act_before = state.map(str::to_string);
                    // "" on success, else the `Msg` JSON the client renders.
                    match m.act(member, &cmd) {
                        Ok(()) => Value::Null,
                        Err(e) => serde_json::to_value(&e).unwrap_or(Value::Null),
                    }
                }
                "tick" => {
                    let dt = req.get("dt").and_then(Value::as_f64).unwrap_or(0.05) as f32;
                    m.tick(dt);
                    drive = Some(m.drive());
                    Value::Null
                }
                "quick_start" => {
                    m.quick_start();
                    Value::Null
                }
                "anim_done" => {
                    let member = req.get("member").and_then(Value::as_i64).unwrap_or(0) as i32;
                    let seq = req.get("seq").and_then(Value::as_i64).unwrap_or(0) as i32;
                    let released = m.anim_done(member, seq);
                    // Report whether this ack was accepted (it clears that
                    // seat from the hold; a stale one is a no-op). Carried as
                    // `released`, not `error`; `changed` tells the server
                    // whether the blob differs at all (a no-op one does not,
                    // so the write and the log line are skipped).
                    let mut v = json!({"ok": true, "state": m.save(), "changed": released, "ended": m.ended(), "released": released});
                    if let Some(ckpt) = checkpoint(&m, before) {
                        v["ckpt"] = ckpt;
                    }
                    return Ok(v);
                }
                "order_ready" => {
                    let member = req.get("member").and_then(Value::as_i64).unwrap_or(0) as i32;
                    let ready = m.order_ready(member);
                    // `ready` is whether the ack registered (a repeat / stale
                    // one is a no-op) -- and exactly when the blob differs.
                    let mut v = json!({"ok": true, "state": m.save(), "changed": ready, "ended": m.ended(), "ready": ready});
                    if let Some(ckpt) = checkpoint(&m, before) {
                        v["ckpt"] = ckpt;
                    }
                    return Ok(v);
                }
                _ => {
                    m.finish();
                    Value::Null
                }
            };
            let state = m.save();
            let changed = act_before.as_ref().is_none_or(|b| *b != state);
            let mut v = json!({"ok": true, "state": state, "changed": changed, "ended": m.ended()});
            if let Some(d) = drive {
                v["drive"] = json!(d);
            }
            if !out.is_null() {
                v["error"] = out;
            }
            if let Some(ckpt) = checkpoint(&m, before) {
                v["ckpt"] = ckpt;
            }
            Ok(v)
        }

        // Mutating: a member dropped or returned mid-match.
        "member_left" | "member_back" | "presentation_lost" => {
            let mut m = restore(ctx, state)?;
            let before = turn_key(&m);
            let member = req.get("member").and_then(Value::as_i64).unwrap_or(0) as i32;
            let changed = if op == "member_left" {
                let can_return = req
                    .get("canReturn")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                m.member_left(member, can_return);
                true
            } else if op == "presentation_lost" {
                let match_id = req.get("matchId").and_then(Value::as_i64).unwrap_or(0) as i32;
                m.presentation_lost(member, match_id)
            } else {
                m.member_back(member);
                true
            };
            let mut v =
                json!({"ok": true, "state": m.save(), "changed": changed, "ended": m.ended()});
            if let Some(ckpt) = checkpoint(&m, before) {
                v["ckpt"] = ckpt;
            }
            Ok(v)
        }

        // Read-only ops: the blob comes back unchanged, so it is not echoed.
        // `needExtras` (default false): compute the per-viewer `view_extras`
        // fields (`aiAnswer` / `playable` / `aiPlayable` / `estCost` /
        // `skills`). A human
        // client derives those itself from the seat view (the seat-view
        // engine, `docs/BOT.md` §1) -- skipping here is pure saved work. The
        // bot service asks for them.
        "view" => {
            let m = restore(ctx, state)?;
            let member = req.get("member").and_then(Value::as_i64).unwrap_or(0) as i32;
            let need_extras = req
                .get("needExtras")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            // Quotes are the deed-caption surface: the board draws every
            // caption from them, so a client frame keeps them by default. A
            // caller can opt out per frame (`needQuotes: false`) and a bot
            // frame skips them (`needExtras` alone would otherwise pay it).
            let need_quotes = req
                .get("needQuotes")
                .and_then(Value::as_bool)
                .unwrap_or(!need_extras);
            let mut state = m.state();
            // Per-member prompt countdown: the table-wide `state()` reports the
            // tightest pending human pool; each client sees its own.
            m.personalize_prompt_time(&mut state, member);
            let player_id = state.player_of(member);
            let extra = if need_extras {
                m.view_extras(member)
            } else {
                Value::Null
            };
            // The turn's public play history rides the frame (a seat-view
            // fork's max-plays cap and skill de-dup read it; only the live
            // world has it otherwise). Always present, extras or not.
            let (played, cards_played) = m.played_context();
            // Tile quotes are the deed-popup UI surface: `tile_quotes` walks
            // every tile through the ruleset (~120 ms on a ten-seat frame) and
            // the bot service never reads them. A human view (a client frame)
            // still carries them.
            let quotes = if need_quotes {
                json!(m.tile_quotes(member))
            } else {
                Value::Null
            };
            let mut view = json!({
                "state": state,
                "hand": m.hand_of(member),
                "handNotes": m.hand_notes_of(member),
                "draw": m.draw_of(member),
                "you": member,
                "playerId": player_id,
                "played": played,
                "cardsPlayed": cards_played,
                "tileQuotes": quotes,
                // The viewer's own open look (design G11); nobody else's.
                "inspection": m.inspection_of(member),
            });
            if need_extras {
                view["aiAnswer"] = extra.get("aiAnswer").cloned().unwrap_or(Value::Null);
                view["playable"] = extra.get("playable").cloned().unwrap_or(Value::Null);
                view["aiPlayable"] = extra.get("aiPlayable").cloned().unwrap_or(Value::Null);
                view["estCost"] = extra.get("estCost").cloned().unwrap_or(Value::Null);
                view["skills"] = extra.get("skills").cloned().unwrap_or(Value::Null);
            }
            Ok(json!({ "ok": true, "view": view }))
        }
        "changed" => {
            let mut m = restore(ctx, state)?;
            Ok(json!({"ok": true, "changed": m.take_changed()}))
        }
        "events" => {
            let m = restore(ctx, state)?;
            let since = req.get("since").and_then(Value::as_i64).unwrap_or(0) as i32;
            Ok(json!({"ok": true, "events": m.events_since(since)}))
        }
        "ended" => {
            let m = restore(ctx, state)?;
            Ok(json!({"ok": true, "ended": m.ended()}))
        }
        // `MatchState::drive`: who a host must move now. Taken without a
        // per-viewer frame -- the list is seat-independent, and the server
        // asks once per tick of every playing room.
        "drive" => {
            let m = restore(ctx, state)?;
            Ok(json!({"ok": true, "drive": m.drive()}))
        }

        // Re-run a `.bdrec` and report where it ended. `force`: a stamp
        // mismatch is not this op's business -- the caller has already decided
        // to ask. `final_hash` is the hash of the **derived** final `save()`,
        // which is what the test compares against the blob the server kept.
        "replay" => Ok(replay(ctx, req)?),

        _ => Err(format!("unknown op {op:?}")),
    }
}

/// `{round, turn, hash}` when the turn key moved across `before`.
fn checkpoint(m: &Match, before: (i32, i32)) -> Option<Value> {
    let after = turn_key(m);
    if after == before {
        return None;
    }
    Some(json!({
        "round": after.0,
        "turn": after.1,
        "hash": hash_save(&m.save()),
    }))
}

/// Rebuild the match from the resolved request body. This is the whole
/// statelessness contract in one function: the blob is the match.
fn restore(ctx: &Ctx, state: Option<&str>) -> Result<Match, String> {
    let s = state.ok_or("missing state")?;
    Match::restore(ctx.data.clone(), ctx.rules.clone(), s).map_err(|e| format!("restore: {e}"))
}

fn parse<T: serde::de::DeserializeOwned>(req: &Value, key: &str) -> Result<T, String> {
    let v = req.get(key).ok_or_else(|| format!("missing {key}"))?;
    serde_json::from_value(v.clone()).map_err(|e| format!("{key}: {e}"))
}

/// The `record` argument of the `replay` op: raw `.bdrec` bytes as an array of
/// numbers, or the record JSON as a string. Both land in
/// [`game_core::record::decode_record`], which sniffs zstd / gzip / plain.
fn record_arg(req: &Value) -> Result<Vec<u8>, String> {
    match req.get("record") {
        Some(Value::String(s)) => Ok(s.as_bytes().to_vec()),
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| {
                v.as_u64()
                    .and_then(|n| u8::try_from(n).ok())
                    .ok_or_else(|| "record byte out of range".to_string())
            })
            .collect(),
        _ => Err("missing record".into()),
    }
}

/// `{record}` -> `{final_hash, diverged}`. Drives the log to its end and hashes
/// the `save()` it produced; `diverged` covers a checkpoint that disagreed, an
/// act whose Ok/Err bit differed, **and** a final hash that does not match the
/// one sealed into the record.
///
/// `record` is either the raw `.bdrec` bytes (an array of numbers -- zstd
/// today, plain JSON from an older store) or the record JSON as a string; both
/// are decoded by the shared [`game_core::record::decode_record`], which
/// sniffs the framing.
fn replay(ctx: &Ctx, req: &Value) -> Result<Value, String> {
    // A format-3-and-older log carries no bot commands (those were engine
    // decisions), so its re-armed machine seats need a host policy. Install
    // this process's once (first call wins; the browser glue does the same).
    game_core::record::set_machine_pump(bot_core::sim::pump_bots);
    let bytes = record_arg(req)?;
    let rec = decode_record(&bytes).map_err(|e| e.to_string())?;
    let mut rp = Replayer::new_with_stamp(
        ctx.data.clone(),
        ctx.rules.clone(),
        &rec,
        &ctx.stamp(),
        true,
    )
    .map_err(|e| e.to_string())?;
    // The whole log. `step_ticks` applies the non-tick inputs at the current
    // position along the way, so this walks the body exactly as a player would.
    let mut guard = 0u32;
    let mut last = rp.status().tick;
    while !rp.status().ended {
        let st = rp.step_ticks(256);
        if st.tick == last {
            break; // no progress
        }
        last = st.tick;
        guard += 1;
        if guard > 200_000 {
            return Err("replay did not terminate".into());
        }
    }
    let final_hash = hash_save(&rp.match_ref().save());
    let mut diverged = rp.status().diverged;
    if !rec.body.final_hash.is_empty() && rec.body.final_hash != final_hash {
        diverged = true;
    }
    Ok(json!({
        "ok": true,
        "final_hash": final_hash,
        "diverged": diverged,
        "tick": rp.status().tick,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_paths_try_the_deployed_file_first() {
        let paths = default_identity_paths();
        assert!(paths.len() >= 2, "the repo path must stay as the fallback");
        assert_eq!(
            paths[0].file_name().and_then(|n| n.to_str()),
            Some("engine_id.json"),
            "the deployed identity sits beside the worker binary"
        );
        assert_eq!(
            paths.last().unwrap(),
            &PathBuf::from("webui/src/wasm/engine_id.json")
        );
    }
}
