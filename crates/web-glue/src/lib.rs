//! Browser bridge over `game-core` + `player-meta`.
//!
//! Everything crosses the boundary as JSON strings in the same shapes the server
//! uses, so the web client has one set of types for online and solo play.
//!
//! * `load_data` -- the contents of `/data/*` (`BOOT_FILES`, no roster)
//! * `roster_json` -- cards / personas / groups / events from the built ruleset
//! * deck rules and saved deck slots (`deck_*`)
//! * profile and progression (`profile_*`), persisted by the client
//! * [`SoloMatch`] -- the full match engine running locally

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use game_core::data::{CardData, EventData, GameData, GroupData, PersonaData, Roster};
use game_core::deck;
use game_core::engine::{CardRules, Match, StubRules, SAVE_VERSION};
use game_core::msg::Msg;
use game_core::net::{NetMessage, RoomMember};
use game_core::record::{
    decode_record, encode_record_zst, parse_header, parse_header_bytes, parse_record, EngineStamp,
    MatchSetup, RecordedMatch, Replayer, RECORD_VERSION,
};
use game_core::rng::Seed256;
use game_core::scoring::ScoreWeights;
use game_core::MatchMode;
use game_rules::WasmRules;
use player_meta::decks as saved_decks;
use player_meta::profile::{PlayerProfile, Seen};
use player_meta::progression;
use serde::Serialize;
use wasm_bindgen::prelude::*;

/// The browser engine is long-lived and allocates on every tick, so the
/// allocator is a real cost. wasm32 defaults to dlmalloc; talc's dynamic wasm
/// heap is smaller and faster for this shape of load. (talc 5.x named the old
/// `TalckWasm::new_global` API away -- `new_wasm_dynamic_allocator` is its
/// replacement, and the crate is pinned in Cargo.toml.)
#[cfg(target_arch = "wasm32")]
#[global_allocator]
static ALLOC: talc::wasm::WasmDynamicTalc = talc::wasm::new_wasm_dynamic_allocator();

thread_local! {
    static DATA: RefCell<Option<Arc<GameData>>> = const { RefCell::new(None) };
    /// The raw [`load_data`] payload, kept so [`ruleset_build`] can rebuild
    /// `GameData` with the ruleset roster when the tables landed first.
    static FILES: RefCell<Option<HashMap<String, String>>> = const { RefCell::new(None) };
    /// `EngineStamp::data_sha256`. Always empty on this build: the tables a
    /// replay depends on ride in `MatchSetup`, not in a host-side hash.
    static DATA_SHA: RefCell<String> = const { RefCell::new(String::new()) };
    /// The built ruleset, bound or not: the roster source for [`load_data`] /
    /// [`roster_json`], and the set [`load_data`] binds against.
    static SET: RefCell<Option<game_rules::Ruleset>> = const { RefCell::new(None) };
    /// `Ruleset::sha256()` of the last *bound* [`ruleset_build`] / [`load_data`];
    /// `"stub"` when the page runs without card modules **or** the set has not
    /// been bound to a `GameData` yet. Never write it before a bind: the stamp
    /// must not claim a ruleset the engine is not actually running (`docs/REPLAY.md`).
    static RULESET_SHA: RefCell<String> = const { RefCell::new(String::new()) };
    /// sha256 of this build's `glue.js` + `glue_bg.wasm` (hex), pushed by
    /// [`set_glue_sha`] from `webui/src/wasm/engine_id.json`. The last input
    /// of the engine-bundle id (`game_core::record::bundle_id`); empty means
    /// "no bundle identity" and the stamp's `bundle` remains empty.
    static GLUE_SHA: RefCell<String> = const { RefCell::new(String::new()) };
}

/// The stable replay interface every archived engine bundle exposes
/// (`docs/REPLAY.md` §9). Bump only when the frozen surface below changes in
/// a way an older driver would notice; additive methods do not bump it.
pub const REPLAY_API_VERSION: u32 = 1;

/// The frozen replay surface (v1): `ReplayMatch::{from_record,
/// from_record_bytes, header, compat, step, next_input, index, seek, turns,
/// total_ticks, view, events_since, take_changed, ended, status}` plus
/// `record_header` / `record_header_bytes`. The current UI drives any
/// archived bundle through exactly this set.
#[wasm_bindgen]
pub fn replay_api_version() -> u32 {
    REPLAY_API_VERSION
}

/// Whether this engine was built with `cfg(debug_assertions)` and therefore
/// carries the console cheats (`game-core`'s `engine/debug.rs`). The web
/// console hides its cheat commands when this is false (`docs/SERVER.md`);
/// `tools/build-glue.mjs` picks the cargo profile from `NODE_ENV`, so a
/// production build answers `false` and a dev build `true`.
#[wasm_bindgen]
pub fn cheats_enabled() -> bool {
    cfg!(debug_assertions)
}

/// Record the glue identity for [`engine_stamp`] / record export: the hex
/// sha256 of this build's `glue.js` bytes followed by its `glue_bg.wasm`
/// bytes. The webui reads it from `webui/src/wasm/engine_id.json` (written by
/// `tools/build-glue.mjs`) once, before any match is recorded.
#[wasm_bindgen]
pub fn set_glue_sha(sha: &str) {
    GLUE_SHA.with(|s| *s.borrow_mut() = sha.to_string());
}

fn glue_sha() -> String {
    GLUE_SHA.with(|s| s.borrow().clone())
}

fn data() -> Result<Arc<GameData>, JsError> {
    DATA.with(|d| d.borrow().clone())
        .ok_or_else(|| JsError::new("game data not loaded (call load_data first)"))
}

fn json<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
}

fn parse<T: serde::de::DeserializeOwned>(what: &str, s: &str) -> Result<T, JsError> {
    serde_json::from_str(s).map_err(|e| JsError::new(&format!("{what}: {e}")))
}

fn persona<'a>(d: &'a GameData, name: &str) -> Result<&'a PersonaData, JsError> {
    d.persona(name)
        .ok_or_else(|| JsError::new(&format!("unknown persona {name}")))
}

/// Build `GameData` from a [`load_data`] payload plus a roster, and install it.
fn build_data(files: &HashMap<String, String>, roster: Roster) -> Result<Arc<GameData>, JsError> {
    let d = GameData::load(
        |f| files.get(f).cloned().ok_or_else(|| "missing".to_string()),
        roster,
    )
    .map_err(|e| JsError::new(&e))?;
    Ok(Arc::new(d))
}

/// Bind `set` to `data` as the live [`WasmRules`] and record its hash. The
/// stamp's `ruleset_sha256` is written **here** and only here: it must never
/// claim a set the engine is not actually running (`docs/REPLAY.md`).
fn bind_rules(set: game_rules::Ruleset, data: Arc<GameData>) {
    let sha = set.sha256().to_string();
    let rules = WasmRules::new(set, data);
    RULESET_SHA.with(|s| *s.borrow_mut() = sha);
    RULES.with(|r| *r.borrow_mut() = Some(Arc::new(rules)));
}

