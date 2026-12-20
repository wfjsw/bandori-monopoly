//! Dedicated server: HTTP GET/POST for commands, Server-Sent Events for updates.
//!
//! | Method | Path | Body | Response |
//! |---|---|---|---|
//! | GET  | `/api/health` | | `{game, version, rooms}` |
//! | POST | `/api/session` | `{player, persona?, cnId?}` | `{token, player}` + cookie |
//! | GET  | `/api/session` | | `{token, player, room, member}` |
//! | GET  | `/api/rooms` | | `RoomInfo[]` |
//! | POST | `/api/rooms` | `{name, ranked, maxPlayers, password, weights?, clock?}` | `{room, you}` |
//! | POST | `/api/rooms/{id}/join` | `{password, version?}` | `{room, you}` or 403/409 `{error, reason}` |
//! | POST | `/api/rooms/{id}/ready` | `{on}` | `RoomInfo` |
//! | POST | `/api/rooms/{id}/bots` | `{op: "add"\|"remove", member?}` | `RoomInfo` (host) |
//! | POST | `/api/rooms/{id}/weights` | `ScoreWeights` | `RoomInfo` (host) |
//! | POST | `/api/rooms/{id}/clock` | `ClockSettings` (`baseTime`, `bonusTime`, `baseRefill`, `banSeconds`, `pickSeconds`, `deckSeconds`, `bankruptAuctionTime`) | `RoomInfo` (host) |
//! | POST | `/api/rooms/{id}/start` | `{force}` | `RoomInfo` (host; creates the match immediately) |
//! | POST | `/api/rooms/{id}/nonce` | `{nonce}` | `RoomInfo` (`docs/FAIRNESS.md` -- on room entry) |
//! | POST | `/api/rooms/{id}/leave` | | `{ok}` |
//! | GET  | `/api/rooms/{id}/state` | | `{room, you, match: {state, hand, handNotes, you, player_id}}` |
//! | POST | `/api/rooms/{id}/act` | `NetMessage` (`act`, `card`, `cards`, `value`, `prompt`, ...) | `{ok}` or 400 `{error}` (refusals write no state, still recorded) |
//! | POST | `/api/rooms/{id}/anim-done` | `{seq}` | `{ok, released}` -- animation ack, clears that seat from the clock hold (no-op acks are not recorded) |
//! | POST | `/api/rooms/{id}/order-ready` | | `{ok, ready}` -- this seat has the rolled order on screen |
//! | GET  | `/api/rooms/{id}/record` | | the last finished match's `.bdrec`, participants only |
//! | GET  | `/api/rooms/{id}/stream` | | SSE, see [`sse`] |
//! | POST | `/api/clock` | `{t1}` (`performance.now()` at send) | `{t1, t2, t3}` monotonic ms (see [`clock`]) |
//!
//! Errors are `{error, reason}` with the original game's Chinese messages; `reason`
//! is set for join rejections (`password`, `full`, `playing`, `version`).

// Server wiring takes long flat argument lists (store, room, seat, options);
// a few wire enums carry one large variant.
#![allow(clippy::too_many_arguments, clippy::large_enum_variant)]
#![allow(clippy::if_same_then_else, clippy::single_match)]

pub mod api;
pub mod archive;
pub mod auth;
pub mod botsvc;
pub mod clock;
pub mod error;
pub mod pool;
pub mod room;
pub mod sse;
pub mod state;
pub mod store;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::ServeDir;

pub use state::Server;

/// Match ticks per second.
pub const TICK_HZ: u64 = 20;