/// Roster of the built ruleset, or empty when none is built yet.
fn roster() -> Roster {
    SET.with(|s| {
        s.borrow()
            .as_ref()
            .map(|set| set.roster())
            .unwrap_or_default()
    })
}

/// `files_json`: `{"board.json": "<contents>", ...}` for every file in
/// [`BOOT_FILES`] (the host tables -- the roster is **not** in here; it comes
/// from the ruleset via [`roster_json`]), plus the optional `deck_book.json`
/// (bot deck book, `docs/BOT.md` §3.7) when the client has one.
///
/// Either call order works with [`ruleset_build`]:
/// * ruleset first: this builds `GameData` with that set's roster and binds;
/// * data first: this builds with an empty roster and keeps `files`, and the
///   later [`ruleset_build`] **rebuilds** `GameData` from the kept payload plus
///   the set's roster (so tools that load data-then-ruleset still get cards).
///
/// A second `load_data` replaces the tables and rebinds to the new data.
#[wasm_bindgen]
pub fn load_data(files_json: &str) -> Result<(), JsError> {
    let files: HashMap<String, String> = parse("files", files_json)?;
    // `data_sha256` is empty on every record this build writes: the board and
    // rule parameters ride in `MatchSetup`, so host tables no longer fork a
    // replay (`docs/REPLAY.md` §9 / §10). The hash recipe is a no-op.
    let d = build_data(&files, roster())?;
    DATA_SHA.with(|s| *s.borrow_mut() = String::new());
    FILES.with(|f| *f.borrow_mut() = Some(files));
    DATA.with(|slot| *slot.borrow_mut() = Some(d.clone()));
    if let Some(set) = SET.with(|s| s.borrow().clone()) {
        bind_rules(set, d);
    }
    Ok(())
}

/// The ruleset roster in the three legacy data-file shapes plus events, one
/// object: `{"cards":[...],"personas":[...],"groups":[...],"events":[...]}`
/// with camelCase rows (the old `cards.json` / `personas.json` / `groups.json`
/// / `events.json` shapes minus the display-only overlay fields, which live in
/// `display.json`).
///
/// Empty arrays when no ruleset is built -- does not throw. Call
/// [`ruleset_build`] first for a real roster; hosts that only need the tables
/// (`load_data` without card modules) get empty arrays and run on `StubRules`.
#[wasm_bindgen]
pub fn roster_json() -> String {
    #[derive(Serialize)]
    struct RosterJson {
        cards: Vec<CardData>,
        personas: Vec<PersonaData>,
        groups: Vec<GroupData>,
        events: Vec<EventData>,
    }
    let r = roster();
    json(&RosterJson {
        cards: r.cards,
        personas: r.personas,
        groups: r.groups,
        events: r.events,
    })
}

fn data_sha() -> String {
    DATA_SHA.with(|s| s.borrow().clone())
}

fn ruleset_sha() -> String {
    RULESET_SHA.with(|s| {
        let s = s.borrow().clone();
        if s.is_empty() {
            "stub".to_string()
        } else {
            s
        }
    })
}

/// The [`EngineStamp`] of the engine that is running right now: format
/// versions from game-core, the ABI from `card-sdk` via game-rules, and the
/// data / ruleset hashes captured by [`load_data`] and [`ruleset_build`].
/// `bundle` is the engine-bundle id (`game_core::record::bundle_id`) once
/// [`set_glue_sha`] has run -- what a record needs in order to name the
/// archived bundle that can replay it (`docs/REPLAY.md` §9).
#[wasm_bindgen]
pub fn engine_stamp() -> String {
    let stamp = EngineStamp {
        format: RECORD_VERSION,
        save_version: SAVE_VERSION,
        abi: game_rules::ABI_VERSION as u32,
        ruleset_sha256: ruleset_sha(),
        data_sha256: data_sha(),
        engine: "game-core".into(),
        build: env!("CARGO_PKG_VERSION").into(),
        bundle: String::new(),
    };
    let bundle = game_core::record::bundle_id(&glue_sha(), &stamp);
    json(&EngineStamp { bundle, ..stamp })
}

fn stamp() -> EngineStamp {
    parse::<EngineStamp>("stamp", &engine_stamp()).unwrap_or_default()
}

/// The file names `load_data` needs (the host boot tables).
#[wasm_bindgen]
pub fn data_files() -> String {
    json(&game_core::data::BOOT_FILES)
}

// ------------------------------------------------------------------ decks

/// Card ids `persona` may put in a deck, in display order.
#[wasm_bindgen]
pub fn deck_pool(persona_name: &str) -> Result<String, JsError> {
    let d = data()?;
    let c = persona(&d, persona_name)?;
    Ok(json(
        &deck::pool(&d, c).iter().map(|k| &k.id).collect::<Vec<_>>(),
    ))
}

#[wasm_bindgen]
pub fn deck_preset(persona_name: &str) -> Result<String, JsError> {
    let d = data()?;
    Ok(json(&deck::preset(&d, persona(&d, persona_name)?)))
}

/// The deck 托管 / a standard bot should submit at this table: the deck book's
/// entry for the public key when it has one, else the persona's preset
/// (`docs/BOT.md` §3.7). Pure -- no RNG.
///
/// * `seat` -- own seat (turn order index).
/// * `opponents_json` -- the other seats' personas in seat order
///   (`["...", ...]`). Never an opponent's deck.
///
/// The book must match the running ruleset's hash (the one `ruleset_build`
/// produced, `"stub"` without card modules) and the `standard` policy;
/// otherwise the whole book is ignored and this is just [`deck_preset`].
#[wasm_bindgen]
pub fn deck_suggest(
    persona_name: &str,
    seat: i32,
    opponents_json: &str,
) -> Result<String, JsError> {
    let d = data()?;
    let c = persona(&d, persona_name)?;
    let opponents: Vec<String> = parse("opponents", opponents_json)?;
    Ok(json(&game_core::deck_book::suggest(
        &d,
        c,
        seat.max(0) as usize,
        &opponents,
        &ruleset_sha(),
    )))
}

/// Usable ids from `ids_json`, at most 10, in pool order.
#[wasm_bindgen]
pub fn deck_clean(persona_name: &str, ids_json: &str) -> Result<String, JsError> {
    let d = data()?;
    let ids: Vec<String> = parse("ids", ids_json)?;
    Ok(json(&deck::clean(&d, persona(&d, persona_name)?, &ids)))
}

/// The standard seat's resolved **strategy parameters** for this public table
/// (`docs/BOT.md` §3.8): the strategy book's entry when it has one, else
/// [`game_core::strategy::StrategyParams::default`] (today's constants). One
/// source of truth for the browser 托管 (`autopilot.ts`), exactly like
/// [`deck_suggest`]. Pure -- no RNG.
///
/// * `seat` -- own seat (turn order index). The strategy key is public and
///   seat-less (`(persona, opponents' groups)` → `(persona)` → `(group)`);
///   the argument mirrors [`deck_suggest`]'s shape.
/// * `opponents_json` -- the other seats' personas in seat order. Only
///   their groups enter the key.
///
/// The book must match the running ruleset's hash, the `standard` policy and
/// this build's `params_version`; otherwise the whole book is ignored and
/// this is just the defaults.
#[wasm_bindgen]
pub fn strategy_for(
    persona_name: &str,
    seat: i32,
    opponents_json: &str,
) -> Result<String, JsError> {
    let d = data()?;
    let c = persona(&d, persona_name)?;
    let opponents: Vec<String> = parse("opponents", opponents_json)?;
    let _ = seat;
    Ok(json(&d.strategy_book.resolve(
        &d,
        c,
        &opponents,
        None,
        Some(&ruleset_sha()),
    )))
}

/// Why `persona` may not use `card` (a `Msg` as JSON), or `undefined`.
#[wasm_bindgen]
pub fn deck_blocked(persona_name: &str, card: &str) -> Result<Option<String>, JsError> {
    let d = data()?;
    let c = persona(&d, persona_name)?;
    let k = d.card(card).ok_or_else(|| JsError::new("unknown card"))?;
    Ok(deck::cant_play(&d, c, k).map(|m| json(&m)))
}

#[wasm_bindgen]
pub fn deck_slot_cards(
    profile_json: &str,
    persona_name: &str,
    slot: i32,
) -> Result<String, JsError> {
    let d = data()?;
    let p: PlayerProfile = parse("profile", profile_json)?;
    Ok(json(&saved_decks::cards(
        &d,
        &p,
        persona(&d, persona_name)?,
        slot,
    )))
}

/// Save cards into an existing deck (an empty list clears it; `deck_delete`
/// removes it). Returns the updated profile.
#[wasm_bindgen]
pub fn deck_save(
    profile_json: &str,
    persona_name: &str,
    slot: i32,
    ids_json: &str,
) -> Result<String, JsError> {
    let d = data()?;
    let mut p: PlayerProfile = parse("profile", profile_json)?;
    let ids: Vec<String> = parse("ids", ids_json)?;
    saved_decks::save(&d, &mut p, persona(&d, persona_name)?, slot, &ids);
    Ok(json(&p))
}

/// Saved custom decks of `persona`, in display order:
/// `[{"id": <int>, "name": <str>, "cards": [id, ...]}, ...]`. `name` is the
/// user-editable label ("" = auto, shown as 「卡组 n」/"Deck n"); `cards` are
/// cleaned to what is usable today. Id 0 (the preset) is not included.
#[wasm_bindgen]
pub fn deck_list(profile_json: &str, persona_name: &str) -> Result<String, JsError> {
    let d = data()?;
    let p: PlayerProfile = parse("profile", profile_json)?;
    let c = persona(&d, persona_name)?;

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Entry {
        id: i32,
        name: String,
        cards: Vec<String>,
    }
    let list: Vec<Entry> = saved_decks::list(&p, c)
        .into_iter()
        .map(|sd| Entry {
            id: sd.slot,
            name: sd.name.clone(),
            cards: saved_decks::cards(&d, &p, c, sd.slot),
        })
        .collect();
    Ok(json(&list))
}

/// Create a deck from `ids_json` (may be empty) named `name` ("" = auto).
/// Returns the updated profile (no-op past `saved_decks::DECKS_MAX`).
#[wasm_bindgen]
pub fn deck_create(
    profile_json: &str,
    persona_name: &str,
    name: &str,
    ids_json: &str,
) -> Result<String, JsError> {
    let d = data()?;
    let mut p: PlayerProfile = parse("profile", profile_json)?;
    let ids: Vec<String> = parse("ids", ids_json)?;
    saved_decks::create(&d, &mut p, persona(&d, persona_name)?, name, &ids);
    Ok(json(&p))
}

/// Copy deck `slot` to a new deck right after it (auto-named). Returns the
/// updated profile.
#[wasm_bindgen]
pub fn deck_duplicate(
    profile_json: &str,
    persona_name: &str,
    slot: i32,
) -> Result<String, JsError> {
    let d = data()?;
    let mut p: PlayerProfile = parse("profile", profile_json)?;
    saved_decks::duplicate(&d, &mut p, persona(&d, persona_name)?, slot);
    Ok(json(&p))
}

/// Rename deck `slot` ("" restores the auto name; duplicates allowed).
/// Returns the updated profile.
#[wasm_bindgen]
pub fn deck_rename(
    profile_json: &str,
    persona_name: &str,
    slot: i32,
    name: &str,
) -> Result<String, JsError> {
    let d = data()?;
    let mut p: PlayerProfile = parse("profile", profile_json)?;
    saved_decks::rename(&mut p, persona(&d, persona_name)?, slot, name);
    Ok(json(&p))
}

/// Delete deck `slot` (a chosen default pointing at it falls back to the
/// preset). Returns the updated profile.
#[wasm_bindgen]
pub fn deck_delete(profile_json: &str, persona_name: &str, slot: i32) -> Result<String, JsError> {
    let d = data()?;
    let mut p: PlayerProfile = parse("profile", profile_json)?;
    saved_decks::delete(&mut p, persona(&d, persona_name)?, slot);
    Ok(json(&p))
}

/// Move deck `slot` by `delta` places in display order (-1 up, +1 down).
/// Returns the updated profile.
#[wasm_bindgen]
pub fn deck_move(
    profile_json: &str,
    persona_name: &str,
    slot: i32,
    delta: i32,
) -> Result<String, JsError> {
    let d = data()?;
    let mut p: PlayerProfile = parse("profile", profile_json)?;
    saved_decks::move_by(&mut p, persona(&d, persona_name)?, slot, delta);
    Ok(json(&p))
}

#[wasm_bindgen]
pub fn deck_choose(profile_json: &str, persona_name: &str, slot: i32) -> Result<String, JsError> {
    let d = data()?;
    let mut p: PlayerProfile = parse("profile", profile_json)?;
    saved_decks::choose(&mut p, persona(&d, persona_name)?, slot);
    Ok(json(&p))
}

/// Last chosen deck id if it still holds a complete deck, else 0 (preset).
#[wasm_bindgen]
pub fn deck_chosen_slot(profile_json: &str, persona_name: &str) -> Result<i32, JsError> {
    let d = data()?;
    let p: PlayerProfile = parse("profile", profile_json)?;
    Ok(saved_decks::chosen_slot(&d, &p, persona(&d, persona_name)?))
}

// ------------------------------------------------------------------ profile

/// `player_id`: random 9-digit string; `now`: `yyyy-MM-dd HH:mm`; `today`: `yyyy-MM-dd`.
/// The home persona starts empty; the client sets it (it owns the display
/// roster and the default character).
#[wasm_bindgen]
pub fn profile_create(
    name: &str,
    player_id: &str,
    now: &str,
    today: &str,
) -> Result<String, JsError> {
    let d = data()?;
    Ok(json(&PlayerProfile::create(
        &d, name, player_id, now, today,
    )))
}

/// Parse and repair/migrate a saved profile. An unknown home persona falls
/// back to empty -- the client substitutes its own default.
#[wasm_bindgen]
pub fn profile_load(profile_json: &str) -> Result<String, JsError> {
    let d = data()?;
    let p = PlayerProfile::from_json(&d, profile_json).map_err(|e| JsError::new(&e.to_string()))?;
    Ok(json(&p))
}