/// Forward room change notes from the store to the local SSE pumps.
///
/// Every process runs one of these. The store's pub/sub is best-effort -- a
/// missed message only delays a pump until its own re-poll -- so this task is
/// an optimisation for latency, never a correctness path.
pub fn spawn_noticer(server: Arc<Server>) {
    let rx = match server.store.subscribe(crate::store::NOTE_CHANNEL) {
        Ok(rx) => rx,
        Err(e) => {
            eprintln!("note subscribe failed ({e}); SSE will rely on re-poll");
            return;
        }
    };
    // One std thread bridges the sync receiver onto the async runtime.
    let (tx, mut notes) = tokio::sync::mpsc::unbounded_channel();
    std::thread::Builder::new()
        .name("note-bridge".into())
        .spawn(move || {
            while let Ok(msg) = rx.recv() {
                if tx.send(msg).is_err() {
                    return;
                }
            }
        })
        .expect("note bridge thread");
    tokio::spawn(async move {
        while let Some(msg) = notes.recv().await {
            let v: serde_json::Value = match serde_json::from_str(&msg.payload) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let Some(room_id) = v.get("room").and_then(|r| r.as_str()) else {
                continue;
            };
            // Only rooms this process is already serving have pumps listening.
            let Some(room) = server.rooms.lock().unwrap().get(room_id).cloned() else {
                continue;
            };
            match v.get("kind").and_then(|k| k.as_str()) {
                Some("dissolved") => {
                    let reason = v
                        .get("reason")
                        .cloned()
                        .and_then(|r| serde_json::from_value(r).ok())
                        .unwrap_or_else(|| game_core::msg::Msg::new("room.dissolved_empty"));
                    let _ = room.lock().unwrap().tx.send(room::Note::Dissolved(reason));
                    server.forget_room(room_id);
                }
                _ => {
                    let _ = room.lock().unwrap().tx.send(room::Note::Changed);
                }
            }
        }
    });
}

pub fn router(
    server: Arc<Server>,
    data_dir: Option<PathBuf>,
    static_dir: Option<PathBuf>,
) -> Router {
    let mut app = Router::new()
        .route("/api/health", get(api::health))
        .route(
            "/api/session",
            post(api::create_session).get(api::get_session),
        )
        .route("/api/builds", get(api::list_builds))
        .route("/builds/{id}/rules/{*file}", get(build_rules))
        .route("/builds/{id}/data/{*file}", get(build_data))
        .route("/api/rooms", get(api::list_rooms).post(api::create_room))
        .route("/api/rooms/{id}/join", post(api::join_room))
        .route("/api/rooms/{id}/ready", post(api::ready))
        .route("/api/rooms/{id}/bots", post(api::bots))
        .route("/api/rooms/{id}/weights", post(api::weights))
        .route("/api/rooms/{id}/clock", post(api::clock))
        .route("/api/rooms/{id}/start", post(api::start))
        .route("/api/rooms/{id}/nonce", post(api::nonce))
        .route("/api/rooms/{id}/leave", post(api::leave))
        .route("/api/rooms/{id}/state", get(api::room_state))
        .route("/api/rooms/{id}/events", get(api::events))
        .route("/api/rooms/{id}/act", post(api::act))
        .route("/api/rooms/{id}/anim-done", post(api::anim_done))
        .route("/api/rooms/{id}/order-ready", post(api::order_ready))
        .route("/api/rooms/{id}/record", get(api::record))
        .route("/api/rooms/{id}/records", get(api::records))
        .route(
            "/api/rooms/{id}/records/{match_id}",
            get(api::archived_record),
        )
        .route("/api/rooms/{id}/stream", get(sse::stream))
        .route("/api/clock", post(api::clock_ping))
        .layer(DefaultBodyLimit::max(game_core::net::MAX_MESSAGE))
        .with_state(server);
    if let Some(dir) = data_dir {
        app = app.nest_service("/data", ServeDir::new(dir));
    }
    if let Some(dir) = static_dir {
        // The web client routes with the History API (/menu, /room/<id>, /play/solo):
        // any page path that is not a file gets index.html so a refresh lands back
        // on the same screen.
        let index = get(spa_index).with_state(dir.join("index.html"));
        app = app.fallback_service(ServeDir::new(dir).fallback(index));
    }
    // Game servers are reached cross-origin from the profile server's app
    // (bearer tokens, no cookies), and `EventSource` cannot set headers --
    // CORS is what makes both work. This layer must come after the `/data`
    // service and the SPA fallback: axum only wraps routes that already exist
    // when `layer` runs, and both are added above.
    app.layer(
        CorsLayer::new()
            .allow_origin(Any)
            .allow_methods(Any)
            .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
            // The record download names its file in this header; without
            // it a cross-origin client sees only the fallback name.
            .expose_headers([
                header::CONTENT_DISPOSITION,
                header::HeaderName::from_static("x-match-id"),
            ]),
    )
}