#[wasm_bindgen]
pub fn profile_refresh_daily(profile_json: &str, today: &str) -> Result<String, JsError> {
    let mut p: PlayerProfile = parse("profile", profile_json)?;
    p.refresh_daily(today);
    Ok(json(&p))
}

#[wasm_bindgen]
pub fn profile_set_charge_per_game(profile_json: &str, count: i32) -> Result<String, JsError> {
    let mut p: PlayerProfile = parse("profile", profile_json)?;
    p.set_charge_per_game(count);
    Ok(json(&p))
}

#[derive(Serialize)]
struct Applied {
    profile: PlayerProfile,
    reward: progression::MatchReward,
}

/// Record a finished match: `{profile, reward}`. `replay_id` is the local
/// replay-store id of the match's `.bdrec`, if the client kept one.
#[wasm_bindgen]
pub fn profile_apply_match(
    profile_json: &str,
    mode: i32,
    rank: i32,
    players: i32,
    persona_name: &str,
    now: &str,
    replay_id: &str,
) -> Result<String, JsError> {
    let mut p: PlayerProfile = parse("profile", profile_json)?;
    let mode = MatchMode::from_i32(mode).unwrap_or_default();
    let reward = p.apply_match(mode, rank, players, persona_name, now, replay_id);
    Ok(json(&Applied { profile: p, reward }))
}

fn seen(what: &str) -> Result<Seen, JsError> {
    Ok(match what {
        "gallery" => Seen::Gallery,
        "deck" => Seen::Deck,
        "rules" => Seen::Rules,
        "history" => Seen::History,
        _ => return Err(JsError::new("what: gallery | deck | rules | history")),
    })
}

#[wasm_bindgen]
pub fn profile_has_new(profile_json: &str, what: &str) -> Result<bool, JsError> {
    let p: PlayerProfile = parse("profile", profile_json)?;
    let d = data()?;
    if what == "any" {
        return Ok(p.has_any_new(&d));
    }
    Ok(p.has_new(&d, seen(what)?))
}

#[wasm_bindgen]
pub fn profile_mark_seen(profile_json: &str, what: &str) -> Result<String, JsError> {
    let mut p: PlayerProfile = parse("profile", profile_json)?;
    let d = data()?;
    p.mark_seen(&d, seen(what)?);
    Ok(json(&p))
}

#[wasm_bindgen]
pub fn profile_level_progress(profile_json: &str) -> Result<f32, JsError> {
    let p: PlayerProfile = parse("profile", profile_json)?;
    Ok(p.level_progress())
}

#[wasm_bindgen]
pub fn exp_to_next(level: i32) -> i32 {
    progression::exp_to_next(level)
}

/// The next free bot name (from `match_rules.json`) given the names in `taken_json`.
#[wasm_bindgen]
pub fn bot_name(taken_json: &str) -> Result<String, JsError> {
    let taken: Vec<String> = parse("names", taken_json)?;
    Ok(game_core::net::bot_name(
        &data()?.match_rules.bot_names,
        taken.iter().map(String::as_str),
    ))
}

// ------------------------------------------------------------------ card modules

thread_local! {
    /// Modules the page fetched (`/assets/rules/*.wasm`), then built once.
    static RULES: std::cell::RefCell<Option<Arc<game_rules::WasmRules>>> = const { std::cell::RefCell::new(None) };
    static PENDING: std::cell::RefCell<Option<game_rules::RulesetBuilder>> = const { std::cell::RefCell::new(None) };
}

/// Drop modules staged by [`ruleset_add`] without building (a failed or
/// superseded load). The built set and its tables stay in place until the
/// next [`ruleset_build`] / [`load_data`].
#[wasm_bindgen]
pub fn ruleset_reset() {
    PENDING.with(|p| *p.borrow_mut() = None);
}

/// Feed one card module (the bytes of `<sha>.wasm`); call `ruleset_build` after.
#[wasm_bindgen]
pub fn ruleset_add(bytes: &[u8]) -> Result<(), JsError> {
    PENDING.with(|p| {
        let mut p = p.borrow_mut();
        let b = p.get_or_insert_with(game_rules::Ruleset::builder);
        b.add(bytes).map_err(|e| JsError::new(&format!("{e:?}")))?;
        Ok(())
    })
}

/// [`ruleset_add`] with the module's SHA-256 (lowercase hex) computed by the
/// caller over the same bytes (`crypto.subtle.digest` -- native, off the wasm
/// interpreter). Same result as `ruleset_add`, ~30 ms less main-thread time.
#[wasm_bindgen]
pub fn ruleset_add_hashed(bytes: &[u8], sha256: &str) -> Result<(), JsError> {
    PENDING.with(|p| {
        let mut p = p.borrow_mut();
        let b = p.get_or_insert_with(game_rules::Ruleset::builder);
        b.add_hashed(bytes, sha256.to_string())
            .map_err(|e| JsError::new(&format!("{e:?}")))?;
        Ok(())
    })
}

/// Feed the precompiled-condition blob (`conds-<sha>.bin`, postcard) that
/// `tools/build-ruleset.mjs` ships beside `index.json` (`docs/GUARDS.md` §8.2).
/// Required whenever any loaded card declares a `condition`: this build links
/// `rules-cond` with `runtime-only` (no CEL parser, §8.3), so a source-only
/// condition is a loud `ruleset_build` error and never "treat as true".
/// Call after `ruleset_add`, before `ruleset_build`.
#[wasm_bindgen]
pub fn ruleset_precompiled(bytes: &[u8]) -> Result<(), JsError> {
    let conds = game_rules::PrecompiledConds::from_bytes(bytes)
        .map_err(|e| JsError::new(&e.to_string()))?;
    PENDING.with(|p| {
        let mut p = p.borrow_mut();
        let b = p.get_or_insert_with(game_rules::Ruleset::builder);
        for e in conds.entries {
            b.precompiled(&e.card, e.entry, e.blob);
        }
        Ok(())
    })
}

/// Build the ruleset from the modules added so far, and make it the roster
/// source ([`roster_json`] answers immediately, even before [`load_data`]).
/// With no module staged (an empty `index.json`, or just after
/// [`ruleset_reset`]) it builds the empty set -- the engine's `StubRules` with
/// an empty roster -- instead of failing.
///
/// Either call order works with [`load_data`]:
/// * data already loaded: **rebuild** `GameData` from the kept payload plus
///   this set's roster (replacing any empty-roster stand-in) and bind
///   [`WasmRules`] to it;
/// * data not loaded yet: keep the set unbound (`RULES` remains empty /
///   `StubRules`, stamp remains `"stub"` until a later [`load_data`] binds).
#[wasm_bindgen]
pub fn ruleset_build() -> Result<usize, JsError> {
    let built = PENDING
        .with(|p| p.borrow_mut().take())
        .unwrap_or_else(game_rules::Ruleset::builder);
    let set = built.build().map_err(|e| JsError::new(&format!("{e:?}")))?;
    let n = set.module_count();
    SET.with(|s| *s.borrow_mut() = Some(set.clone()));
    // Tables already in? Rebuild them with this roster -- a prior `load_data`
    // ran against no set (or an older one) and its `GameData` must not stick.
    if let Some(files) = FILES.with(|f| f.borrow().clone()) {
        let d = build_data(&files, set.roster())?;
        DATA.with(|slot| *slot.borrow_mut() = Some(d.clone()));
        bind_rules(set, d);
    }
    Ok(n)
}

/// Evaluate the compiled guard condition of `card`'s guarded `entry` against
/// JSON `WindowCtx` / `CandidateCtx` snapshots (missing fields default).
///
/// A test seam for `webui/src/game/ruleset.test.ts`: it proves the shipped
/// precompiled blob does not merely *load* in this runtime-only build but
/// actually evaluates -- the thing that broke when cards first gained `condition`s
/// and nothing shipped the compiled form. Throws when the entry declares no
/// condition, so a card with a `condition` can be asserted to be present and live.
#[wasm_bindgen]
pub fn ruleset_pre_eval(
    card: &str,
    entry: i32,
    window_json: &str,
    candidate_json: &str,
) -> Result<bool, JsError> {
    use game_rules::condition::{CandidateCtx, WindowCtx};
    let win: WindowCtx =
        serde_json::from_str(window_json).map_err(|e| JsError::new(&format!("window: {e}")))?;
    let cand: CandidateCtx = serde_json::from_str(candidate_json)
        .map_err(|e| JsError::new(&format!("candidate: {e}")))?;
    let set = RULES
        .with(|r| r.borrow().clone())
        .ok_or_else(|| JsError::new("ruleset_build was never called"))?;
    let handle = set
        .ruleset()
        .card(card)
        .ok_or_else(|| JsError::new(&format!("no card {card:?}")))?;
    let condition = set.ruleset().pre_at(handle, entry).ok_or_else(|| {
        JsError::new(&format!(
            "card {card:?} entry {entry} declares no condition"
        ))
    })?;
    Ok(condition.eval(&win, &cand))
}

fn rules() -> Result<Arc<dyn CardRules>, JsError> {
    Ok(match RULES.with(|r| r.borrow().clone()) {
        Some(w) => w as Arc<dyn CardRules>,
        None => Arc::new(StubRules) as Arc<dyn CardRules>,
    })
}

// ------------------------------------------------------------------ frame

/// What a batch of frames shares: one view context (one world clone for the
/// whole call instead of one per seat), the turn's play history, and -- only
/// when some seat asked for captions -- the seat-independent quote table, served
/// through the match's version-keyed cache when there is one.
struct FrameShared<'a> {
    cx: game_core::engine::PlayCtx<'a>,
    played: &'a [String],
    cards_played: usize,
    quotes: Option<QuoteSource<'a>>,
}

struct QuoteSource<'a> {
    base: Vec<Option<game_core::state::TileQuote>>,
    cache: Option<&'a RefCell<QuoteCache>>,
}

impl QuoteSource<'_> {
    fn of(
        &self,
        m: &game_core::engine::Match,
        member: i32,
    ) -> Vec<Option<game_core::state::TileQuote>> {
        let Some(cache) = self.cache else {
            return m.tile_quotes_from(&self.base, member);
        };
        let seq = m.seq();
        let mut c = cache.borrow_mut();
        // Same version: always the exact table. A moved state re-serves the
        // last table while the staleness budget lasts; only then a rebuild.
        if c.seq == seq {
            if let Some(hit) = c.by_member.get(&member) {
                return hit.clone();
            }
        } else if c.stale_left > 0 {
            if let Some(hit) = c.by_member.get(&member) {
                let out = hit.clone();
                c.stale_left -= 1;
                return out;
            }
        }
        let out = m.tile_quotes_from(&self.base, member);
        c.seq = seq;
        c.stale_left = QUOTE_STALE_FRAMES;
        c.by_member.insert(member, out.clone());
        out
    }
}

impl<'a> FrameShared<'a> {
    fn new(
        m: &'a game_core::engine::Match,
        quotes: bool,
        cache: Option<&'a RefCell<QuoteCache>>,
    ) -> Self {
        let (played, cards_played) = m.played_context();
        Self {
            cx: m.view_cx(),
            played,
            cards_played,
            quotes: quotes.then(|| QuoteSource {
                base: m.tile_quotes_base(),
                cache,
            }),
        }
    }
}

/// One seat's frame: the same shape the server's `match` frame uses.
/// `state` and the shared context are passed in because neither is
/// member-dependent -- a batch of frames (`views`) pays for them once.
/// `with_quotes` fills `tileQuotes`; a bot seat does not draw captions.
fn frame(
    m: &game_core::engine::Match,
    member: i32,
    state: &game_core::state::MatchState,
    sh: &FrameShared<'_>,
    with_quotes: bool,
) -> serde_json::Value {
    let player_id = state.player_of(member);
    // Typed twin of `view_extras`: same fields, without building an
    // intermediate `serde_json::Value` and cloning its members back out
    // just to re-embed them here. `view()` / `views()` are the per-dirty-tick
    // hot path (one call per human seat plus one per advanced bot).
    let extra = m.view_extras_typed_with(&sh.cx, member);
    let quotes = match (&sh.quotes, with_quotes) {
        (Some(q), true) => Some(q.of(m, member)),
        _ => None,
    };
    serde_json::json!({
        "state": state,
        "hand": m.hand_of(member),
        "handNotes": m.hand_notes_with(&sh.cx, member),
        "draw": m.draw_of(member),
        "you": member,
        "playerId": player_id,
        "played": sh.played,
        "cardsPlayed": sh.cards_played,
        "aiAnswer": extra.ai_answer,
        "playable": extra.playable,
        "aiPlayable": extra.ai_playable,
        "estCost": extra.estimated_cost,
        "tileQuotes": quotes,
        "inspection": m.inspection_of(member),
        "skills": extra.skills,
    })
}

// ------------------------------------------------------------------ solo match

/// Per-seat quote tables for one state version. A pump re-sends frames for
/// the same `seq` (a missing seat, a save-point probe, a re-broadcast), and
/// `seq` moves exactly when anything a quote reads can change -- so a repeat
/// pump pays nothing, and every entry expires with the version it was built
/// for.
#[derive(Default)]
struct QuoteCache {
    seq: i32,
    /// Mismatched-state requests still allowed to re-serve the last table. A
    /// quote build runs every buy hook on the board (~0.5 s with ten seats
    /// holding a buy skill), while the captions move only on a deed / money /
    /// turn change -- so a burst of events re-serves the table a couple of
    /// times instead of stalling the pump on each one.
    ///
    /// Counted in requests, not milliseconds: `wasm32-unknown-unknown` has no
    /// clock (`Instant::now` traps), and on the 50 ms pump a request is a frame.
    stale_left: u8,
    by_member: HashMap<i32, Vec<Option<game_core::state::TileQuote>>>,
}