/// A build's rule module / index file (`/builds/{id}/rules/...`).
async fn build_rules(
    State(s): State<Arc<Server>>,
    Path((id, file)): Path<(String, String)>,
) -> Response {
    serve_build(&s, &id, &file, false).await
}

/// A build's game table (`/builds/{id}/data/...`).
async fn build_data(
    State(s): State<Arc<Server>>,
    Path((id, file)): Path<(String, String)>,
) -> Response {
    serve_build(&s, &id, &file, true).await
}

async fn serve_build(s: &Server, id: &str, file: &str, data: bool) -> Response {
    // `default` is an alias for the manifest's default build: a client that has
    // not picked a build yet asks for `default`, and a manifest may name its
    // default anything.
    // `default` is always an alias for the manifest's default build: a client
    // that has not picked a build yet asks for `default`, and a manifest may
    // name its default anything. (`Server::new` seeds a placeholder build named
    // `default`; production replaces the whole map, but the alias must not
    // depend on that.)
    let build = if id == "default" {
        s.build(&s.default_build)
    } else {
        s.builds.get(id).cloned()
    };
    let Some(build) = build else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let rel = file.trim_start_matches('/');
    // No traversal, no empty segments.
    if rel.is_empty()
        || rel
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..")
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let root = if data {
        &build.data_path
    } else {
        &build.rules_path
    };
    if root.as_os_str().is_empty() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let mime = if rel.ends_with(".json") {
        "application/json"
    } else if rel.ends_with(".wasm") {
        "application/wasm"
    } else {
        "application/octet-stream"
    };
    // Content-addressed modules may be immutable; `index.json` is rewritten on
    // every rebuild and names the hashes, so it must always be revalidated.
    let cache = if data || rel.ends_with(".json") {
        "no-cache"
    } else {
        "public, max-age=31536000, immutable"
    };
    let bytes = match tokio::fs::read(root.join(rel)).await {
        Ok(bytes) => Ok(bytes),
        Err(e) if !data && e.kind() == std::io::ErrorKind::NotFound => {
            // Archive is store/<bundle>/rules; shared modules are store/modules.
            tokio::fs::read(
                root.parent()
                    .and_then(|p| p.parent())
                    .unwrap_or(root)
                    .join("modules")
                    .join(rel),
            )
            .await
        }
        Err(e) => Err(e),
    };
    match bytes {
        Ok(bytes) => (
            [(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache)],
            bytes,
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `index.html` for client-side routes; a real 404 for missing files and API paths.
async fn spa_index(State(index): State<PathBuf>, uri: Uri) -> Response {
    let path = uri.path();
    let file_like = path
        .rsplit('/')
        .next()
        .is_some_and(|last| last.contains('.'));
    if file_like || path.starts_with("/api/") || path.starts_with("/data/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    match tokio::fs::read(&index).await {
        Ok(html) => (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            html,
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Advance the rooms this process holds the **tick lease** for.
///
/// The match clock is a worker round-trip, so each room is checked out of its
/// lock first and the round-trip runs with nothing held -- then the rooms are
/// fanned out over `spawn_blocking` and run in parallel. Presence reaping and
/// bot probes ride along, because they are the lease holder's job too.
///
/// Each entry is `(room, dt, k)`: `dt` is the game time this call advances and
/// `k` how many whole quanta of `header.step` that is (see [`spawn_ticker`]);
/// the record logs `k`, so a replay recomputes the identical f32.
pub async fn tick_all(server: &Arc<Server>, jobs_in: &[(String, f32, u8)]) {
    let timeout = server.presence_timeout;
    let mut cleared: Vec<String> = vec![];
    let mut dead = vec![];
    let mut jobs = Vec::with_capacity(jobs_in.len());
    for (id, dt, k) in jobs_in {
        let (id, dt, k) = (id.clone(), *dt, *k);
        let server = server.clone();
        jobs.push(tokio::task::spawn_blocking(move || {
            // 1. presence and check-out under the **room lock** (the tick
            // lease keeps two processes from both ticking; the room lock keeps
            // a player action from clobbering the roster write).
            let (m, playing, dropped, removed) = {
                let out = server.with_room(&id, |r| {
                    let m = r.match_handle();
                    let playing = r.info.playing;
                    let (dropped, removed) = r.tick_presence(timeout);
                    Ok((m, playing, dropped, removed))
                });
                match out {
                    Ok(v) => v,
                    Err(_) => return (id, vec![], false, vec![], None),
                }
            };
            // 2. the round-trips, with no room lock held.
            let mut changed = false;
            let mut ended = false;
            // Advanced seats the bot service should be asked about (claimed,
            // so the next tick does not double-schedule them).
            let mut drive: Vec<i32> = Vec::new();
            if let Some(m) = &m {
                for d in &dropped {
                    if let Err(e) = m.member_left(*d, true) {
                        eprintln!("room {id} member_left failed: {e}");
                    }
                    changed = true;
                }
                if playing {
                    let ticked = match m.tick(dt, k) {
                        Ok((c, d, over)) => {
                            changed |= c;
                            ended = over;
                            d
                        }
                        Err(e) => {
                            eprintln!("room {id} tick failed: {e}");
                            // A sealed match makes `tick` fail ("match already
                            // sealed") -- `finish`, an action, or another
                            // instance's tick got there first. Still read the
                            // state so the reset, fair-slot roll and rematch
                            // below run; skipping it would leave the room
                            // playing a dead match until the next tick fails
                            // the same way.
                            ended = m.ended().unwrap_or(false);
                            Vec::new()
                        }
                    };
                    drive = claim_drive(&server, &id, ticked);
                }
            }
            // 3. bookkeeping, again under the room lock.
            let mut gone = false;
            let _ = server.with_room(&id, |r| {
                if ended {
                    server.bot_drive.lock().unwrap().forget_room(&id);
                    // `ended` was read off a handle checked out before this
                    // lock: another instance's tick may already have reset the
                    // room and a rematch may have started. Re-check the
                    // current match (the handle is stateless over the store's
                    // blob) so the stale bit cannot stop a fresh match, and
                    // cannot roll the new match's fair slot away.
                    if r.match_handle()
                        .is_some_and(|cur| cur.ended().unwrap_or(false))
                    {
                        r.info.playing = false;
                        // Write the reset through now: every later `with_room`
                        // reloads the record, so an unsaved `playing = false`
                        // would be overwritten on the very next call and the
                        // room would stay "playing" forever (a sealed match,
                        // the results screen bouncing back into it, the record
                        // endpoint stuck on 409).
                        r.persist();
                        // Back in the lobby: shorten any leftover match-grace
                        // idle presence so a member who never returned is
                        // reaped by the next `tick_presence` instead of
                        // lingering for the full match timeout.
                        r.trim_lobby_presence();
                        changed = true;
                    }
                }
                // A finished match rolls the next commit-reveal slot right
                // here, in the same breath as `playing = false`
                // (`docs/FAIRNESS.md`): the new commitment is published before
                // anybody can post a nonce for it.
                if r.fair_needs_roll() {
                    if let Err(e) = r.roll_fair() {
                        eprintln!("room {id} fair slot roll failed: {e}");
                    }
                }
                if changed {
                    r.notify();
                }
                gone = r.dissolved.is_some();
                Ok(())
            });
            (id, removed, gone, drive, m)
        }));
    }
    for job in jobs {
        match job.await {
            Ok((id, removed, dissolved, drive, m)) => {
                cleared.extend(removed);
                if dissolved {
                    server.bot_drive.lock().unwrap().forget_room(&id);
                    dead.push(id.clone());
                }
                // 4. ask the bot service -- its own tasks, never the tick.
                if let Some(m) = m {
                    for member in drive {
                        spawn_probe(
                            server.clone(),
                            server.bots.clone(),
                            id.clone(),
                            member,
                            m.clone(),
                        );
                    }
                }
            }
            Err(e) => eprintln!("tick task failed: {e}"),
        }
    }
    for token in cleared {
        server.set_room(&token, None);
    }
    if !dead.is_empty() {
        for id in dead {
            server.forget_room(&id);
        }
    }
}

/// One tick quantum of **wall** time, the unit the accumulator counts in. At
/// `TICK_HZ` that is one interval, so `k` is 1 unless the loop stalled.
pub const TICK_QUANTUM: f32 = 0.05;

/// How long a room's tick lease lives without a renewal. The loop renews every
/// `1/TICK_HZ`, so this is many missed beats -- but short enough that a dead
/// process's rooms start ticking elsewhere within a few seconds.
pub const TICK_LEASE_TTL_MS: u64 = 3_000;

/// Per-room clock bookkeeping of **this** process while it holds the lease.
/// Not game state: a new holder starts at `last = now, acc = 0` so a lease
/// handover never bursts the engine with catch-up ticks.
struct RoomTick {
    last: Instant,
    acc: f32,
    leased: bool,
}

/// Drive every room's match on a fixed-step accumulator (`docs/REPLAY.md` §1).
///
/// Each instance runs this loop, but only ticks the rooms whose **tick lease**
/// (`tick:{room}`, renewed every beat) it holds -- so two servers sharing one
/// store advance each match exactly once per quantum, and a third can take
/// over the moment a holder dies (the lease is a TTL key).
///
/// `k = floor(acc / TICK_QUANTUM).min(10)` whole quanta are owed to the engine;
/// `k == 0` skips the round-trip entirely. Each quantum is
/// `TICK_QUANTUM * time_scale` of game time, so the record's `step` is that
/// same number and a replay feeds the engine the identical `tick(dt)` f32s.
/// The `min(10)` bound is what keeps one long stall from making a single
/// enormous step. The accumulator is **per room**, reset when the lease is
/// newly acquired.
pub fn spawn_ticker(server: Arc<Server>) -> tokio::task::JoinHandle<()> {
    spawn_noticer(server.clone());
    tokio::spawn(async move {
        let mut iv = tokio::time::interval(Duration::from_millis(1000 / TICK_HZ));
        iv.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut ticks: std::collections::HashMap<String, RoomTick> =
            std::collections::HashMap::new();
        loop {
            iv.tick().await;
            // The lobby list is the store's, not this process's cache.
            let room_ids: Vec<String> = match server.store.room_all() {
                Ok(recs) => recs.into_iter().map(|r| r.info.id).collect(),
                Err(e) => {
                    eprintln!("ticker: room list failed: {e}");
                    continue;
                }
            };
            ticks.retain(|id, _| room_ids.contains(id));
            let mut due: Vec<(String, f32, u8)> = Vec::new();
            for id in &room_ids {
                let st = ticks.entry(id.clone()).or_insert_with(|| RoomTick {
                    last: Instant::now(),
                    acc: 0.0,
                    leased: false,
                });
                let key = format!("tick:{id}");
                if st.leased {
                    if !server
                        .store
                        .lock_renew(&key, &server.instance, TICK_LEASE_TTL_MS)
                        .unwrap_or(false)
                    {
                        // Lost it (or it expired under us): stand down and
                        // start clean if we get it back.
                        *st = RoomTick {
                            last: Instant::now(),
                            acc: 0.0,
                            leased: false,
                        };
                    }
                } else if server
                    .store
                    .lock_acquire(&key, &server.instance, TICK_LEASE_TTL_MS)
                    .unwrap_or(false)
                {
                    // Fresh lease: no catch-up burst.
                    *st = RoomTick {
                        last: Instant::now(),
                        acc: 0.0,
                        leased: true,
                    };
                }
                if !st.leased {
                    continue;
                }
                let now = Instant::now();
                let dt = (now - st.last).as_secs_f32().min(0.5);
                st.last = now;
                st.acc += dt;
                let k = (st.acc / TICK_QUANTUM).floor().clamp(0.0, 10.0) as u8;
                if k == 0 {
                    continue;
                }
                st.acc -= k as f32 * TICK_QUANTUM;
                let step = TICK_QUANTUM * server.time_scale;
                due.push((id.clone(), k as f32 * step, k));
            }
            if !due.is_empty() {
                tick_all(&server, &due).await;
            }
        }
    })
}

// ------------------------------------------------------- advanced bots (B5)

/// Members of `room` that a driver must move, from the match's own
/// [`game_core::state::MatchState::drive`] list (`docs/BOT-DRIVE.md`: **every**
/// bot seat, every machine-held human and a seat whose clock just ran out --
/// the engine decides for nobody). Claims each one whose probe time is due via
/// the store, so a seat is only ever asked about once even across processes
/// (`docs/BOT.md` B5).
///
/// The list is seat-independent, so it needs no per-viewer frame: the worker
/// answers `op: "drive"` straight off the match. This runs once per tick of
/// every playing room, next to the tick itself.
fn claim_drive(server: &Arc<Server>, room_id: &str, drive: Vec<i32>) -> Vec<i32> {
    drive
        .into_iter()
        .filter(|&m| botsvc::claim_seat(server.store.as_ref(), &server.instance, room_id, m))
        .collect()
}

/// One decision probe: look at the seat's view, and if it must act, ask the
/// bot service and apply the answer (or the policy fallback on failure). Runs
/// as its own task -- the tick loop is already on to the next room. This is
/// the only thing that moves a bot seat, and it also covers a human whose
/// clock ran out (`docs/BOT-DRIVE.md` §1).
fn spawn_probe(
    server: Arc<Server>,
    bots: Option<Arc<botsvc::BotService>>,
    room_id: String,
    member: i32,
    m: Arc<room::MatchHandle>,
) {
    tokio::spawn(async move {
        let acted = probe_one(&server, bots.as_ref(), &room_id, member, &m).await;
        botsvc::release_seat(
            server.store.as_ref(),
            &server.instance,
            &room_id,
            member,
            acted,
        );
    });
}

/// The policy's own answer, without a service or any search -- the last
/// resort that keeps a match moving when nothing else can answer
/// (`docs/BOT-DRIVE.md` §1). Same seedless determinization the seat's client
/// would get.
pub fn local_policy(
    data: &Arc<game_core::data::GameData>,
    rules: &Arc<dyn game_core::engine::CardRules>,
    seat: &bot_service::BotSeatView,
) -> game_core::net::NetMessage {
    let mut rng = bot_service::determinize::DeterminizerRng::new(0);
    bot_service::policy::act_for_view(data, rules, seat, &mut rng)
        .unwrap_or_else(|| bot_service::heuristic_message_view(data, seat))
}

async fn probe_one(
    server: &Arc<Server>,
    bots: Option<&Arc<botsvc::BotService>>,
    room_id: &str,
    member: i32,
    m: &Arc<room::MatchHandle>,
) -> bool {
    // The view is the exact frame the client gets (`MatchHandle::view`) minus
    // the board quotes (the service never reads them), so the service never
    // sees anything a player would not (§1). `need_extras`: the bot service
    // reads `playable` / `estCost` / `aiAnswer` off the frame (a human client
    // computes those itself -- the seat-view engine).
    let view = {
        let m = m.clone();
        match tokio::task::spawn_blocking(move || m.view(member, true, false)).await {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => {
                eprintln!("room {room_id} bot view failed: {e}");
                return false;
            }
            Err(e) => {
                eprintln!("room {room_id} bot view task: {e}");
                return false;
            }
        }
    };
    let Ok(seat) = serde_json::from_value::<bot_service::BotSeatView>(view.clone()) else {
        return false;
    };
    let state = &seat.state;
    // Only a bot seat searches: a machine-held human gets the policy alone
    // (its own mentality still applies -- 托管's 混沌 tags the seat `chaos`).
    let advanced = state
        .players
        .get(seat.player_id.max(0) as usize)
        .is_some_and(|p| p.bot && p.mentality == game_core::state::BotMentality::Advanced);
    let Some(prompt_id) = botsvc::decision_at(state, seat.player_id) else {
        // Nothing this seat must answer right now. Speculate on its **next
        // own decision** instead of the dead idle view (BOT-RESEARCH #5,
        // `docs/BOT.md` §3.5): only when that decision is near (the seat is
        // next seat in turn order / the current turn is ending / it is already our
        // turn mid-routine) is a `ponder` sent -- and the service predicts
        // the turn-start 运营 surface from it. An idle view has no searchable
        // surface; the pre-C1 polls searched 0 of ~14 k ponders
        // (`target/scratch/profile/REPORT.md` §6), so the rest of the idle
        // probes are now free. Non-blocking and rate-limited by the idle
        // probe cadence, one in flight per seat, cancelled when this seat's
        // own decision arrives.
        // Only a searching seat speculates; the policy alone has no tree.
        if advanced {
            if let Some(bots) = bots {
                if state.phase == "play" && bot_service::next_turn_near(state, seat.player_id) {
                    spawn_ponder(server, bots, room_id, member, view, state.seq);
                }
            }
        }
        return false;
    };
    // The seat's own decision supersedes any speculative search in flight.
    server
        .bot_drive
        .lock()
        .unwrap()
        .cancel_ponder(room_id, member);
    let budget = server
        .bot_budget_ms
        .unwrap_or_else(|| botsvc::budget_ms(state, seat.player_id, prompt_id));
    // Search-side seed: derived from the public decision identity, never the
    // match RNG (§1).
    let seed = decision_seed(room_id, member, state.seq, prompt_id);
    // Both the search and the outer wait consume the same clock allowance:
    // free time first, then only this decision's share of recovery time.
    let timeout = botsvc::decision_timeout(
        state,
        seat.player_id,
        prompt_id,
        server
            .bot_ask_timeout
            .unwrap_or_else(|| botsvc::ask_timeout(budget)),
    );
    // 进阶 searches; every other mentality answers with the policy alone
    // (`docs/BOT-DRIVE.md`). No service at all: the local policy answers.
    let answer = match bots {
        Some(bots) if advanced => {
            match bots
                .decide(room_id, member, &view, prompt_id, budget, seed, timeout)
                .await
            {
                Ok(a) => {
                    eprintln!(
                        "room {room_id} bot {member}: {} iters {} ms (budget {budget}, reused {})",
                        a.iterations, a.elapsed_ms, a.reused
                    );
                    a.answer
                }
                Err(e) => {
                    // Timeout / crash / bad reply: the local policy answers
                    // this decision and the match keeps moving (§1).
                    eprintln!("room {room_id} bot {member}: {e} -- falling back to the policy");
                    local_policy(&server.data, &server.rules, &seat)
                }
            }
        }
        Some(bots) => match bots.act(room_id, member, &view, seed, ACT_TIMEOUT).await {
            Ok(a) => a.answer,
            Err(e) => {
                eprintln!("room {room_id} bot {member}: {e} -- falling back to the policy");
                bot_service::heuristic_message_view(&server.data, &seat)
            }
        },
        None => local_policy(&server.data, &server.rules, &seat),
    };
    let m = m.clone();
    apply_bot_answer(
        bots.map(|b| b.as_ref()),
        &server.data,
        &server.rules,
        &seat,
        member,
        answer,
        move |cmd| {
            let m = m.clone();
            async move {
                match tokio::task::spawn_blocking(move || m.act(member, &cmd)).await {
                    Ok(r) => r,
                    Err(e) => Err(format!("act task: {e}")),
                }
            }
        },
    )
    .await
}

/// Apply the service's answer to one seat. On an engine refusal, drop the
/// cached answer for this decision and apply the heuristic instead -- the
/// drive must never re-ask after a refusal (`docs/BOT.md` §5 B6). Without the
/// fallback the next probe re-sent the same cached refusal every 200 ms until
/// the turn bank expired (bot_cpu §6, 45–54% stall). Returns whether the seat
/// ended up acting.
///
/// `act` applies one command and returns the engine's refusal (`Ok(Some)`),
/// success (`Ok(None)`) or a failure. It runs at most twice: the service's
/// answer, then -- only on a refusal -- the heuristic.
pub async fn apply_bot_answer<F, Fut>(
    bots: Option<&botsvc::BotService>,
    data: &Arc<game_core::data::GameData>,
    rules: &Arc<dyn game_core::engine::CardRules>,
    seat: &bot_service::BotSeatView,
    member: i32,
    answer: game_core::net::NetMessage,
    mut act: F,
) -> bool
where
    F: FnMut(game_core::net::NetMessage) -> Fut,
    Fut: std::future::Future<Output = Result<Option<game_core::msg::Msg>, String>>,
{
    match act(answer).await {
        Ok(None) => true,
        Ok(Some(msg)) => {
            eprintln!("bot {member}: act refused: {msg:?}");
            if let Some(bots) = bots {
                bots.invalidate(seat.decision_key()).await;
            }
            let fallback = local_policy(data, rules, seat);
            match act(fallback).await {
                Ok(None) => true,
                Ok(Some(msg2)) => {
                    eprintln!("bot {member}: heuristic refused too: {msg2:?}");
                    false
                }
                Err(e) => {
                    eprintln!("bot {member}: fallback act failed: {e}");
                    false
                }
            }
        }
        Err(e) => {
            eprintln!("bot {member}: act failed: {e}");
            false
        }
    }
}

/// Non-blocking `op: "ponder"` for an idle advanced seat (BOT-RESEARCH #5).
/// The tick / probe returns immediately -- the search runs on its own task and
/// only lands in the service's cache. One in flight per seat; when the seat's
/// own decision arrives the slot is cancelled / ignored and the real `decide`
/// is what counts (it then hits the service's cache when the decision key
/// matches).
fn spawn_ponder(
    server: &Arc<Server>,
    bots: &Arc<botsvc::BotService>,
    room_id: &str,
    member: i32,
    view: serde_json::Value,
    seq: i32,
) {
    let token = {
        let mut drive = server.bot_drive.lock().unwrap();
        match drive.claim_ponder(room_id, member) {
            Some(t) => t,
            None => return, // one in flight per seat
        }
    };
    let server = server.clone();
    let bots = bots.clone();
    let room_id = room_id.to_string();
    tokio::spawn(async move {
        let budget = server
            .bot_ponder_budget_ms
            .unwrap_or(botsvc::PONDER_BUDGET_MS);
        let seed = decision_seed(&room_id, member, seq, -1);
        // Nobody waits on this; the timeout only bounds the task's lifetime.
        let timeout = botsvc::ask_timeout(budget);
        match bots
            .ponder(&room_id, member, &view, budget, seed, timeout)
            .await
        {
            Ok(reused) => {
                if reused {
                    eprintln!("room {room_id} bot {member}: ponder hit the cache");
                }
            }
            // A ponder is speculative: a slow / missing reply is never a
            // match failure, so it is not logged as one.
            Err(_) => {}
        }
        server
            .bot_drive
            .lock()
            .unwrap()
            .release_ponder(&room_id, member, token);
    });
}

/// Outer deadline for a policy-only answer (`op: "act"`): a determinize plus a
/// few loops, well inside one turn. A search budget would be meaningless here.
const ACT_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(1_500);

/// A stable search-side seed. Mixes the public decision identity with a
/// counter so two identical decisions in one match still get different
/// samples; never derived from the match's RNG. The counter is process-local
/// (two servers may hand out the same seed for the same decision) -- that is
/// fine: it only biases bot search samples, never game state.
fn decision_seed(room: &str, member: i32, seq: i32, prompt_id: i32) -> u64 {
    use std::hash::{Hash, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(1);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    room.hash(&mut h);
    member.hash(&mut h);
    seq.hash(&mut h);
    prompt_id.hash(&mut h);
    N.fetch_add(1, Ordering::Relaxed).hash(&mut h);
    h.finish()
}