/// How many mismatched frames may reuse the last quote table before a rebuild.
/// Two frames ≈ 100 ms of pump at rest, and the captions are informational.
const QUOTE_STALE_FRAMES: u8 = 2;

/// A match running entirely in the browser (solo mode vs bots). Wraps a
/// [`RecordedMatch`], so the whole game can be exported as a `.bdrec`.
#[wasm_bindgen]
pub struct SoloMatch {
    m: RecordedMatch,
    quotes: RefCell<QuoteCache>,
}

#[wasm_bindgen]
impl SoloMatch {
    /// `members_json`: `RoomMember[]` (each carries its `mentality`);
    /// `seed_hex`: the derived 256-bit match seed (`docs/FAIRNESS.md` -- the
    /// solo driver runs the commit-reveal recipe locally and passes what
    /// `fair_derive_seed` returns); `mode`: 0 solo, 1 casual, 2 ranked;
    /// `weights_json`: `ScoreWeights` (empty = default);
    /// `clock_json`: optional `ClockSettings` (absent/empty = default).
    #[wasm_bindgen(constructor)]
    pub fn new(
        members_json: &str,
        seed_hex: &str,
        mode: i32,
        weights_json: &str,
        clock_json: Option<String>,
    ) -> Result<SoloMatch, JsError> {
        let members: Vec<RoomMember> = parse("members", members_json)?;
        let weights: ScoreWeights = if weights_json.is_empty() {
            ScoreWeights::default()
        } else {
            parse("weights", weights_json)?
        };
        let clock: game_core::clock::ClockSettings = match clock_json.as_deref() {
            None | Some("") => Default::default(),
            Some(s) => parse("clock", s)?,
        };
        let mode = MatchMode::from_i32(mode).unwrap_or_default();
        // G-FLOW-12 / G-FLOW-14: the lobby refuses a seat count the book
        // forbids (娱乐 3-10, 正规 5-6). Solo is unbounded.
        mode.check_seats(members.len())
            .map_err(|e| JsError::new(&e))?;
        let seed = Seed256::from_hex(seed_hex).map_err(|e| JsError::new(&e))?;
        let data = data()?;
        let setup = MatchSetup {
            members,
            seed: 0,
            seed256: Some(seed),
            weights,
            clock: Some(clock),
            // Fresh match: code-default rule params (empty map), and the host
            // board the boot loaded -- recorded so a replay is self-contained.
            rule_params: Default::default(),
            board: Some(data.tiles.clone()),
        };
        Ok(SoloMatch {
            m: RecordedMatch::new(data, rules()?, setup, mode),
            quotes: RefCell::default(),
        })
    }

    /// Attach the commit-reveal material (`docs/FAIRNESS.md`) so the exported
    /// record reveals it: `fair_json` is a `game_core::fair::Fairness`
    /// (`{v, commit, seed, salt, nonces, settings}`). Solo keeps the scheme
    /// for uniformity; the UI does not display the commitment (a local
    /// commitment proves nothing -- `docs/FAIRNESS.md` "solo").
    pub fn set_fair(&mut self, fair_json: &str) -> Result<(), JsError> {
        let fair: game_core::fair::Fairness = parse("fair", fair_json)?;
        self.m.set_fair(fair);
        Ok(())
    }

    /// Rebuild a match from [`SoloMatch::save`] (page refresh). The record
    /// restarts at the snapshot and is marked `partial`; use
    /// [`SoloMatch::restore_with_record`] to keep the log.
    pub fn restore(json: &str) -> Result<SoloMatch, JsError> {
        let m =
            Match::restore(data()?, rules()?, json).map_err(|e| JsError::new(&e.to_string()))?;
        Ok(SoloMatch {
            m: RecordedMatch::from_snapshot(m),
            quotes: RefCell::default(),
        })
    }

    /// [`SoloMatch::restore`], but with the recorder JSON from
    /// [`SoloMatch::record_state`] beside it: the log continues where it left
    /// off, so the exported record covers the whole match.
    pub fn restore_with_record(&self, save: &str, rec: &str) -> Result<SoloMatch, JsError> {
        let m = RecordedMatch::restore(data()?, rules()?, save, rec)
            .map_err(|e| JsError::new(&e.to_string()))?;
        Ok(SoloMatch {
            m,
            quotes: RefCell::default(),
        })
    }

    /// The whole match as JSON, for `restore`.
    pub fn save(&self) -> String {
        self.m.inner().save()
    }

    /// The recorder beside [`SoloMatch::save`] (persist the two together).
    pub fn record_state(&self) -> String {
        self.m.recorder_json()
    }

    /// One recorded tick quantum: `dt = k * 0.05`, k in 1..=10. This is what
    /// the solo driver should call; [`SoloMatch::tick`] is kept for the
    /// unrecorded path and writes nothing to the log.
    pub fn tick_steps(&mut self, k: u8) {
        self.m.tick_steps(k);
    }

    /// Unrecorded tick. Prefer [`SoloMatch::tick_steps`].
    pub fn tick(&mut self, dt: f32) {
        self.m.inner_mut().tick(dt);
    }

    /// Skip ban/pick/deck with random personas and preset decks.
    pub fn quick_start(&mut self) {
        self.m.quick_start();
    }

    /// A command (`NetMessage` JSON). Returns "" on success, else the error as
    /// `Msg` JSON (the client renders it).
    pub fn act(&mut self, member: i32, msg_json: &str) -> String {
        match serde_json::from_str::<NetMessage>(msg_json) {
            Ok(msg) => self
                .m
                .act(member, &msg)
                .err()
                .map(|e| json(&e))
                .unwrap_or_default(),
            Err(e) => json(&Msg::new("err.bad_command").text("detail", e.to_string())),
        }
    }

    /// `{state, hand, handNotes, draw, you, playerId, aiAnswer, playable,
    /// tileQuotes, inspection}` -- the same shape as the server's `match` frame.
    /// `aiAnswer` / `playable` are the per-viewer extras from
    /// [`Match::view_extras`] (the 托管 autopilot's inputs); `tileQuotes` is
    /// the per-viewer board caption data ([`Match::tile_quotes`]).
    pub fn view(&self, member: i32) -> String {
        let m = self.m.inner();
        let state = m.state();
        let sh = FrameShared::new(m, true, None);
        json(&frame(m, member, &state, &sh, true))
    }

    /// Frames for several seats in one call. `state`, the view context and the
    /// seat-independent quote table are computed once and shared by every frame
    /// -- `public_state()` is not member-dependent, so a dirty pump that wants
    /// the human seat plus N advanced bots pays for them once instead of N+1
    /// times.
    ///
    /// `members_json` is a JSON array of member indices (`[1, 2, 3]`).
    /// `quote_members_json` names the members whose frames need `tileQuotes`
    /// (deed captions are a human UI surface; a bot seat answers from the
    /// extras). Returns a JSON array of `MatchView` objects in the same order,
    /// each with its own `you` / hand / extras fields and the shared `state`;
    /// seats outside `quote_members` carry `"tileQuotes": null`.
    pub fn views(&self, members_json: &str, quote_members_json: &str) -> Result<String, JsError> {
        let members: Vec<i32> = parse("members", members_json)?;
        let quote_members: Vec<i32> = parse("quoteMembers", quote_members_json)?;
        let m = self.m.inner();
        let state = m.state();
        let sh = FrameShared::new(m, !quote_members.is_empty(), Some(&self.quotes));
        let frames: Vec<serde_json::Value> = members
            .iter()
            .map(|&member| frame(m, member, &state, &sh, quote_members.contains(&member)))
            .collect();
        // One `json()` over the whole array: a single `serde_json::to_string`,
        // not per-frame strings concatenated (the shared `state` would then be
        // paid for once per frame again, in the writer).
        Ok(json(&frames))
    }

    pub fn events_since(&self, last_id: i32) -> String {
        json(&self.m.inner().events_since(last_id))
    }

    pub fn take_changed(&mut self) -> bool {
        self.m.inner_mut().take_changed()
    }

    pub fn ended(&self) -> bool {
        self.m.inner().ended()
    }

    pub fn finish(&mut self) {
        self.m.finish();
    }

    /// Seal the record as a `.bdrec` JSON string (`created` is a display
    /// timestamp, `yyyy-MM-dd HH:mm`).
    pub fn record(&self, created: &str) -> Result<String, JsError> {
        Ok(json(&self.m.export(stamp(), created)))
    }

    /// [`SoloMatch::record`], with the public event log bundled into the body
    /// (re-simulated at export). Bigger, but the log-only view works even if
    /// the engine's rules drift later.
    pub fn record_with_events(&self, created: &str) -> Result<String, JsError> {
        let file = self
            .m
            .export_with_events(data()?, rules()?, stamp(), created)
            .map_err(|e| JsError::new(&e.to_string()))?;
        Ok(json(&file))
    }

    /// [`SoloMatch::record`], zstd-framed: what goes to IndexedDB and what a
    /// download writes. The compression runs here (the browser has no reliable
    /// zstd), so the bytes are a standard zstd frame of the record JSON.
    pub fn record_zst(&self, created: &str) -> Result<Vec<u8>, JsError> {
        Ok(encode_record_zst(&self.m.export(stamp(), created)))
    }

    /// [`SoloMatch::record_zst`], with the public event log bundled.
    pub fn record_with_events_zst(&self, created: &str) -> Result<Vec<u8>, JsError> {
        let file = self
            .m
            .export_with_events(data()?, rules()?, stamp(), created)
            .map_err(|e| JsError::new(&e.to_string()))?;
        Ok(encode_record_zst(&file))
    }
}

// ------------------------------------------------------------------ replay

/// Plays a `.bdrec` back through the same engine the solo match runs.
#[wasm_bindgen]
pub struct ReplayMatch {
    rp: Replayer,
}

#[wasm_bindgen]
impl ReplayMatch {
    /// `json` is a `.bdrec` (or its plain-JSON form). `force` plays through a
    /// stamp mismatch; without it any difference refuses the replay and the
    /// error carries the [`game_core::record::Mismatch`] list.
    #[wasm_bindgen(constructor)]
    pub fn from_record(json: &str, force: bool) -> Result<ReplayMatch, JsError> {
        let rec = parse_record(json).map_err(|e| JsError::new(&e.to_string()))?;
        let rp = Replayer::new_with_stamp(data()?, rules()?, &rec, &stamp(), force)
            .map_err(|e| JsError::new(&e.to_string()))?;
        Ok(ReplayMatch { rp })
    }

    /// [`ReplayMatch::from_record`] over raw `.bdrec` bytes: zstd (the current
    /// form), gzip (older downloads and IndexedDB rows) or plain JSON. The
    /// sniffing and decompression happen in `game_core::record::decode_record`,
    /// so every framing plays in the browser.
    pub fn from_record_bytes(bytes: &[u8], force: bool) -> Result<ReplayMatch, JsError> {
        let rec = decode_record(bytes).map_err(|e| JsError::new(&e.to_string()))?;
        // A format < 4 record carries no bot commands; the replayer pumps the
        // seats it re-armed with this (`game_core::record::set_machine_pump`).
        game_core::record::set_machine_pump(bot_core::sim::pump_bots);
        let rp = Replayer::new_with_stamp(data()?, rules()?, &rec, &stamp(), force)
            .map_err(|e| JsError::new(&e.to_string()))?;
        Ok(ReplayMatch { rp })
    }

    /// The `RecordHeader` JSON (seats, stamp, ticks, ...).
    pub fn header(&self) -> String {
        json(self.rp.header())
    }

    /// What would block this replay right now: the [`Mismatch`] list as JSON
    /// (empty array = play). `want` is the record's stamp, `got` is this
    /// engine's.
    pub fn compat(&self) -> String {
        json(&game_core::record::compat(
            &self.rp.header().engine,
            &stamp(),
        ))
    }

    /// Advance at most `n` tick quanta. Returns the `Status` JSON
    /// (`{tick, ended, diverged}`).
    pub fn step(&mut self, n: u32) -> String {
        json(&self.rp.step_ticks(n))
    }

    /// Apply exactly one log entry (a whole tick run, or one call).
    pub fn next_input(&mut self) -> String {
        json(&self.rp.next_input())
    }

    /// Advance the background keyframe pass by at most `budget` inputs.
    /// Returns the `IndexStatus` JSON.
    pub fn index(&mut self, budget: u32) -> String {
        json(&self.rp.index(budget as usize))
    }

    /// Jump to `tick` (clamped to [`ReplayMatch::total_ticks`]).
    pub fn seek(&mut self, tick: u32) -> Result<String, JsError> {
        let st = self
            .rp
            .seek(tick as u64)
            .map_err(|e| JsError::new(&e.to_string()))?;
        Ok(json(&st))
    }

    /// Turn marks for the scrub bar: `[{round, turn, tick}, ...]`.
    pub fn turns(&self) -> String {
        json(&self.rp.turns())
    }

    /// Ticks in the whole record (the scrub bar's right edge).
    pub fn total_ticks(&self) -> u32 {
        self.rp.total_ticks().min(u32::MAX as u64) as u32
    }

    /// The same frame shape as [`SoloMatch::view`]. `member` 0 is the
    /// spectator: no hand, no draw, no per-viewer extras. `tileQuotes` is
    /// still filled -- the seat-independent reading.
    ///
    /// The spectator branch is an explicit special case and must not go
    /// through [`frame`]: `view_extras_typed` on an unknown member returns
    /// `ViewExtra::default()`, whose vectors serialise to `[]`, not the
    /// `null`s this frozen replay shape (`docs/REPLAY.md` §9.3) carries for
    /// `playable` / `estCost` / `skills`.
    pub fn view(&self, member: i32) -> String {
        let m = self.rp.match_ref();
        let state = m.state();
        if member == 0 {
            return json(&serde_json::json!({
                "state": state,
                "hand": [],
                "handNotes": [],
                "draw": [],
                "you": 0,
                "playerId": -1,
                "aiAnswer": serde_json::Value::Null,
                "playable": serde_json::Value::Null,
                "aiPlayable": serde_json::Value::Null,
                "estCost": serde_json::Value::Null,
                "tileQuotes": m.tile_quotes(-1),
                "inspection": m.inspection_of(-1),
                "skills": serde_json::Value::Null,
            }));
        }
        let sh = FrameShared::new(m, true, None);
        json(&frame(m, member, &state, &sh, true))
    }

    /// Events the replayer has produced so far (the full stream, not the
    /// engine's 400-tail).
    pub fn events_since(&self, last_id: i32) -> String {
        json(&self.rp.events_since(last_id))
    }

    pub fn take_changed(&mut self) -> bool {
        self.rp.match_mut().take_changed()
    }

    /// Nothing left to play (log exhausted, or the match ended early).
    pub fn ended(&self) -> bool {
        self.rp.ended()
    }

    /// The `Status` JSON without advancing.
    pub fn status(&self) -> String {
        json(&self.rp.status())
    }
}

/// Cheap header-only parse of a `.bdrec` for the replay list (no body check).
#[wasm_bindgen]
pub fn record_header(json_str: &str) -> Result<String, JsError> {
    let h = parse_header(json_str).map_err(|e| JsError::new(&e.to_string()))?;
    Ok(json(&h))
}

/// [`record_header`] over raw `.bdrec` bytes -- zstd, gzip or plain JSON.
///
/// Portable files (`docs/REPLAY.md` §10) work unchanged: the codec stops at
/// the end of the record frame and ignores the appended engine section, so a
/// portable file lists exactly like the plain record it wraps.
#[wasm_bindgen]
pub fn record_header_bytes(bytes: &[u8]) -> Result<String, JsError> {
    let h = parse_header_bytes(bytes).map_err(|e| JsError::new(&e.to_string()))?;
    Ok(json(&h))
}

// ------------------------------------------------------- commit-reveal (fair)

/// The canonical room settings string a commitment hashes
/// (`game_core::fair::CanonSettings::canon`, `docs/FAIRNESS.md`).
/// `clock_json` is optional `ClockSettings` (absent/empty = default, which
/// keeps the pre-settings canon string byte-identical).
#[wasm_bindgen]
pub fn fair_canon_settings(
    mode: i32,
    step: f32,
    weights_json: &str,
    members_json: &str,
    clock_json: Option<String>,
) -> Result<String, JsError> {
    let members: Vec<RoomMember> = parse("members", members_json)?;
    let weights: ScoreWeights = if weights_json.is_empty() {
        ScoreWeights::default()
    } else {
        parse("weights", weights_json)?
    };
    let clock: game_core::clock::ClockSettings = match clock_json.as_deref() {
        None | Some("") => Default::default(),
        Some(s) => parse("clock", s)?,
    };
    let mode = MatchMode::from_i32(mode).ok_or_else(|| JsError::new("bad mode"))?;
    let mut canon = game_core::fair::CanonSettings::new(mode, step, &weights, &members);
    canon.clock = clock;
    Ok(canon.canon())
}

/// `commit = SHA-256(...)` (`docs/FAIRNESS.md` §1.1): the openings plus the
/// engine identity. Drawn before any nonce exists; the room settings and the
/// participant list are bound by the record header instead.
#[wasm_bindgen]
pub fn fair_commit(
    seed_hex: &str,
    salt_hex: &str,
    bundle: &str,
    ruleset_sha256: &str,
) -> Result<String, JsError> {
    let seed = game_core::fair::unhex32(seed_hex).map_err(|e| JsError::new(&e))?;
    let salt = game_core::fair::unhex32(salt_hex).map_err(|e| JsError::new(&e))?;
    Ok(game_core::fair::commit_hex(
        &seed,
        &salt,
        bundle,
        ruleset_sha256,
    ))
}

/// The derived match seed: `SHA-256(seed, sorted nonces)`
/// (`docs/FAIRNESS.md`). `nonces_json` is `[{"member": 1, "nonce": "<hex>"}]`.
#[wasm_bindgen]
pub fn fair_derive_seed(seed_hex: &str, nonces_json: &str) -> Result<String, JsError> {
    let seed = game_core::fair::unhex32(seed_hex).map_err(|e| JsError::new(&e))?;
    let entries: Vec<game_core::fair::NonceEntry> = parse("nonces", nonces_json)?;
    let mut nonces = Vec::with_capacity(entries.len());
    for e in entries {
        let n = game_core::fair::unhex32(&e.nonce).map_err(|x| JsError::new(&x))?;
        nonces.push((e.member, n));
    }
    Ok(game_core::fair::hex32(&game_core::fair::derive_match_seed(
        &seed, &nonces,
    )))
}

/// The browser "verify" action (`docs/FAIRNESS.md`): recompute the
/// commitment, check it matches the one the record carries, derive the match
/// seed, pin the match's initial RNG state to it and replay the whole log
/// through **this** engine (which, for a record that names another bundle, is
/// that archived bundle -- the loader routes first, `docs/REPLAY.md` §9).
///
/// Returns a `game_core::fair::VerifyReport` JSON: `{ok, present, steps:
/// [{step, ok, note}]}`. A record with no fairness material reports
/// `present: false` -- it predates the scheme and is not a failure of its
/// own.
#[wasm_bindgen]
pub fn verify_fair(bytes: &[u8]) -> Result<String, JsError> {
    let file = game_core::record::decode_record(bytes)
        .map_err(|e| JsError::new(&format!("record: {e}")))?;
    let rep = game_core::fair::verify_replay(&file, data()?, rules()?);
    Ok(json(&rep))
}

/// Hash-only half of [`verify_fair`] (no engine needed): commitment opening,
/// canonical settings and derived seed. The same verdict [`verify_fair`]
/// reports for those steps.
#[wasm_bindgen]
pub fn verify_fair_hash(bytes: &[u8]) -> Result<String, JsError> {
    let file = game_core::record::decode_record(bytes)
        .map_err(|e| JsError::new(&format!("record: {e}")))?;
    Ok(json(&game_core::fair::verify(&file)))
}

// ---------------------------------------------------------------- portable codec
//
// The portable record extension (`docs/REPLAY.md` §10) embeds an engine bundle
// in a zstd frame. Packing and unpacking happen on the page (and in
// `tools/bdrec-portable.mjs`), and both need the same codec the record framing
// uses -- the browser has no other zstd. These are **not** part of the frozen
// replay API v1: only the page's own engine is asked for them, never an
// archived bundle.

/// zstd-compress `bytes` into one standard frame (portable-record packing).
#[wasm_bindgen]
pub fn zst_compress(bytes: &[u8]) -> Vec<u8> {
    game_core::record::zst_encode(bytes)
}

/// zstd-decompress one standard frame, refusing to grow past `max_out` bytes
/// (portable-record unpacking; the cap is the decompression-bomb limit).
#[wasm_bindgen]
pub fn zst_decompress(bytes: &[u8], max_out: u32) -> Result<Vec<u8>, JsError> {
    game_core::record::zst_decode(bytes, max_out as usize).map_err(|e| JsError::new(&e.to_string()))
}
