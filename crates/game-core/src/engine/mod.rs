//! The match engine: the game shell that owns a live match.
//!
//! [`Match`] is the host. It owns the clocks, the live prompt (bot answers, time-outs,
//! auction bidding), the end-match vote, and at most one *pending routine*.
//!
//! Game flow runs as **routines** -- straight-line code over a [`PlayCtx`] (opening hands,
//! a turn start, a player command, a bot decision, leftover auctions). A routine
//! that needs a player decision halts; the host shows the prompt, collects the
//! answer, then re-runs the routine from the snapshot taken when it started, with the
//! answer appended to its log. Because the world (including the RNG and the event /
//! prompt counters) is re-derived deterministically, the re-run reproduces everything
//! up to the prompt -- same dice, same event ids -- and continues past it.
//!
//! Host-side changes made while a routine is pending (vote messages, disconnects,
//! leaving) are deferred until it commits, so they can never collide with replayed
//! event ids.

mod ai;
mod cx;
// Console cheats: debug builds only (`cfg(debug_assertions)`), so a release
// binary / wasm carries no cheat handling at all and a `debug` act is just an
// unknown command there (`docs/SERVER.md`).
#[cfg(debug_assertions)]
mod debug;
mod journal;
mod move_ctx;
mod ops;
mod play;
pub mod roll;
pub mod rules;
mod setup;
mod tile_text;
mod work;
mod world;
mod zone;

pub use tile_text::compose as compose_tile_texts;

pub use ai::{
    bot_wants_build, bot_wants_buy, bot_wants_force_buy, bot_wants_play_card, bot_wants_redeem,
    pass_reward_card_chance, wants_build, wants_buy, wants_redeem, BUILD_RESERVE, BUY_RESERVE,
    CHAOS_COUNTER_CHANCE, CHAOS_RESERVE, FORCE_BUY_RESERVE, MAX_PLAYS_PER_TURN,
    PASS_REWARD_CARD_MIN_MONEY, PASS_REWARD_CARD_MONEY, PLAY_CARD_CHANCE, REDEEM_RESERVE,
};
pub use cx::{
    AnswerProvider, Answered, Ask, Flow, Halt, HeuristicProvider, PlayCtx, Reply, SettleOutcome,
    AI_UNSET,
};
pub use cx::{FieldDelta, FieldWrite, GuestOverlay, HouseWrite, PassBase};
pub use journal::{
    DeferredEvent, GuestLog, HostJournalEntry, JournalRequest, JournalStart, PlayerSnapshot,
    WorldSnapshot,
};
pub use move_ctx::{MoveCtx, MoveKind, Roll};
pub use play::purchase;
pub use play::{Paid, Pay, PayEvent, PayFactorScope, PayKind, PayShape, SplitDecl};
pub use rules::{
    CardRules, Dest, Dir, Effect, ExclusiveAsk, Gate, Negation, Payee, RollSource, SettleFacts,
    StubRules, TileTextDecl, Trigger, TriggerBuy, TriggerMove, TriggerPay,
};
pub use work::{
    AfterDriveFateWork, ContinueSettleWork, ResumeFnWork, SettleFrame, SettleStage, SettleWork,
    WorkItem,
};
pub use world::{
    CounteractRecord, DeckPlacement, Extreme, FixedFace, Hidden, PlayRecord, Scheduled,
    SettleAnswer, SharedWorld, TurnCtx, TurnSnapshot, World, ZoneTransition,
};

/// Measurement counters for `docs/BOT.md` §5 (B0). Compiled out unless the
/// `bot-cost` feature is on; nothing behavioural either way.
#[cfg(feature = "bot-cost")]
pub mod bot_cost {
    use std::sync::atomic::AtomicU64;
    /// [`PlayCtx::world_copy`] calls -- the per-drive / per-probe `World` clones.
    /// Engine-side routine snapshots (`Match::execute` / `start`) clone the
    /// world too, 1-2 per routine (re)run; those are not counted here.
    pub static WORLD_CLONES: AtomicU64 = AtomicU64::new(0);
    /// Play-gate (`rules.cant_play`) evaluations that actually ran.
    pub static CANT_PLAY_CALLS: AtomicU64 = AtomicU64::new(0);
    /// Play-gate verdicts served from the per-world memo (fix A) instead of
    /// re-running the check.
    pub static CANT_PLAY_MEMO_HITS: AtomicU64 = AtomicU64::new(0);
    /// [`PlayCtx::share_world`] calls -- pure checks that shared the live world
    /// instead of cloning it (fix B).
    pub static WORLD_SHARES: AtomicU64 = AtomicU64::new(0);
}

/// Always-on wall-time buckets for the bot's rollout-cost breakdown
/// (`target/scratch/profile/REPORT-2.md`). Two cheap `AtomicU64` bumps per
/// timed site; nothing behavioural. `reset` / `snapshot` from the harness.
pub mod rtimer {
    use std::sync::atomic::{AtomicU64, Ordering};

    pub static STATE_NS: AtomicU64 = AtomicU64::new(0);
    pub static VIEW_EXTRA_NS: AtomicU64 = AtomicU64::new(0);
    pub static LOG_NS: AtomicU64 = AtomicU64::new(0);
    pub static WORLD_COPY_NS: AtomicU64 = AtomicU64::new(0);
    pub static TICK_NS: AtomicU64 = AtomicU64::new(0);
    pub static ACT_NS: AtomicU64 = AtomicU64::new(0);

    /// A start time. `wasm32-unknown-unknown` has no clock -- `Instant::now()`
    /// panics there -- so the browser engine times nothing.
    #[cfg(not(target_arch = "wasm32"))]
    pub type Stamp = std::time::Instant;
    #[cfg(target_arch = "wasm32")]
    pub type Stamp = ();

    #[cfg(not(target_arch = "wasm32"))]
    pub fn now() -> Stamp {
        std::time::Instant::now()
    }
    #[cfg(target_arch = "wasm32")]
    pub fn now() -> Stamp {}

    #[cfg(not(target_arch = "wasm32"))]
    pub fn add(stat: &AtomicU64, t0: Stamp) {
        stat.fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
    }
    #[cfg(target_arch = "wasm32")]
    pub fn add(_stat: &AtomicU64, _t0: Stamp) {}

    /// Drop-guard so early returns still record.
    pub struct Guard(pub &'static AtomicU64, pub Stamp);
    impl Drop for Guard {
        fn drop(&mut self) {
            add(self.0, self.1);
        }
    }
    pub fn guard(stat: &'static AtomicU64) -> Guard {
        Guard(stat, now())
    }

    pub fn reset() {
        for s in [
            &STATE_NS,
            &VIEW_EXTRA_NS,
            &LOG_NS,
            &WORLD_COPY_NS,
            &TICK_NS,
            &ACT_NS,
        ] {
            s.store(0, Ordering::Relaxed);
        }
    }

    pub fn snapshot() -> [(&'static str, u64); 6] {
        let g = |s: &AtomicU64| s.load(Ordering::Relaxed);
        [
            ("state()", g(&STATE_NS)),
            ("view_extras", g(&VIEW_EXTRA_NS)),
            ("log/event", g(&LOG_NS)),
            ("world_copy", g(&WORLD_COPY_NS)),
            ("tick", g(&TICK_NS)),
            ("act", g(&ACT_NS)),
        ]
    }
}

use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// The engine's own AI answer for one seat's live prompt -- the typed form of
/// `view_extras`'s `aiAnswer` (`Ask::ai` / `ai_picked` / `worth`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RawAiAnswer {
    pub answer: i32,
    pub picked: Vec<String>,
    pub worth: i32,
}

/// Typed twin of [`Match::view_extras`] (same fields, no JSON).
#[derive(Debug, Clone, Default)]
pub struct ViewExtra {
    pub ai_answer: Option<RawAiAnswer>,
    /// Would `cant_play` allow it (human legality / glow)?
    pub playable: Vec<bool>,
    /// Would a bot offer it: the bare static `ai_play` answer. Combine with
    /// `playable`; never legality. Static facts only, so the seat-view engine
    /// computes it exactly.
    pub ai_playable: Vec<bool>,
    pub estimated_cost: Vec<i32>,
    /// The viewer's pressable skills (`skill:*` field instances with an
    /// `On::Play` entry), each gated through [`cant_act`].
    pub skills: Vec<SkillAction>,
}

/// Cheap decision-surface probe: the fields the rollout loop needs, without
/// cloning [`MatchState`] or computing the buy/build previews.
#[derive(Debug, Clone, Copy, Default)]
pub struct SurfaceProbe {
    pub round: i32,
    pub turn: i32,
    pub step: i32,
    pub phase_is_play: bool,
    pub busy: bool,
    pub prompt_id: i32,
    /// `prompt.id > 0 && prompt.waiting(seat)`.
    pub prompt_waiting: bool,
    /// `step` is OPS/END and `turn == seat` (a turn surface).
    pub turn_surface: bool,
}

use crate::data::GameData;
use crate::msg::Msg;
use crate::net::{NetMessage, RoomMember};
use crate::rng::Rng;
use crate::scoring::ScoreWeights;
use crate::state::stage;
use crate::state::{MatchEvent, MatchPlayer, MatchState, MatchVote, SkillAction};
use crate::MatchMode;

use cx::HaltKind;
use world::Signal;

/// Longest pause the host keeps after a routine before the next automatic step.
const MAX_WAIT: f32 = 6.0;
/// Pause between pre-game choices (`StartChoice`).
const CHOICE_WAIT: f32 = 1.2;
/// Longest the order roll stays up (`_wait` in the constructor). The phase
/// normally ends much earlier: every seat's client acks once it has the roll
/// on screen ([`Match::order_ready`]). This is only the cap for a seat that
/// never acks -- a closed / hidden tab, a dropped connection.
const ORDER_WAIT: f32 = 4.0;
/// Beat between the last order ack and the next phase, so the settled faces
/// are readable instead of vanishing on the same frame as the ack.
const ORDER_SETTLE: f32 = 0.4;
/// Turn-clock defaults. `BASE_TIME` is gone as a reset-to value: the per-turn
/// base refill is [`crate::clock::ClockSettings::base_refill`] (the
/// `turnBaseTime` hook's default), and the bonus cap is
/// [`crate::clock::ClockSettings::bonus_max`]. [`BONUS_REFILL`] remains the
/// `turnBonusTime` hook default -- it is a hook seed, not a pool knob.
const BONUS_REFILL: f32 = 10.0;
/// Hard cap on how long the acting seat's clock may remain held waiting for
/// that seat's `anim_done` ack, in seconds. Fed by ticks (never wall time).
const ANIM_HOLD_CAP: f32 = 10.0;
/// End-match vote duration and cool-down after a failed vote.
const VOTE_SECONDS: f32 = 30.0;
const VOTE_COOLDOWN: f32 = 30.0;
/// Grace period for remote humans after a prompt times out (`TickAsk`).
const REMOTE_GRACE: f32 = 1.5;
const TURN_TIMEOUT_GRACE: f32 = 1.0;
/// Minimum seconds left on an auction after a bid (`PlaceBid`).
const AUCTION_EXTEND: f32 = 6.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
enum Routine {
    Opening,
    NextTurn,
    Act(usize, Box<NetMessage>),
    Leftovers(Vec<usize>),
    /// Resume a halted prompt from a restored fork (`bot-core`'s
    /// determinized view forks carry it in place of the true routine, which a
    /// view cannot see): re-ask `ask` so the answers the caller supplies come
    /// back through the answer list, then hand the turn back -- the engine
    /// decides nothing, so the fork's driver acts next.
    Ai(Box<Ask>),
}

/// **The one switch that stops the match clock.** `None` means the clock runs;
/// `Some` names the presentation the table is still waiting on.
///
/// It is closed by [`Match::arm_clock`] after a commit, held until every
/// human seat in play acks `anim_done` for `seq` (or [`ANIM_HOLD_CAP`] seconds
/// of ticks elapse), and opened again by the last ack / the cap. Every live
/// human seat presents each commit, whether or not it is the actor or a
/// prompted voter. Only human seats are ever named; bots and Solo never hold.
///
/// Every clock consumer goes through [`Match::clock_running`] /
/// [`Match::clock_running_for`] / [`Match::clock_paused_any`] -- no caller
/// tests the `Option` directly, so drain, deadline publication and the cap all
/// agree on one predicate. Recorded as [`crate::record::Input::AnimDone`] so
/// replays reproduce the same pauses.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ClockHold {
    /// Room member ids that must ack (the acting / prompted humans).
    members: Vec<i32>,
    /// State version the acks must name. A lower `seq` is stale and ignored.
    seq: i32,
    /// Seconds held so far (tick-fed; [`ANIM_HOLD_CAP`] releases).
    elapsed: f32,
}

impl ClockHold {
    /// One tick of hold budget. Returns `true` when the cap released it.
    fn advance(&mut self, dt: f32) -> bool {
        self.elapsed += dt;
        self.elapsed >= ANIM_HOLD_CAP
    }
}

/// The prompt players are currently answering.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Live {
    ask: Ask,
    answers: Vec<i32>,
    picked: Vec<String>,
    time_left: f32,
    bid: i32,
    bidder: i32,
    /// Whether this prompt draws on the answering seats' time pools (ordinary
    /// prompts) or runs on its own fixed window (bankruptcy leftover auction).
    /// Mirrors [`Ask::use_pool`]; the copy is what `tick_live` reads so a
    /// future `Ask` mutation cannot silently change an in-flight prompt.
    #[serde(default = "default_use_pool")]
    use_pool: bool,
}

fn default_use_pool() -> bool {
    true
}

impl Live {
    fn new(ask: Ask) -> Self {
        let n = ask.view.players.len();
        let use_pool = ask.use_pool;
        Self {
            answers: vec![-1; n],
            picked: vec![],
            time_left: ask.view.time_left,
            bid: 0,
            bidder: -1,
            ask,
            use_pool,
        }
    }

    fn kind(&self) -> &str {
        &self.ask.view.kind
    }

    fn place_bid(&mut self, player_id: usize, amount: i32) {
        self.bid = amount;
        self.bidder = player_id as i32;
        self.time_left = self.time_left.max(AUCTION_EXTEND);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pending {
    routine: Routine,
    snapshot: World,
    answers: Vec<Answered>,
    live: Live,
    /// The routine is the outermost one: its end clears the reveal overlay.
    /// Defaults to `true` on a save written before the field existed -- a
    /// resumed routine then clears rather than letting the overlay stick.
    #[serde(default = "outermost_by_default")]
    outermost: bool,
}

fn outermost_by_default() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
enum Deferred {
    Leave(usize),
    Left(usize, bool),
    Back(usize),
    Log(String, i32, Msg),
    Finish(String),
}

/// Everything in a [`Match`] except the shared data and card rules: what
/// [`Match::save`] writes and [`Match::restore`] reads back (refresh recovery).
#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    mode: MatchMode,
    world: World,
    pending: Option<Pending>,
    live_rng: Rng,
    wait: f32,
    bonus_time: Vec<f32>,
    base_time: Vec<f32>,
    /// Match clock / timer settings (see [`crate::clock`]). Constant for the
    /// life of the match; restored alongside the pools so a refresh keeps the
    /// same refill caps and setup windows.
    #[serde(default)]
    clock: crate::clock::ClockSettings,
    /// `true` when this match was built from a `MatchSetup` with `clock: None`
    /// (a pre-settings record). Legacy clock semantics: base-first drain,
    /// base reset-to-hook-value at turn start, prompts never touch a pool.
    /// New matches always write `false`.
    #[serde(default)]
    legacy_clock: bool,
    timed_out: bool,
    #[serde(default)]
    timeout_grace: f32,
    vote: MatchVote,
    vote_seq: i32,
    vote_cooldown: f32,
    deferred: Vec<Deferred>,
    /// Per-seat order-roll acks (the phase ends when every client has one).
    #[serde(default)]
    order_ready: Vec<bool>,
    seq: i32,
    /// Anim-ack clock hold. `None` when the clock is running.
    #[serde(default)]
    clock_hold: Option<ClockHold>,
    /// Members whose last SSE stream closed; excluded from later holds until
    /// they return. Member ids, not seat indexes.
    #[serde(default)]
    presentation_away: Vec<i32>,
}

/// Bumped whenever [`Saved`] changes shape (or needs a fold); anything older
/// than one version is rejected, and the one immediately preceding version
/// loads as a migration source.
/// v2: `FieldCard::hand_limit_delta` became the generic `FieldCard::props` map.
/// v5: `World::marker_owner` (marker ownership, user ruling 2026-10-07).
/// Public so a match record's [`crate::record::EngineStamp`] can name the save
/// format it was written against (see `docs/REPLAY.md`).
/// v6: every tile mark / player token carries its owning card instance
/// (`TileMark::instance` / `Counter::instance`), stamped **at creation time**.
/// `restore_saved` runs no re-attach -- rewriting live state would break
/// save → restore identity.
/// v7: `TurnCtx::plan` (the live `MoveCtx`) is serialized. It carries the roll
/// tables a card shaped for the pending move; skipping it made save/restore
/// lose those tables and the next roll diverged.
/// v8: turn clock renamed (`base_time` / `bonus_time`) and `clock_hold`
/// (anim-ack pause) is part of the saved shape. Older saves are refused.
/// v9: `base_time` is **per seat** (`Vec<f32>`), and the match carries its
/// [`crate::clock::ClockSettings`] plus a `legacy_clock` flag (see
/// [`crate::record::MatchSetup::clock`]). Older saves are refused -- the
/// archived engine bundle is what replays them (`docs/REPLAY.md`).
/// v10: roster/player wire names are neutral (`persona` / `skillOwner` /
/// `affiliations` / `groupSkill`). Older saves are not loaded (SAVE_VERSION).
/// v11: state key `"charge"`; `FieldCard` named counters only (`counters`
/// map); profile `charge*` fields; `StateVar.flags`.
/// v12: idiomatic engine sentinels. `MoveCtx` drops `ROLLER_UNSET` /
/// `-1` / `0 = none` for `roller: Option<Seat>`, `teleport_to` / `start` /
/// `stop_at: Option<Tile>`, `steps: Option<i32>`, `min_roll: Option<i32>`;
/// `Roll` carries `dice: Dice`. `World.recorded_roll` is `Option<i32>`
/// (the `no_recorded_roll` default is gone). `TriggerBuy.deal_owner` is
/// `Option<Payee>` and `deal_houses` is `Option<i32>`. No compat shims --
/// older saves are refused (replays ride archived engine bundles).
/// v13: per-seat order-roll acks (`order_ready`), so the order phase ends on
/// every client's ack instead of always burning its 4s cap.
/// v14: roll transactions (`World.open_rolls`, `next_roll_id`, the turn's
/// `roll_history` / `fixed_roll`, `World.blocked_settle`). A roll in flight
/// is live state, not a rebuildable view, so saves carry it.
/// v15: the effective card of a field instance (`FieldCard.effective_card`) and
/// the pre-dice claim on a move (`TurnCtx.plan.claimed`), both
/// `serde(default)` -- a v14 save restores with them unset.
/// v16: counteraction history (`World.countered_this_turn`, `World.played_cards`
/// over `MAX_PLAY_LOG`). Both are durable facts a save taken mid-turn must
/// carry (design G06 §7).
/// v17: the permitted over-limit hand (`MatchPlayer.over_hand_allowed`,
/// `serde(default)`). A save taken over the limit must carry it -- the `end`
/// gate reads it (design G14 §8).
/// v18: deck inspection frames (`World.inspection_frames`,
/// `next_inspection_id`) and the public reveal records (`World.reveals`). A
/// save may be taken while a look is paused and the frame holds cards in no
/// pile, so dropping it loses them; the reveal overlay would otherwise
/// vanish mid-routine (design G11).
/// v19: `ClockHold.member` became `members` -- every human seat whose
/// presentation is pending holds the clock (a multi-human prompt / vote),
/// not only the acting seat.
/// v20: the instance edges and the owner order (`FieldCard.on` /
/// `created_by` / `effective`, `MatchState.owned_seq` / `next_owned_seq`). All
/// `serde(default)`; the attachment relation is a persisted relation, not a
/// repairable scalar, so the version moves (design G08 §9).
/// v21: G10's durable effect-outcome state -- deferred events (with their
/// draw ordinal), world checkpoints with their owners, the snapshot key
/// counter, and the torn routine's host journal / guest answers on `Pending`.
/// All are `serde(default)`; older saves are refused (replays ride archived
/// engine bundles).
/// v22: ABI-08's per-seat one-shot `discard_next` flag.
/// v23: the pre-v22 fire counters (`state["charge"]` / `state["tempFire"]`,
/// carried with their `StateVar.max`) fold into the seat's held-token rows,
/// bound to the persona-skill instance. A v22 save is accepted as a one-step
/// migration source; every other older version is refused. No shape change.
/// v24: the human turn timeout's 500 ms grace (`timeout_grace`) is persisted.
/// v23 saves remain the one-step migration source; the missing grace defaults
/// to zero.
/// v25: members whose last SSE stream closed (`presentation_away`) are saved.
/// v24 saves remain the one-step migration source; the list defaults empty.
pub const SAVE_VERSION: u32 = 25;

/// FIRE-TOKENS-1: fold a v22 save's dead fire state into the held-token store.
/// The pre-re-home model kept 火罐 / temp pots as keyed state
/// (`state["charge"]` / `state["tempFire"]`, wire names frozen); `fire::get` /
/// `fire::max` read token rows and see 0 otherwise. Each legacy value and its
/// advertised `StateVar.max` become a row of the seat's persona-skill instance
/// (`-1` when the seat has none), and the state key is dropped. A row that
/// already exists wins -- only a missing one is created.
fn fold_legacy_fire(world: &mut World) {
    for i in 0..world.st.players.len() {
        let uid = world.persona_skill_uid(i as i32);
        let p = &mut world.st.players[i];
        for name in ["charge", "tempFire"] {
            let Some(var) = p.state.remove(name) else {
                continue;
            };
            if p.tokens.iter().any(|c| c.name == name) {
                continue;
            }
            p.tokens.push(crate::state::Counter {
                name: name.to_string(),
                value: var.value,
                instance: (uid >= 0).then_some(uid),
                max: var.max,
            });
        }
    }
}

/// Fill the two serde-skipped rule-id tables (`World::rule_ids` and its
/// group-skill subset). Both are derived state: the ruleset is asked **once**
/// and the subset is a filter over that answer, so a build and a restore can
/// never disagree about which names a card area keeps.
fn bind_rule_ids(world: &mut World, data: &crate::data::GameData, rules: &dyn CardRules) {
    let ids = rules.rule_ids();
    world.group_skill_ids = std::sync::Arc::new(
        ids.iter()
            .filter(|id| data.is_group_skill(id))
            .cloned()
            .collect(),
    );
    world.rule_ids = std::sync::Arc::new(ids.into_iter().collect());
}

/// Is the money-pipeline stage tracing on? `STAGE_DBG` is an environment
/// variable, which wasm32 always answers `None` for: the browser build turns
/// the same lines on with the `stage-dbg` cargo feature instead.
pub fn stage_dbg() -> bool {
    cfg!(feature = "stage-dbg") || std::env::var_os("STAGE_DBG").is_some()
}

/// A running match.
pub struct Match {
    data: Arc<GameData>,
    rules: Arc<dyn CardRules>,
    mode: MatchMode,
    world: World,
    pending: Option<Pending>,
    live_rng: Rng,
    wait: f32,
    /// Per-seat order-roll acks. The order phase ends as soon as every seat
    /// with a client has one; [`ORDER_WAIT`] is only the cap. Seat order, so
    /// it follows the rolled seat order (`roll_order` runs before the first
    /// ack can arrive).
    order_ready: Vec<bool>,
    /// Per-seat 免费时间 pool (drains first).
    bonus_time: Vec<f32>,
    /// Per-seat 恢复时间 pool (drains second).
    base_time: Vec<f32>,
    timed_out: bool,
    timeout_grace: f32,
    vote: MatchVote,
    vote_seq: i32,
    vote_cooldown: f32,
    deferred: Vec<Deferred>,
    /// Public state version: the identity of one [`MatchState`] frame.
    ///
    /// **Invariant: `seq` moves exactly when [`Self::changed`].** Three
    /// consumers key on it and would otherwise serve a stale frame after a
    /// change it did not observe:
    ///
    /// * the SSE `match` event (`server/src/sse.rs`) only emits when `seq`
    ///   differs from the last one sent -- a change that leaves `seq` alone is
    ///   never broadcast;
    /// * the client's `OnlineExtras` cache (`webui/src/game/viewExtras.ts`)
    ///   is keyed `state.seq:prompt.id`;
    /// * the clock hold is armed with the current `seq` and
    ///   [`Self::anim_done`] treats a lower one as a stale ack.
    ///
    /// The vote used to break this: casting / auto-filling / ending a vote
    /// set `changed` but left `seq` alone, so a vote never reached online
    /// clients. Every `changed = true` site must pair with `seq += 1`.
    ///
    /// Not a gameplay counter: `decision_seed` mixes it only to vary bot
    /// search samples ("never game state", `server/src/lib.rs`), and a record
    /// replays through the engine bundle that wrote it (`docs/REPLAY.md` §9),
    /// so changing where it bumps is not a rules or replay break.
    seq: i32,
    clock_hold: Option<ClockHold>,
    /// Simulation forks skip presentation ACKs; real online matches keep the
    /// default false. This is runtime mode, not saved gameplay state.
    simulation: bool,
    /// Last-SSE-closed members excluded from subsequent presentation holds.
    presentation_away: Vec<i32>,
    /// Set on every visible change; [`Self::take_changed`] drains it. Must
    /// move with [`Self::seq`] -- see the note there.
    changed: bool,
    /// STACK-01: true while [`Self::flush_deferred`] is draining. Nested
    /// `execute` (Leave → start(Act)) must not re-enter the drain.
    flushing_deferred: bool,
    /// Simulation-mode answers (`docs/BOT.md` §3.2). `None` on a live match:
    /// the halt/replay model is what recordings and the server protocol ride.
    /// A fork installs one so every prompt is answered inline -- one forward
    /// pass per routine instead of one per prompt.
    provider: Option<Box<dyn AnswerProvider>>,
    /// Every [`Answered`] [`Match::complete_prompt`] committed, in order. The
    /// simulation-equivalence tests replay these through an
    /// [`AnswerProvider`] and demand identical checkpoints (B2's gate);
    /// drained with [`Match::take_prompt_log`]. Small enough to keep live
    /// (one entry per prompt).
    prompt_log: Vec<Answered>,
}

impl Match {
    /// Serialize the whole match (not the shared data / rules) to JSON.
    pub fn save(&self) -> String {
        let saved = Saved {
            version: SAVE_VERSION,
            mode: self.mode,
            world: self.world.clone(),
            pending: self.pending.clone(),
            live_rng: self.live_rng.clone(),
            wait: self.wait,
            order_ready: self.order_ready.clone(),
            bonus_time: self.bonus_time.clone(),
            base_time: self.base_time.clone(),
            clock: self.world.clock,
            legacy_clock: self.world.legacy_clock,
            timed_out: self.timed_out,
            timeout_grace: self.timeout_grace,
            vote: self.vote.clone(),
            vote_seq: self.vote_seq,
            vote_cooldown: self.vote_cooldown,
            deferred: self.deferred.clone(),
            seq: self.seq,
            clock_hold: self.clock_hold.clone(),
            presentation_away: self.presentation_away.clone(),
        };
        serde_json::to_string(&saved).expect("match state serializes")
    }

    /// Rebuild a match written by [`Match::save`].
    pub fn restore(
        data: Arc<GameData>,
        rules: Arc<dyn CardRules>,
        json: &str,
    ) -> Result<Self, Msg> {
        let s: Saved = serde_json::from_str(json)
            .map_err(|e| Msg::new("err.save_corrupt").text("detail", e.to_string()))?;
        Self::restore_saved(data, rules, s)
    }

    /// [`Match::restore`] over an already-parsed save document -- the bot's
    /// fork materialisation, which builds the value in memory and must not pay
    /// for a string round trip (`docs/BOT.md` B4).
    pub fn restore_value(
        data: Arc<GameData>,
        rules: Arc<dyn CardRules>,
        v: serde_json::Value,
    ) -> Result<Self, Msg> {
        let s: Saved = serde_json::from_value(v)
            .map_err(|e| Msg::new("err.save_corrupt").text("detail", e.to_string()))?;
        Self::restore_saved(data, rules, s)
    }

    fn restore_saved(
        data: Arc<GameData>,
        rules: Arc<dyn CardRules>,
        s: Saved,
    ) -> Result<Self, Msg> {
        // The current version plus the two preceding versions. v23 is the
        // current master baseline; v24/v25 are one-step migrations.
        if s.version < SAVE_VERSION - 2 || s.version > SAVE_VERSION {
            return Err(Msg::new("err.save_version"));
        }
        // `SAVE_VERSION` is current (or the one-step source above), so every
        // mark / token row is already stamped with its owning `instance` at
        // creation time. No re-attach runs here: rewriting live v6 state
        // would break save → restore identity (fuzz_save_restore).
        let mut world = s.world;
        if s.version < SAVE_VERSION {
            fold_legacy_fire(&mut world);
        }
        // Serde-skipped: re-derive the rule-entity ids from the ruleset (with
        // the group-skill subset) once the board that classifies them is in
        // hand, below.
        // Same-version saves could predate the field (a hand-built v13 blob);
        // a short vector would index-panic on the first ack.
        let mut order_ready = s.order_ready;
        order_ready.resize(world.st.players.len(), false);
        // v9: clock settings live on the World (so `PlayCtx` sees them mid-routine)
        // and are mirrored at the Saved top level for the bot mirror / docs.
        world.clock = s.clock;
        world.legacy_clock = s.legacy_clock;
        // The record / save carries its own board when one was in force
        // (`MatchSetup::board`); fall back to the host's `data.tiles`.
        let data = match &world.board {
            Some(board) => {
                let mut d = (*data).clone();
                d.tiles = board.clone();
                d.rebuild_grid_cells();
                Arc::new(d)
            }
            None => data,
        };
        bind_rule_ids(&mut world, &data, &*rules);
        Ok(Self {
            data,
            rules,
            mode: s.mode,
            world,
            pending: s.pending,
            live_rng: s.live_rng,
            wait: s.wait,
            order_ready,
            bonus_time: s.bonus_time,
            base_time: s.base_time,
            timed_out: s.timed_out,
            timeout_grace: s.timeout_grace,
            vote: s.vote,
            vote_seq: s.vote_seq,
            vote_cooldown: s.vote_cooldown,
            deferred: s.deferred,
            seq: s.seq,
            clock_hold: s.clock_hold,
            simulation: false,
            presentation_away: s.presentation_away,
            changed: true,
            provider: None,
            flushing_deferred: false,
            prompt_log: Vec::new(),
        })
    }

    /// Apply the tunables a [`crate::record::MatchSetup`] records: the named
    /// rule parameters and (when present) the tile table. Call after any
    /// [`Match::new*`] constructor that did not take a setup, so the match
    /// runs on -- and `save()` carries -- exactly what the record names.
    /// Empty `rule_params` / `board: None` mean the code default and the
    /// host's `data.tiles` respectively.
    pub fn apply_setup_tunables(
        &mut self,
        rule_params: &std::collections::BTreeMap<String, i32>,
        board: Option<&[crate::data::TileData]>,
    ) {
        self.world.rule_params = rule_params.clone();
        if let Some(board) = board {
            self.set_board(board.to_vec());
        }
    }

    /// Force the tile table for this match (from [`crate::record::MatchSetup::board`]
    /// or a host that wants a non-default board). Replaces `data.tiles` on a
    /// private copy of the shared [`GameData`] and records the table on the
    /// world so `save()` / restore remain self-contained.
    pub fn set_board(&mut self, board: Vec<crate::data::TileData>) {
        let mut d = (*self.data).clone();
        d.tiles = board.clone();
        d.rebuild_grid_cells();
        self.data = Arc::new(d);
        self.world.board = Some(board);
    }

    /// A match from `(members, seed, mode, weights)`. At most 10 players.
    ///
    /// **Legacy** seeding: xoshiro256\*\* keyed by a `u64`. This is the stream
    /// every record written before the commit-reveal switch runs on, and the
    /// only way to rebuild one byte-identically. New matches go through
    /// [`Match::new_seeded`] (`docs/FAIRNESS.md`). Runs on
    /// [`ClockSettings::default`] with **new** clock semantics; a pre-settings
    /// record rebuilds through [`Match::new_with_clock`] with `legacy = true`.
    pub fn new(
        data: Arc<GameData>,
        rules: Arc<dyn CardRules>,
        members: &[RoomMember],
        seed: u64,
        mode: MatchMode,
        weights: ScoreWeights,
    ) -> Self {
        Self::new_with_clock(
            data,
            rules,
            members,
            seed,
            mode,
            weights,
            crate::clock::ClockSettings::default(),
            false,
        )
    }

    /// [`Match::new`] with explicit clock settings and the legacy-semantics
    /// flag. `legacy = true` is only for restoring a pre-settings record
    /// (`MatchSetup { clock: None }`): base-first drain, base reset-to-hook
    /// value at turn start, prompts never draw on a pool.
    pub fn new_with_clock(
        data: Arc<GameData>,
        rules: Arc<dyn CardRules>,
        members: &[RoomMember],
        seed: u64,
        mode: MatchMode,
        weights: ScoreWeights,
        clock: crate::clock::ClockSettings,
        legacy: bool,
    ) -> Self {
        Self::build(
            data,
            rules,
            members,
            ((seed as i32) & 0x7FFF_FFFF) | 1,
            mode,
            weights,
            Rng::new(seed),
            Rng::new(seed ^ 0x5EED_1A7E),
            clock,
            legacy,
        )
    }

    /// The constructor every **new** match uses: ChaCha12 keyed by the
    /// 256-bit derived seed of the commit-reveal scheme (`docs/FAIRNESS.md`),
    /// with the live-cosmetics stream keyed by [`crate::fair::live_seed`].
    /// Runs on [`ClockSettings::default`] with **new** clock semantics.
    pub fn new_seeded(
        data: Arc<GameData>,
        rules: Arc<dyn CardRules>,
        members: &[RoomMember],
        seed: crate::rng::Seed256,
        mode: MatchMode,
        weights: ScoreWeights,
    ) -> Self {
        Self::new_seeded_with_clock(
            data,
            rules,
            members,
            seed,
            mode,
            weights,
            crate::clock::ClockSettings::default(),
            false,
        )
    }

    /// [`Match::new_seeded`] with explicit clock settings and the
    /// legacy-semantics flag. See [`Match::new_with_clock`].
    pub fn new_seeded_with_clock(
        data: Arc<GameData>,
        rules: Arc<dyn CardRules>,
        members: &[RoomMember],
        seed: crate::rng::Seed256,
        mode: MatchMode,
        weights: ScoreWeights,
        clock: crate::clock::ClockSettings,
        legacy: bool,
    ) -> Self {
        let key = seed.0;
        // Not seed bits: a match id travels in every public view, so it is
        // hashed out of the derived seed (docs/FAIRNESS.md threat model).
        let id = crate::fair::match_id(&key);
        let live = crate::fair::live_seed(&key);
        Self::build(
            data,
            rules,
            members,
            (id & 0x7FFF_FFFF) | 1,
            mode,
            weights,
            Rng::from_seed256(key),
            Rng::from_seed256(live),
            clock,
            legacy,
        )
    }

    /// Shared body of [`Match::new`] / [`Match::new_seeded`]: `match_id` is
    /// already derived from the caller's seed, and the two streams arrive
    /// fully built so the seeding recipe remains in exactly one place per
    /// algorithm.
    fn build(
        data: Arc<GameData>,
        rules: Arc<dyn CardRules>,
        members: &[RoomMember],
        match_id: i32,
        mode: MatchMode,
        weights: ScoreWeights,
        world_rng: Rng,
        live_rng: Rng,
        clock: crate::clock::ClockSettings,
        legacy_clock: bool,
    ) -> Self {
        let members = &members[..members.len().min(10)];
        // G-FLOW-12 / G-FLOW-14: the book seats 娱乐 at 3-10 and 正规 at 5-6.
        // `MatchMode::check_seats` is the bound; the lobby (web-glue) is the
        // refusal point. `Match::new` remains a harness constructor so unit
        // tests and the sim can hand-build small tables. Solo is unbounded.
        let w = weights.sanitized(ScoreWeights::default());
        // Solo with a persona already on every seat (the solo setup screen's
        // picks, its randoms resolved before the match is built) skips the
        // timed ban / pick entirely and opens the deck phase instead. Online
        // never takes this path: there `RoomMember::persona` is the lobby
        // avatar, not a match pick, and the pick phase must remain. An unknown
        // or duplicated pick is not a preset -- fall through to the pick phase.
        let preset = mode == MatchMode::Solo
            && !members.is_empty()
            && members.iter().all(|m| data.persona(&m.persona).is_some())
            && {
                let mut names: Vec<&str> = members.iter().map(|m| m.persona.as_str()).collect();
                names.sort_unstable();
                names.dedup();
                names.len() == members.len()
            };
        let st = MatchState {
            match_id,
            phase: "order".into(),
            mode: mode as i32,
            players: members
                .iter()
                .map(|m| MatchPlayer {
                    member: m.id,
                    player: m.player.clone(),
                    bot: m.bot,
                    // `ai` = the engine drives this seat. An Advanced bot is
                    // driven by an external search -- the server's `bot-service`
                    // (`docs/BOT.md` B5) online, the browser worker pool
                    // (`docs/BOT.md` B6) in Solo -- and starts held. Setup
                    // (ban / pick / deck) remains engine-side
                    // (`MatchPlayer::auto_setup`). An online room with no
                    // service attached rewrites the mentality to Standard
                    // before `new_match`; Solo's driver answers through the
                    // ordinary `act` path and falls back to the heuristic, so
                    // a seat is never parked on answers nobody will send.
                    ai: false,
                    mentality: m.mentality,
                    // Carries through `roll_order`, so the seat that rolls high
                    // keeps the persona its member was given.
                    persona: if preset {
                        m.persona.clone()
                    } else {
                        String::new()
                    },
                    ..MatchPlayer::default()
                })
                .collect(),
            score_money: w.money,
            score_property: w.property,
            score_houses: w.houses,
            time_left: ORDER_WAIT,
            ..MatchState::default()
        };
        let n = st.players.len();
        let mut world = World::new(st, n, world_rng);
        bind_rule_ids(&mut world, &data, &*rules);
        world.clock = clock;
        world.legacy_clock = legacy_clock;
        let mut m = Self {
            world,
            live_rng,
            data,
            rules,
            mode,
            pending: None,
            wait: ORDER_WAIT,
            order_ready: vec![false; n],
            // Pools start at the match settings, not at zero waiting for the
            // first `StartTimer` to fill them (v9). Legacy matches keep the
            // old empty-start: their first turn *sets* base to the hook value.
            bonus_time: if legacy_clock {
                vec![0.0; n]
            } else {
                vec![clock.bonus_time; n]
            },
            base_time: if legacy_clock {
                vec![0.0; n]
            } else {
                vec![clock.base_time; n]
            },
            timed_out: false,
            timeout_grace: 0.0,
            vote: MatchVote::default(),
            vote_seq: 0,
            vote_cooldown: 0.0,
            deferred: vec![],
            seq: 0,
            clock_hold: None,
            simulation: false,
            presentation_away: Vec::new(),
            changed: true,
            provider: None,
            flushing_deferred: false,
            prompt_log: Vec::new(),
        };
        m.direct(|cx| cx.roll_order());
        if preset {
            // Seat order is rolled; take the picks in seat order the way the
            // pick phase would, which logs each one and opens the deck phase
            // (bots submit their decks at the end of `do_pick`).
            m.direct(|cx| {
                cx.w.st.phase = "pick".into();
                cx.w.st.turn = 0;
                for i in 0..cx.w.player_count() {
                    let c = cx.w.st.players[i].persona.clone();
                    cx.do_pick(i, &c);
                }
            });
            m.wait = 0.0;
            // A table of nothing but bots has every deck already; start now
            // rather than sitting in the deck phase until the first tick.
            if m.world.st.players.iter().all(|p| p.deck_ready) {
                m.begin_play();
            }
        }
        m
    }

    // ---------------------------------------------------------------- queries

    /// The public state, with the live prompt, vote and clocks filled in.
    pub fn state(&self) -> MatchState {
        let t0 = rtimer::now();
        let st = self.state_inner();
        rtimer::add(&rtimer::STATE_NS, t0);
        st
    }

    fn state_inner(&self) -> MatchState {
        let mut st = self.world.public_state();
        st.seq = self.seq;
        st.vote = self.vote.clone();
        st.busy = self.pending.is_some();
        // The roll / end gates read this (`cant_act`), so it has to ride the
        // view: a rebuilt fork (bot-core's determinizer) restores the world
        // from the frame and would otherwise think the main move is still
        // owed, answering `roll` into `err.roll_main_used` forever.
        st.main_moved = self.world.turn.main_moved;
        if let Some(p) = &self.pending {
            let l = &p.live;
            st.prompt = l.ask.view.clone();
            st.prompt.answers = l.answers.clone();
            // Solo has no answer deadline (see `tick_live`), so don't show a
            // spent bar: report the ask's own allotment instead of the ticking
            // bot-schedule counter underneath it.
            //
            // Table-wide: the tightest pending **human** pool when the prompt
            // draws on pools (each client re-personalises via
            // [`Match::personalize_prompt_time`]); otherwise the soft window
            // `l.time_left` (bots-only, dedicated timers, Solo).
            st.prompt.time_left = self.prompt_time_left(l);
            if l.kind() == "auction" {
                st.prompt.bid = l.bid;
                st.prompt.bidder = l.bidder;
            }
        } else {
            st.prompt = Default::default();
        }
        // Not gated on a turn: the opening mulligan is a pre-turn prompt that
        // still holds the table (`arm_clock`).
        st.clock_paused = !self.clock_running();
        if st.phase == "play" && st.turn >= 0 {
            // Buy / build are settle-time offers only (`tile:property` /
            // `tile:ring` → `ctx::offer_buy` / `ctx::offer_build`). There is
            // no END-step purchase surface and no purchase previews.
            let ti = st.turn as usize;
            st.can_roll_here = false;
            st.can_end_here = false;
            st.played_count = self.world.turn.played.len() as i32;
            let bonus = self.bonus_time.get(ti).copied().unwrap_or(0.0);
            let base = self.base_time.get(ti).copied().unwrap_or(0.0);
            st.base_time = base;
            st.bonus_time = bonus;
            st.time_left = base + bonus;
            // `cant_act`'s roll / end branches, from the **live** fields the
            // gate reads (`w.st.skip_move`'s latch, `w.turn.main_moved`, the
            // hidden hand). The public `skip_move` is that same live latch --
            // it used to be re-derived from the timed / off-board layers, which
            // disagrees with the gate (a latch that ignores layer expiry, a
            // mid-turn timed layer, an off-board grant this
            // turn by MyGO:无路矢): a policy that trusted it sent `end` into
            // `err.roll_first` forever.
            {
                let live_skip = self.world.st.skip_move;
                let main_moved = self.world.turn.main_moved;
                let held = self.world.hidden.get(ti).map_or(0, |h| h.hand.len());
                let over_hand = st
                    .players
                    .get(ti)
                    .is_some_and(|p| p.over_hand_blocking(held));
                let my_turn = st.turn == ti as i32;
                let owes_roll = st.step == stage::OPS && !live_skip && !main_moved;
                let queued_end = my_turn && self.world.end_already_queued();
                st.can_roll_here = my_turn
                    && st.step == stage::OPS
                    && !st.busy
                    && !live_skip
                    && !main_moved
                    && st.roller == st.turn;
                // A queued end accepts a duplicate whatever else is up -- a
                // prompt opened by a turn-end hook, or hand overflow from one
                // (`cant_act` folds it before the busy / over-hand gates).
                st.can_end_here = queued_end
                    || (my_turn && !st.busy && st.step != stage::MOVE && !owes_roll && !over_hand);
            }
        }
        st.drive = self.drive_seats();
        // Deed-popup tile texts (`docs/TILES.md` 「Tile text」): composed from
        // the rule instances' declared texts, in body-precedence order. View
        // only -- never part of `Match::save`.
        st.tile_texts = tile_text::compose(&self.world, &self.data, self.rules.as_ref());
        st
    }

    /// Members a driver must move right now -- see [`MatchState::drive`].
    ///
    /// The engine starts nothing for them (`docs/BOT-DRIVE.md`): a bot seat and
    /// a machine-held human are answered by their client, and the acting seat
    /// joins them once its own turn clock is spent, so a seat whose client has
    /// gone quiet still finishes its turn.
    /// Public twin of the `MatchState::drive` fill, for a host that wants the
    /// list without a per-viewer frame.
    pub fn drive(&self) -> Vec<i32> {
        self.drive_seats()
    }

    fn drive_seats(&self) -> Vec<i32> {
        if self.mode == MatchMode::Solo || self.ended() || self.clock_hold.is_some() {
            return Vec::new();
        }
        let st = &self.world.st;
        // Before play only a prompt (初始重抽) is a drive surface; the rest of
        // setup is engine-side.
        if st.phase != "play" && st.prompt.id == 0 {
            return Vec::new();
        }
        // A probe ships the whole match frame, so only name seats that can
        // have a decision right now: the open prompt's unanswered seats, or
        // (outside a prompt) the actor. Returning every machine seat made the
        // server probe nine idle bots several times a second and starve the
        // tick loop on a ten-seat table (room 56XQFP, ~0.4 Hz). The cost: an
        // advanced bot away from its turn is no longer polled for `ponder`
        // speculation; it still gets its own decisions.
        if st.prompt.id > 0 {
            return st
                .prompt
                .players
                .iter()
                .enumerate()
                .filter(|(k, _)| st.prompt.answers.get(*k).copied().unwrap_or(-1) < 0)
                .filter_map(|(_, &s)| {
                    let i = s as usize;
                    let p = st.players.get(i)?;
                    (!p.bankrupt && (p.bot || p.ai || p.out() || self.auto_player(i)))
                        .then_some(p.member)
                })
                .collect();
        }
        let actor = if st.step == stage::OPS && !st.skip_move && st.roller >= 0 {
            st.roller as usize
        } else {
            st.turn.max(0) as usize
        };
        let spent = st.phase == "play" && self.clock_running() && self.timed_out;
        let Some(p) = st.players.get(actor) else {
            return Vec::new();
        };
        if p.bankrupt || p.out() || !(p.bot || p.ai || spent) {
            return Vec::new();
        }
        vec![p.member]
    }

    /// Seat `i`'s pool remaining (bonus + base), clamped at 0 for display.
    fn pool_left(&self, i: usize) -> f32 {
        self.pool_total(i).max(0.0)
    }

    /// Seat `i`'s raw pool total, which may be slightly negative during the
    /// prompt grace window (see [`REMOTE_GRACE`]).
    fn pool_total(&self, i: usize) -> f32 {
        let b = self.bonus_time.get(i).copied().unwrap_or(0.0);
        let base = self.base_time.get(i).copied().unwrap_or(0.0);
        b + base
    }

    /// Drain seat `i`'s pool by `dt`: **bonus first, then base**. Does not
    /// clamp at zero -- the prompt path relies on a small negative total as
    /// the [`REMOTE_GRACE`] window before forcing a default answer.
    fn drain_pool(&mut self, i: usize, dt: f32) {
        if i >= self.bonus_time.len() || i >= self.base_time.len() {
            return;
        }
        if self.bonus_time[i] > 0.0 {
            self.bonus_time[i] -= dt;
            if self.bonus_time[i] < 0.0 {
                // Spill the overshoot into base so the total moves by exactly dt.
                self.base_time[i] += self.bonus_time[i];
                self.bonus_time[i] = 0.0;
            }
        } else {
            self.base_time[i] -= dt;
        }
    }

    /// The whole-match clock predicate: `false` only while a presentation is
    /// owed on some human seat (the gate is closed). Machine seats and Solo
    /// never close it, so this doubles as the `clockPaused` publication and the
    /// fixed-window drain guard.
    fn clock_running(&self) -> bool {
        self.clock_hold.is_none()
    }

    /// The per-seat predicate: `false` while this seat still owes an anim ack.
    /// Drain decisions use this, so a seat that is not being presented to keeps
    /// its clock (a multi-human prompt only freezes the seats still animating).
    fn clock_running_for(&self, seat: usize) -> bool {
        let Some(hold) = &self.clock_hold else {
            return true;
        };
        !self
            .world
            .st
            .players
            .get(seat)
            .is_some_and(|p| hold.members.contains(&p.member))
    }

    /// True while any of `seats` has presentation pending. A live window
    /// (prompt soft window, end-match vote) is shared table-wide, so one held
    /// seat freezes it for everyone until every held seat has caught up.
    fn clock_paused_any(&self, seats: &[usize]) -> bool {
        seats.iter().any(|&s| !self.clock_running_for(s))
    }

    /// AUCTION_EXTEND is a **grant**, not a borrow: a bid tops every
    /// still-pending human seat's total remaining up to at least
    /// [`AUCTION_EXTEND`] by adding the shortfall to that seat's `base_time`
    /// (may exceed the refill cap -- the point is to keep the table moving,
    /// not to respect a per-turn budget). `Live::place_bid` separately raises
    /// the soft window `l.time_left` so bots reschedule.
    fn grant_auction_extend(&mut self) {
        if !self
            .pending
            .as_ref()
            .is_some_and(|p| self.prompt_uses_pool(&p.live))
        {
            return;
        }
        let mut grants: Vec<(usize, f32)> = Vec::new();
        if let Some(p) = &self.pending {
            for (k, &s) in p.live.ask.view.players.iter().enumerate() {
                if p.live.answers[k] >= 0 {
                    continue;
                }
                let seat = s as usize;
                if self.auto_player(seat) {
                    continue;
                }
                let total = self.pool_total(seat);
                if total < AUCTION_EXTEND {
                    grants.push((seat, AUCTION_EXTEND - total));
                }
            }
        }
        for (seat, add) in grants {
            if seat < self.base_time.len() {
                self.base_time[seat] += add;
            }
        }
    }

    /// True when this prompt draws on the answering seats' pools (new clock
    /// semantics, ordinary prompts). Bankruptcy leftover auctions and every
    /// pre-settings (`legacy_clock`) prompt run on a fixed window instead.
    fn prompt_uses_pool(&self, l: &Live) -> bool {
        !self.world.legacy_clock && l.use_pool
    }

    /// The table-wide prompt countdown published on [`MatchState::prompt`]:
    /// the **tightest** pending human pool when the prompt draws on pools,
    /// otherwise the soft window `l.time_left` (bots-only prompts, dedicated
    /// timers, Solo). Each client re-personalises via
    /// [`Match::personalize_prompt_time`].
    fn prompt_time_left(&self, l: &Live) -> f32 {
        if self.mode == MatchMode::Solo {
            // Solo has no answer deadline (see `tick_live`), so don't show a
            // spent bar: report the ask's own allotment instead of the ticking
            // bot-schedule counter underneath it.
            return l.ask.view.time_left.max(l.time_left).max(0.0);
        }
        if self.prompt_uses_pool(l) {
            let mut tightest: Option<f32> = None;
            for (k, &s) in l.ask.view.players.iter().enumerate() {
                if l.answers[k] >= 0 {
                    continue;
                }
                let seat = s as usize;
                if self.auto_player(seat) {
                    continue;
                }
                let left = self.pool_left(seat);
                tightest = Some(match tightest {
                    None => left,
                    Some(t) => t.min(left),
                });
            }
            if let Some(t) = tightest {
                return t;
            }
        }
        l.time_left.max(0.0)
    }

    /// Personalise a [`MatchState`] built by [`Match::state`] for one viewer:
    /// when that member is a pending human on a pool-consuming prompt, their
    /// own pool remaining replaces the table-wide tightest. Rules-worker's
    /// `view` op calls this so each client sees its own countdown. No-op on
    /// dedicated timers / legacy prompts / non-pending seats.
    pub fn personalize_prompt_time(&self, st: &mut MatchState, member: i32) {
        let Some(p) = &self.pending else { return };
        let l = &p.live;
        if !self.prompt_uses_pool(l) {
            return;
        }
        let Some(seat) = self.player_index(member) else {
            return;
        };
        let Some(k) = l.ask.view.player_index(seat as i32) else {
            return;
        };
        if l.answers[k] >= 0 || self.auto_player(seat) {
            return;
        }
        st.prompt.time_left = self.pool_left(seat);
    }

    /// True once after every change; the server broadcasts on it.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// The public state version (`seq` moves exactly when `changed`): a cache
    /// key for anything derived from the whole state, e.g. tile quotes.
    pub fn seq(&self) -> i32 {
        self.seq
    }

    pub fn ended(&self) -> bool {
        self.world.st.phase == "ended"
    }

    /// Events with id greater than `last_id` (`EventsSince`).
    ///
    /// Clones each event (several heap strings per row) -- take
    /// [`Match::events_since_ref`] when the caller only reads them.
    pub fn events_since(&self, last_id: i32) -> Vec<MatchEvent> {
        self.world
            .recent
            .iter()
            .filter(|e| e.id > last_id)
            .cloned()
            .collect()
    }

    /// Events with id greater than `last_id`, borrowed -- no `MatchEvent`
    /// clone. Same shape as [`Match::hand_len_first`]: the non-cloning
    /// sibling of [`Match::events_since`] for callers that only scan, find,
    /// or map keys. The owned form stays for JSON / SSE / snapshot boundaries
    /// that need a `Vec<MatchEvent>`.
    pub fn events_since_ref(&self, last_id: i32) -> impl Iterator<Item = &MatchEvent> + '_ {
        self.world.recent.iter().filter(move |e| e.id > last_id)
    }

    fn player_index(&self, member: i32) -> Option<usize> {
        self.world
            .st
            .players
            .iter()
            .position(|s| s.member == member)
    }

    pub fn player_of_member(&self, member: i32) -> Option<&MatchPlayer> {
        self.player_index(member).map(|i| &self.world.st.players[i])
    }

    /// The member's hand -- private, never part of [`Match::state`].
    /// Test seam: set a player's persona (exclusive-card checks read it).
    #[doc(hidden)]
    pub fn set_persona(&mut self, member: i32, persona: &str) {
        if let Some(i) = self.player_index(member) {
            self.world.st.players[i].persona = persona.to_string();
            self.world
                .bind_skills(self.data.as_ref(), &*self.rules, i as i32);
        }
    }

    /// Test seam: put cards straight into a player's hand.
    #[doc(hidden)]
    pub fn give_cards(&mut self, member: i32, cards: &[&str]) {
        let Some(i) = self.player_index(member) else {
            return;
        };
        for c in cards {
            self.world.hidden[i].hand.push((*c).to_string());
        }
    }

    /// Test seam: the replayable world, for arranging a scenario (money,
    /// positions, deeds, piles, loaded dice). Only valid with no routine
    /// pending -- a pending routine re-runs from its own snapshot.
    /// Put a seat back on the engine's prompt/turn schedule (or take it off).
    /// Safe while a routine is pending -- it writes one flag, not the world.
    ///
    /// A replayer uses this: until the driver records bot commands itself, a
    /// replay must reproduce what the engine decided by letting the engine
    /// decide again (`docs/BOT-DRIVE.md`, S1).
    #[doc(hidden)]
    pub fn set_machine_seat(&mut self, member: i32, ai: bool) {
        if let Some(i) = self.player_index(member) {
            self.world.st.players[i].ai = ai;
        }
    }

    #[doc(hidden)]
    pub fn world_mut(&mut self) -> &mut World {
        assert!(
            self.pending.is_none(),
            "world_mut while a routine is pending: {:?}",
            self.pending.as_ref().map(|p| &p.routine)
        );
        self.changed = true;
        self.seq += 1;
        &mut self.world
    }

    /// Edit the world **while a routine is suspended**: the write lands on the
    /// pending snapshot too, which is what the routine re-runs from -- a live
    /// write alone would be overwritten by the next step. Note the re-run
    /// starts over from the snapshot, so the edit reads as *pre*-routine
    /// state; a change that must land mid-routine (after a frame pinned its
    /// tile) needs a card body instead.
    #[doc(hidden)]
    pub fn edit_world(&mut self, edit: impl Fn(&mut World)) {
        self.changed = true;
        self.seq += 1;
        edit(&mut self.world);
        if let Some(p) = self.pending.as_mut() {
            edit(&mut p.snapshot);
        }
    }

    #[doc(hidden)]
    pub fn world(&self) -> &World {
        &self.world
    }

    /// Read the real per-seat free/recovery pools. This is deliberately a
    /// read-only view of the engine clock, not the public soft prompt window.
    #[doc(hidden)]
    pub fn clock_pool(&self, seat: usize) -> (f32, f32) {
        (
            self.bonus_time.get(seat).copied().unwrap_or(0.0),
            self.base_time.get(seat).copied().unwrap_or(0.0),
        )
    }

    /// Set the real pools for clock acceptance fixtures. The production tick
    /// path remains unchanged; this only controls its initial condition.
    #[doc(hidden)]
    pub fn set_clock_pool(&mut self, seat: usize, bonus: f32, base: f32) {
        if seat >= self.bonus_time.len() || seat >= self.base_time.len() {
            return;
        }
        self.bonus_time[seat] = bonus.max(0.0);
        self.base_time[seat] = base.max(0.0);
        self.timed_out = false;
    }

    /// The 256-bit keys of this match's two streams (`world.rng`, `live_rng`),
    /// when they are ChaCha streams. What `docs/FAIRNESS.md`'s verify step
    /// compares against the derived seed; `None` on the legacy xoshiro
    /// stream.
    pub fn seed256s(&self) -> (Option<[u8; 32]>, Option<[u8; 32]>) {
        (self.world.rng.seed256(), self.live_rng.seed256())
    }

    pub fn hand_of(&self, member: i32) -> Vec<String> {
        self.player_index(member)
            .map(|i| self.world.hidden[i].hand.clone())
            .unwrap_or_default()
    }

    /// Hand length and first card id, without cloning the hand -- the rollout
    /// heuristic's over-hand discard branch only needs these.
    pub fn hand_len_first(&self, member: i32) -> (usize, Option<String>) {
        match self.player_index(member) {
            Some(i) => {
                let h = &self.world.hidden[i].hand;
                (h.len(), h.first().cloned())
            }
            None => (0, None),
        }
    }

    /// The decision surface at `member`'s seat, without cloning [`MatchState`]
    /// and without the buy/build previews. The rollout loop calls this every
    /// tick; [`Match::state`] runs only when a surface is actually found.
    pub fn surface_probe(&self, member: i32) -> SurfaceProbe {
        let st = &self.world.st;
        let seat = self.player_index(member).map(|i| i as i32);
        let prompt = self.pending.as_ref().map(|p| &p.live);
        let (prompt_id, prompt_waiting) = match prompt {
            Some(l) => {
                let id = l.ask.view.id;
                let waiting = id > 0
                    && seat.is_some_and(|s| {
                        l.ask
                            .view
                            .player_index(s)
                            .is_some_and(|k| l.answers.get(k).copied().unwrap_or(-1) < 0)
                    });
                (id, waiting)
            }
            None => (0, false),
        };
        let my_turn = seat.is_some_and(|s| st.turn == s);
        let turn_surface = my_turn
            && self.pending.is_none()
            && (st.step == stage::OPS || st.step == stage::END)
            && st.phase == "play";
        SurfaceProbe {
            round: st.round,
            turn: st.turn,
            step: st.step,
            phase_is_play: st.phase == "play",
            busy: self.pending.is_some(),
            prompt_id,
            prompt_waiting,
            turn_surface,
        }
    }

    /// The member's remaining draw pile, **sorted by card id**.
    ///
    /// The pile's order is the shuffled one the engine draws from, so it never
    /// leaves the engine -- what a caller gets is the *contents*, which is what
    /// a deck list is. Sort the ids however you like for display; sorting here
    /// is what keeps the wire from carrying the draw order.
    /// This turn's played card ids and how many of them were hand-card plays.
    /// `TurnCtx` stays off the wire (its plan internals are huge); a view that
    /// needs the play history for a fork reads it here.
    pub fn played_context(&self) -> (&[String], usize) {
        (&self.world.turn.played, self.world.turn.cards_played)
    }

    /// The caller's own innermost open inspection frame, for
    /// `MatchView.inspection`: the cards they are looking at, top-first.
    pub fn inspection_of(&self, member: i32) -> Option<crate::state::InspectionView> {
        let seat = self.player_index(member)? as i32;
        let frame = self
            .world
            .inspection_frames
            .iter()
            .rfind(|f| f.looker == seat)?;
        Some(crate::state::InspectionView {
            cards: frame
                .cards
                .iter()
                .filter(|c| c.revealed)
                .map(|c| c.id.clone())
                .collect(),
            public: frame.public,
        })
    }

    pub fn draw_of(&self, member: i32) -> Vec<String> {
        let mut v = self
            .player_index(member)
            .map(|i| self.world.hidden[i].deck.clone())
            .unwrap_or_default();
        v.sort();
        v
    }

    /// Per-card notes for the member's hand.
    pub fn hand_notes_of(&self, member: i32) -> Vec<Msg> {
        let cx = self.view_cx();
        self.hand_notes_with(&cx, member)
    }

    /// [`Match::hand_notes_of`] on a caller-owned context (one world clone for
    /// a whole `views()` call instead of one per seat).
    pub fn hand_notes_with(&self, cx: &PlayCtx<'_>, member: i32) -> Vec<Msg> {
        let Some(i) = self.player_index(member) else {
            return vec![];
        };
        self.world.hidden[i]
            .hand
            .iter()
            .map(|c| self.rules.hand_note(cx, i, c))
            .collect()
    }

    /// Per-tile "what to expect" quotes for the board captions
    /// ([`purchase::tile_quotes`]), parallel to the board's tiles.
    ///
    /// The figures are read from `member`'s seat so every tile is about the
    /// player looking at it: someone else's land always shows the rent it
    /// charges (`-`), and only the viewer's **own** tiles switch by turn --
    /// their next-stage build cost while it is their turn, the
    /// income they generate otherwise. An unknown member (spectator / replay
    /// with no seat) gets the seat-independent reading: base price, base
    /// rent, force-buy.
    pub fn tile_quotes(&self, member: i32) -> Vec<Option<crate::state::TileQuote>> {
        purchase::tile_quotes(
            &self.data,
            &self.world,
            &*self.rules,
            self.player_index(member),
        )
    }

    /// The seat-independent quote table ([`purchase::tile_quotes_base`]):
    /// compute once per `views()` call, then [`Match::tile_quotes_from`] each
    /// seat. A frame's `BuyGate` / `Buy*` work is per seat, the base is not.
    pub fn tile_quotes_base(&self) -> Vec<Option<crate::state::TileQuote>> {
        purchase::tile_quotes_base(&self.data, &self.world)
    }

    /// The member's quote table on top of a shared base -- the same answer as
    /// [`Match::tile_quotes`], minus the seat-independent pass.
    pub fn tile_quotes_from(
        &self,
        base: &[Option<crate::state::TileQuote>],
        member: i32,
    ) -> Vec<Option<crate::state::TileQuote>> {
        let mut out = base.to_vec();
        if let Some(me) = self.player_index(member) {
            purchase::tile_quotes_viewer(&mut out, &self.data, &self.world, &*self.rules, me);
        }
        out
    }

    /// Per-viewer extras the client's 托管 autopilot reads on top of [`Match::state`].
    ///
    /// Two things the shared [`MatchState`] deliberately does not carry:
    ///
    /// * `aiAnswer` -- the engine's own AI answer for **this** player's live
    ///   prompt (`Ask::ai` / `ai_picked` / `worth`), only while they are still
    ///   waiting on it. Never another seat's entry: an auction ceiling is
    ///   hidden information. That is data, not a takeover -- the seat still
    ///   belongs to the player, and a browser autopilot just relays it through
    ///   the ordinary `act` path.
    /// * `playable` -- parallel to [`Match::hand_of`]: would `cant_play` allow
    ///   each card right now? Recomputed from the world, so the client does not
    ///   have to re-derive the phase / exclusive / status gates.
    /// * `estCost` -- parallel to `playable`: the card's bot-only **estimated
    ///   execution cost** (`prop::EST_COST`, user ruling 2026-10-07). Bots and
    ///   the autopilot read it as a reserve check; it is never legality.
    ///
    /// Both view builders (`web-glue` and `rules-worker`) merge this into the
    /// match frame.
    pub fn view_extras(&self, member: i32) -> serde_json::Value {
        let t0 = rtimer::now();
        let v = self.view_extra_inner(member);
        rtimer::add(&rtimer::VIEW_EXTRA_NS, t0);
        v
    }

    /// Typed twin of [`Match::view_extras`] for in-process callers (the bot's
    /// rollout / action abstraction). Same fields, no JSON round trip.
    pub fn view_extras_typed(&self, member: i32) -> ViewExtra {
        let cx = self.view_cx();
        self.view_extras_typed_with(&cx, member)
    }

    /// [`Match::view_extras_typed`] on a caller-owned context: a `views()`
    /// call over N seats pays the world clone once instead of N times.
    pub fn view_extras_typed_with(&self, cx: &PlayCtx<'_>, member: i32) -> ViewExtra {
        let t0 = rtimer::now();
        let v = self.view_extra_parts(cx, member);
        rtimer::add(&rtimer::VIEW_EXTRA_NS, t0);
        v
    }

    fn view_extra_inner(&self, member: i32) -> serde_json::Value {
        let cx = self.view_cx();
        let p = self.view_extra_parts(&cx, member);
        let ai_answer = p.ai_answer.map(|a| {
            serde_json::json!({
                "answer": a.answer,
                "picked": a.picked,
                "worth": a.worth,
            })
        });
        serde_json::json!({
            "aiAnswer": ai_answer,
            "playable": p.playable,
            "aiPlayable": p.ai_playable,
            "estCost": p.estimated_cost,
            "skills": p.skills,
        })
    }

    fn view_extra_parts(&self, cx: &PlayCtx<'_>, member: i32) -> ViewExtra {
        let Some(i) = self.player_index(member) else {
            return ViewExtra::default();
        };
        let ai_answer = self.pending.as_ref().and_then(|p| {
            let l = &p.live;
            let k = l.ask.view.player_index(i as i32)?;
            if l.answers.get(k).copied().unwrap_or(-1) >= 0 {
                return None;
            }
            Some(RawAiAnswer {
                answer: l.ask.ai.get(k).copied().unwrap_or(l.ask.view.fallback),
                picked: l.ask.ai_picked.get(k).cloned().unwrap_or_default(),
                worth: l.ask.worth.get(k).copied().unwrap_or(0),
            })
        });
        let mut playable = Vec::new();
        let mut ai_playable = Vec::new();
        let mut estimated_cost = Vec::new();
        // One `cant_play` / `ai_play` per distinct card id: a hand may hold
        // duplicates and both are pure queries of the (unchanged) state within
        // this loop.
        let mut memo: std::collections::HashMap<&str, (bool, bool)> =
            std::collections::HashMap::new();
        for c in &self.world.hidden[i].hand {
            let (ok, ai_ok) = *memo.entry(c.as_str()).or_insert_with(|| {
                (
                    cx.cant_play(i, c, false).is_none(),
                    self.rules.ai_play(cx, i, c),
                )
            });
            playable.push(ok);
            ai_playable.push(ai_ok);
            estimated_cost.push(self.rules.card_prop(c, crate::state::prop::EST_COST));
        }
        // The viewer's pressable skills: every `skill:*` field instance with an
        // activatable `On::Play`, gated through the same `cant_act` the
        // `act: "skill"` request takes -- so "shown enabled" ⇔ "accepted".
        // Passive / hook-only skills (`has_play` = false) never appear.
        let busy = self.pending.is_some();
        let mut skills = Vec::new();
        for (_uid, id) in self.world.field_instances(i as i32) {
            if !id.starts_with("skill:") || !self.rules.has_play(&id) {
                continue;
            }
            let m = NetMessage {
                act: "skill".into(),
                card: id.clone(),
                ..Default::default()
            };
            let reason = cant_act(cx, i, &m, busy);
            // `skill:<owner>:<name>` -- the owner is the persona or group the
            // skill came from (granted copies keep the original owner).
            let source = id
                .strip_prefix("skill:")
                .and_then(|s| s.split(':').next())
                .unwrap_or_default()
                .to_string();
            skills.push(SkillAction {
                id: id.clone(),
                source,
                title: Msg::new("ask.cardOption").card("card", &id),
                text: Msg::new("ask.cardOption").card("card", &id),
                enabled: reason.is_none(),
                reason: reason.unwrap_or_default(),
            });
        }
        ViewExtra {
            ai_answer,
            playable,
            ai_playable,
            estimated_cost,
            skills,
        }
    }

    /// A throwaway policy context: the world is a clone and no answers are
    /// installed, so a policy's RNG draws do not persist into the match.
    /// `bot-core::policy` decides on one of these.
    pub fn bot_cx(&self) -> PlayCtx<'_> {
        self.view_cx()
    }

    /// The context a frame build reads through (`view_extras`, hand notes,
    /// quotes): a throwaway world clone, no answers installed. One per
    /// `views()` call serves every seat in it.
    pub fn view_cx(&self) -> PlayCtx<'_> {
        PlayCtx::new(self.world.clone(), &self.data, &*self.rules, &[])
    }

    // ------------------------------------------------------- simulation fork

    /// Cheap in-memory fork of the whole match -- the simulation's unit of
    /// work (`docs/BOT.md` §3.2 / B4). A `World` clone is refcount bumps plus
    /// the players / piles / board (~6 µs mid-game), versus the ~10 ms a
    /// save-JSON -> restore round trip cost. The provider is **not** carried
    /// over: a fork is policy-free until [`Match::set_provider`] installs one.
    pub fn fork(&self) -> Self {
        Self {
            data: self.data.clone(),
            rules: self.rules.clone(),
            mode: self.mode,
            world: self.world.clone(),
            pending: self.pending.clone(),
            live_rng: self.live_rng.clone(),
            wait: self.wait,
            order_ready: self.order_ready.clone(),
            bonus_time: self.bonus_time.clone(),
            base_time: self.base_time.clone(),
            timed_out: self.timed_out,
            timeout_grace: self.timeout_grace,
            vote: self.vote.clone(),
            vote_seq: self.vote_seq,
            vote_cooldown: self.vote_cooldown,
            deferred: self.deferred.clone(),
            seq: self.seq,
            clock_hold: self.clock_hold.clone(),
            simulation: self.simulation,
            presentation_away: self.presentation_away.clone(),
            changed: self.changed,
            provider: None,
            flushing_deferred: false,
            prompt_log: Vec::new(),
        }
    }

    /// Set runtime-only simulation mode. Simulation forks have no live human
    /// presentation to ACK, so their clock must not wait ten seconds per commit.
    /// Online matches never call this and retain the normal hold behavior.
    pub fn set_simulation_mode(&mut self, simulation: bool) {
        self.simulation = simulation;
        if simulation {
            self.clock_hold = None;
        }
    }

    /// Install a simulation answer provider (`docs/BOT.md` §3.2). Every
    /// [`PlayCtx::ask`] whose replay-log entry is missing calls it instead of
    /// halting, so a routine runs once per simulation. Returns the previous
    /// provider, if any. Never installed on a live match.
    pub fn set_provider(
        &mut self,
        p: Option<Box<dyn AnswerProvider>>,
    ) -> Option<Box<dyn AnswerProvider>> {
        std::mem::replace(&mut self.provider, p)
    }

    /// The shared game data a fork's caller already holds (cheap clone).
    pub fn data(&self) -> Arc<GameData> {
        self.data.clone()
    }

    /// The card rules a fork's caller already holds (cheap clone).
    pub fn rules(&self) -> Arc<dyn CardRules> {
        self.rules.clone()
    }

    // ---------------------------------------------------------------- running routines

    /// Run `f` directly on the world (no prompts possible). Only valid with no
    /// routine pending.
    fn direct<R>(&mut self, f: impl FnOnce(&mut PlayCtx) -> R) -> R {
        debug_assert!(
            self.pending.is_none(),
            "direct world mutation while a routine is pending"
        );
        let (data, rules) = (self.data.clone(), self.rules.clone());
        let mut cx = PlayCtx::new(self.world.clone(), &data, &*rules, &[]);
        let r = f(&mut cx);
        self.world = cx.into_world();
        // Nothing is pending after a direct write, so the reveal overlay it
        // produced is over -- and with it any look hold (nothing will file).
        self.world.reveals.clear();
        self.world
            .look_hold
            .iter_mut()
            .for_each(|held| *held = false);
        self.changed = true;
        self.seq += 1;
        self.arm_clock();
        r
    }

    fn start(&mut self, r: Routine) {
        // Bumped **before** the snapshot so a replay from it re-reads the same
        // activation identity instead of allocating a new one.
        self.world.turn.activation_ordinal += 1;
        let snapshot = self.world.clone();
        // A start outside the deferred pump is the outermost routine: only it
        // ends the public reveal overlay.
        let outermost = !self.flushing_deferred;
        self.execute(r, snapshot, vec![], outermost);
    }

    fn execute(
        &mut self,
        routine: Routine,
        snapshot: World,
        answers: Vec<Answered>,
        outermost: bool,
    ) {
        let (data, rules) = (self.data.clone(), self.rules.clone());
        // Simulation mode: answer inline through the installed provider
        // (`docs/BOT.md` §3.2). With none installed this is the halt/replay
        // path, unchanged.
        let mut prov = self.provider.take();
        let (res, delay, mut w) = {
            let cx = PlayCtx::new(snapshot.clone(), &data, &*rules, &answers);
            let mut cx = match prov.as_mut() {
                Some(p) => cx.with_provider(&mut **p),
                None => cx,
            };
            let mut res = run(&mut cx, &routine);
            // A work-stack suspension that escaped the routine has no pump
            // above it; drain it here, in the same context, or the queued
            // work (and the parked chain it points into) is dropped with
            // `cx`. An ask reached by the drain becomes the routine's halt --
            // the answer replay rebuilds the walk, as for every other prompt.
            // `drain_work` re-pushes a suspended item and keeps pumping, so it
            // returns only on completion or a real halt: nothing suspended
            // leaves this block.
            if res.as_ref().err().is_some_and(|h| h.is_suspended()) {
                res = cx.drain_work();
            }
            let delay = cx.take_delay();
            (res, delay, cx.into_world())
        };
        self.provider = prov;
        self.changed = true;
        self.seq += 1;
        // The anim hold is armed at the end of each arm below, once the new
        // world and any pending prompt / vote are in place: it has to see the
        // *new* participants, and a prompt can be raised before the first turn
        // (`turn` = -1). The hold release path (`anim_done` / cap) never comes
        // through here, so it cannot re-arm itself.
        match res {
            Ok(()) | Err(Halt(HaltKind::Ended)) => {
                let signals = std::mem::take(&mut w.signals);
                // Once-per-flash (ABI v55): a prompt's re-run starts from a
                // snapshot and would drop the pre-prompt pass's flash events.
                // `FlashState::saved` carries every flash already posted;
                // re-insert any missing from the tail (renumbered) so a flash
                // shown before the prompt remains shown and is not replayed.
                if !answers.is_empty() {
                    let saved = w.flash.lock().saved.clone();
                    for e in saved {
                        if e.r#type != "flash" {
                            continue;
                        }
                        let dup = w.recent.iter().any(|x| {
                            x.r#type == "flash" && x.msg.key() == e.msg.key() && x.card == e.card
                        });
                        if !dup {
                            let mut e = e;
                            e.id = w.next_event;
                            w.next_event += 1;
                            w.recent.push_back(e);
                        }
                    }
                }
                if outermost {
                    w.reveals.clear();
                    // A look's hold only has to survive until its own play
                    // files the card; a look from a hook or a skill press has
                    // no filing of its own, so the routine end releases it.
                    w.look_hold.iter_mut().for_each(|held| *held = false);
                }
                self.world = w;
                self.pending = None;
                self.wait = delay.min(MAX_WAIT);
                self.arm_clock();
                for s in signals {
                    match s {
                        Signal::StartTimer(i, refill, base_refill) => {
                            // `prop::{BASE,BONUS}_TIME_SET` on a board-owned
                            // instance (元祖！邦多利酱) replace the hooked defaults.
                            let set = |key: &str| {
                                self.world
                                    .st
                                    .board_field
                                    .iter()
                                    .filter(|f| f.tile < 0)
                                    .filter_map(|f| f.props.get(key).copied())
                                    .filter(|&v| v > 0)
                                    .map(|v| (v - 1) as f32)
                                    .reduce(f32::min)
                            };
                            self.bonus_time[i] = set(crate::state::prop::BONUS_TIME_SET)
                                .unwrap_or_else(|| {
                                    (self.bonus_time[i] + refill).min(self.world.clock.bonus_max())
                                });
                            // `baseTimeRefillSet` swaps the hooked refill only.
                            let base_refill = set(crate::state::prop::BASE_TIME_REFILL_SET)
                                .unwrap_or(base_refill);
                            if self.world.legacy_clock {
                                // Pre-settings: 恢复时间 is *set* to the hooked
                                // value, not refilled into. Matches every
                                // recording written before `MatchSetup::clock`.
                                self.base_time[i] =
                                    set(crate::state::prop::BASE_TIME_SET).unwrap_or(base_refill);
                            } else {
                                // Refill + cap-lift: `settings.base_time.max(base_refill)`
                                // lets a hook that grants a larger refill (e.g.
                                // TEST:clockHook doubles 15 → 30) still show up as
                                // base 30, while the default path caps back at the
                                // configured initial pool.
                                self.base_time[i] = set(crate::state::prop::BASE_TIME_SET)
                                    .unwrap_or_else(|| {
                                        (self.base_time[i] + base_refill)
                                            .min(self.world.clock.base_time.max(base_refill))
                                    });
                            }
                        }
                        Signal::TurnBegan => {
                            self.timed_out = false;
                            self.timeout_grace = 0.0;
                        }
                    }
                }
                // STACK-01: `flush_deferred` is the only drain. `execute` called
                // from inside it (Deferred::Leave → start(Act)) must not
                // re-enter the drain -- that was the second unbounded
                // host-stack shape (`flush_deferred → start → execute` → ...).
                if !self.flushing_deferred {
                    self.flush_deferred();
                }
            }
            Err(Halt(HaltKind::Ask(ask))) => {
                w.signals.clear();
                self.world = w;
                self.pending = Some(Pending {
                    routine,
                    snapshot,
                    answers,
                    live: Live::new(*ask),
                    outermost,
                });
                self.arm_clock();
            }
            // STACK-01 fallback only: the pump above swallows suspensions, so
            // this arm is a guard against one escaping it. The work stack does
            // not survive `into_world` and a fresh context's is empty, so
            // there is nothing left to drain -- commit what the routine wrote
            // rather than aborting the match (`changed` / `seq` are already
            // bumped above).
            Err(Halt(HaltKind::Suspended)) => {
                // The routine is over, so its overlay and its look holds are
                // too (same rule as the `Ended` arm above).
                w.reveals.clear();
                w.look_hold.iter_mut().for_each(|held| *held = false);
                self.world = w;
                self.pending = None;
                self.arm_clock();
                if !self.flushing_deferred {
                    self.flush_deferred();
                }
            }
        }
    }

    fn complete_prompt(&mut self) {
        let Some(p) = self.pending.take() else { return };
        let fallback = p.live.ask.view.fallback;
        let a = Answered {
            answers: p
                .live
                .answers
                .iter()
                .map(|&x| if x < 0 { fallback } else { x })
                .collect(),
            picked: p.live.picked,
            bid: p.live.bid,
            bidder: p.live.bidder,
        };
        self.prompt_log.push(a.clone());
        let mut answers = p.answers;
        answers.push(a);
        self.execute(p.routine, p.snapshot, answers, p.outermost);
    }

    /// Every [`Answered`] committed so far, in order (`docs/BOT.md` §3.2's
    /// equivalence gate). Drains the log; a simulation replays these through
    /// an [`AnswerProvider`] and must reproduce the same checkpoints.
    #[doc(hidden)]
    pub fn take_prompt_log(&mut self) -> Vec<Answered> {
        std::mem::take(&mut self.prompt_log)
    }

    /// Host-side log line; deferred while a routine is pending.
    fn host_log(&mut self, kind: &str, player_id: i32, text: Msg) {
        if self.pending.is_some() {
            self.deferred
                .push(Deferred::Log(kind.into(), player_id, text));
        } else {
            self.direct(|cx| {
                cx.w.log(kind, player_id, text);
            });
        }
    }

    fn flush_deferred(&mut self) {
        // STACK-01: iterative drain. `start` → `execute` must not re-enter
        // this loop (Leave → Act → Leave → … used to recurse).
        if self.flushing_deferred {
            return;
        }
        self.flushing_deferred = true;
        while self.pending.is_none() && !self.deferred.is_empty() {
            match self.deferred.remove(0) {
                Deferred::Log(k, s, t) => self.host_log(&k, s, t),
                Deferred::Left(i, can_return) => self.apply_left(i, can_return),
                Deferred::Back(i) => self.apply_back(i),
                Deferred::Leave(i) => {
                    if self.world.st.phase == "play" && !self.world.out(i) {
                        self.start(Routine::Act(i, Box::new(NetMessage::act("leave"))));
                    }
                }
                Deferred::Finish(reason) => self.direct(|cx| cx.finish(&reason, None)),
            }
        }
        self.flushing_deferred = false;
    }

    /// Is this seat driven without a human waiting on it -- a bot, a
    /// machine-held human (`ai`) or one on its way out?
    ///
    /// Nobody here answers through the engine any more (`docs/BOT-DRIVE.md`):
    /// this only marks who must be kept out of the **human-facing** clock
    /// bookkeeping (the table-wide prompt countdown, the auction extension)
    /// and who owes no presentation ack. Votes are different; see
    /// [`Self::auto_vote`].
    fn auto_player(&self, player_id: usize) -> bool {
        let p = &self.world.st.players[player_id];
        p.ai || p.bot
            || self
                .deferred
                .iter()
                .any(|d| matches!(d, Deferred::Leave(s) | Deferred::Left(s, _) if *s == player_id))
    }

    /// Is this seat's **vote** cast by the machine?
    ///
    /// Every bot seat -- standard, chaos, and **advanced** -- votes via the
    /// engine (user ruling 2026-10-09: "have the engine vote for advanced bot
    /// seats"). An advanced bot's play-phase decisions belong to the external
    /// driver, but the drivers have no vote path and a solo vote never
    /// expires, so the engine casts the seat's vote with the standard policy
    /// (yes) exactly as it always has for `ai` seats. A human under 托管 is
    /// likewise machine-answered, as today; an active human votes for
    /// themselves.
    fn auto_vote(&self, player_id: usize) -> bool {
        let p = &self.world.st.players[player_id];
        p.ai || p.bot
            || self
                .deferred
                .iter()
                .any(|d| matches!(d, Deferred::Leave(s) | Deferred::Left(s, _) if *s == player_id))
    }

    // ---------------------------------------------------------------- clock

    /// The last presentation stream for `member` closed. Mark the member away
    /// so later commits do not wait another cap, and remove only that member
    /// from the current hold. `match_id = 0` accepts a stream that never got a
    /// first frame; an older match id is accepted, while a future match id is
    /// a no-op. Returns whether the saved state changed.
    pub fn presentation_lost(&mut self, member: i32, match_id: i32) -> bool {
        if match_id != 0 && self.world.st.match_id < match_id {
            return false;
        }
        if self.player_index(member).is_none() {
            return false;
        }
        let mut changed = false;
        if !self.presentation_away.contains(&member) {
            self.presentation_away.push(member);
            changed = true;
        }
        if let Some(hold) = &mut self.clock_hold {
            let before = hold.members.len();
            hold.members.retain(|m| *m != member);
            if hold.members.len() != before {
                changed = true;
                if hold.members.is_empty() {
                    self.clock_hold = None;
                }
            }
        }
        if self.world.st.phase == "order" && self.order_settled() && self.wait > ORDER_SETTLE {
            self.wait = ORDER_SETTLE;
            changed = true;
        }
        if changed {
            self.changed = true;
            self.seq += 1;
        }
        changed
    }

    /// Feed an animation-done ack from seat `member` for state version `seq`.
    ///
    /// A matching ack (or one naming a newer seq -- the client is already
    /// current) clears that seat from the hold; the hold releases (and the
    /// clock starts consuming) once every held seat has acked. A stale ack
    /// (`seq` older than the hold) or one from a seat not held is ignored and
    /// returns `false`. Recorded as [`crate::record::Input::AnimDone`] so
    /// replays reproduce the pause.
    pub fn anim_done(&mut self, member: i32, seq: i32) -> bool {
        let Some(hold) = &mut self.clock_hold else {
            return false;
        };
        if seq < hold.seq {
            return false;
        }
        let before = hold.members.len();
        hold.members.retain(|m| *m != member);
        if hold.members.len() == before {
            return false;
        }
        if hold.members.is_empty() {
            self.clock_hold = None;
            self.changed = true;
            self.seq += 1;
        }
        true
    }

    /// True while the clock is held for an anim ack (published as
    /// [`MatchState::clock_paused`]).
    pub fn clock_paused(&self) -> bool {
        !self.clock_running()
    }

    /// Close (or open) the clock gate after a game commit. The **only** place
    /// that closes it; [`Self::anim_done`] and the tick cap are the only
    /// openers.
    ///
    /// Every live **human** seat in play waits on the just-bumped commit, not
    /// only the actor or pending prompt / vote participants. Bots have no
    /// client to ack, and Solo never holds. The hold is keyed to the current
    /// [`Self::seq`] so a stale ack is ignored. Not called from
    /// [`Self::anim_done`] -- a hold release must not re-arm itself.
    ///
    /// A prompt can be raised before the first turn (`turn` is -1), so this
    /// cannot key on the turn seat alone; it arms once the new world (and
    /// pending prompt / vote) is in place.
    fn arm_clock(&mut self) {
        if self.simulation || self.mode == MatchMode::Solo {
            self.clock_hold = None;
            return;
        }
        let st = &self.world.st;
        if st.phase != "play" {
            self.clock_hold = None;
            return;
        }
        // Every live human client presents the same commit, even when it is
        // not the actor or a prompted voter. Bots and departed seats have no
        // client to ack and must not hold the table.
        let members: Vec<i32> = st
            .players
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                !p.out() && !self.presentation_away.contains(&p.member) && !self.auto_player(*i)
            })
            .map(|(_, p)| p.member)
            .collect();
        if members.is_empty() {
            self.clock_hold = None;
        } else {
            self.clock_hold = Some(ClockHold {
                // Room member ids (what the ack route sends), not seat indexes.
                members,
                seq: self.seq,
                elapsed: 0.0,
            });
        }
    }

    /// Feed a "this seat has the rolled order on screen" ack from room
    /// `member`. The order phase ends as soon as every seat with a client has
    /// acked; [`ORDER_WAIT`] stays the cap for a seat that never does.
    /// Recorded as [`crate::record::Input::OrderReady`] so a replay reproduces
    /// the shortened phase. Returns whether the ack registered (a repeat, a
    /// non-seat member, or a phase past the roll returns `false`).
    pub fn order_ready(&mut self, member: i32) -> bool {
        if self.world.st.phase != "order" {
            return false;
        }
        let Some(seat) = self
            .world
            .st
            .players
            .iter()
            .position(|p| p.member == member)
        else {
            return false;
        };
        if std::mem::replace(&mut self.order_ready[seat], true) {
            return false;
        }
        if self.order_settled() {
            // Leave the settled faces up for a beat, but never push the phase
            // past the cap the rows already counted down from.
            self.wait = self.wait.min(ORDER_SETTLE);
        }
        true
    }

    /// Every seat that owes an ack has one. A machine-answered seat (bot,
    /// taken-over human, one deferred out for good) never presents anything
    /// and must not hold the table.
    fn order_settled(&self) -> bool {
        self.world.st.players.iter().enumerate().all(|(i, p)| {
            self.order_ready[i]
                || p.bot
                || self.presentation_away.contains(&p.member)
                || self.auto_player(i)
        })
    }

    /// Leave the order roll: 正规 walks the ban backwards, 娱乐 opens the pick.
    fn end_order(&mut self) {
        let ranked = self.mode == MatchMode::Ranked;
        self.direct(|cx| {
            if ranked {
                cx.begin_ban()
            } else {
                cx.begin_pick()
            }
        });
        self.wait = CHOICE_WAIT;
    }

    /// Advance the match by `dt` seconds (`Tick`).
    pub fn tick(&mut self, dt: f32) {
        let _tg = rtimer::guard(&rtimer::TICK_NS);
        let phase = self.world.st.phase.clone();
        if phase.is_empty() || phase == "ended" {
            return;
        }
        if phase == "play" {
            // Advance the hold budget before the clock/wait gate. A still-held
            // presentation consumes no automatic progression, prompt pool, or
            // vote window; a cap release continues through this same tick.
            if self.clock_hold.as_mut().is_some_and(|h| h.advance(dt)) {
                self.clock_hold = None;
                self.changed = true;
                self.seq += 1;
            }
            if self.clock_hold.is_some() {
                return;
            }
        }
        if self.wait > 0.0 {
            self.wait -= dt;
        }
        match phase.as_str() {
            "order" => {
                self.world.st.time_left = self.wait.max(0.0);
                if self.wait <= 0.0 {
                    self.end_order();
                }
            }
            "ban" | "pick" | "deck" => self.tick_choice(dt),
            "play" => {
                self.tick_vote(dt);
                if self.world.st.phase == "play" {
                    self.tick_play(dt);
                }
            }
            _ => {}
        }
    }

    /// `TickChoice` -- ban/pick/deck time-outs and bot choices.
    fn tick_choice(&mut self, dt: f32) {
        // A solo match never expires a choice: nobody is waiting on the local
        // player, so there is nothing a timeout is protecting. Bots still act
        // on their own `wait` schedule below.
        let solo = self.mode == MatchMode::Solo;
        if !solo {
            self.world.st.time_left -= dt;
        }
        if self.world.st.phase == "deck" {
            if solo || self.world.st.time_left <= 0.0 {
                let round_up = self
                    .world
                    .st
                    .players
                    .iter()
                    .any(|p| !p.deck_ready && (!solo || p.auto_setup()));
                if round_up {
                    self.direct(|cx| {
                        for i in 0..cx.w.player_count() {
                            let p = &cx.w.st.players[i];
                            // Only machine seats are rounded up in solo -- the
                            // human is waited for, however long that takes.
                            if !p.deck_ready && (!solo || p.auto_setup()) {
                                cx.submit_deck(i, None);
                            }
                        }
                    });
                }
                if !solo || self.world.st.players.iter().all(|s| s.deck_ready) {
                    self.begin_play();
                }
            }
            return;
        }
        let Some(cur) = self.world.st.current() else {
            return;
        };
        // Setup is engine-side for every bot, Advanced included (B5): the
        // server only holds the seat during play.
        let due = if cur.auto_setup() {
            self.wait <= 0.0
        } else {
            !solo && self.world.st.time_left <= 0.0
        };
        if !due {
            return;
        }
        let turn = self.world.st.turn as usize;
        if self.world.st.phase == "ban" {
            self.direct(|cx| {
                // Standard: 50% a random persona, else no ban. Chaos always
                // bans something if anything is left. A human seat (time-out)
                // never bans.
                let chaos = cx.is_chaos(turn);
                let pick = if cx.w.st.players[turn].auto_setup() && (chaos || cx.w.rng.chance(0.5))
                {
                    cx.random_persona(false)
                } else {
                    String::new()
                };
                cx.do_ban(turn, &pick);
            });
        } else {
            // A seat's last click on the pick screen wins the timeout while
            // that persona is still free; an empty / stale intent falls back
            // to a random free one (the pre-timeout behaviour). Bots never
            // set an intent, so they keep the random path.
            let intent = self.world.hidden[turn].pick_intent.clone();
            self.direct(|cx| {
                let c = if !intent.is_empty() && cx.pickable(&intent) {
                    intent
                } else {
                    cx.random_persona(true)
                };
                cx.do_pick(turn, &c);
            });
        }
        self.after_choice();
    }

    fn after_choice(&mut self) {
        self.wait = CHOICE_WAIT;
        if self.world.st.phase == "deck" && self.world.st.players.iter().all(|s| s.deck_ready) {
            self.begin_play();
        }
    }

    fn begin_play(&mut self) {
        self.direct(|cx| cx.begin_play());
        self.start(Routine::Opening);
    }

    /// `TickPlay`
    fn tick_play(&mut self, dt: f32) {
        if self.pending.is_some() {
            self.tick_live(dt);
            return;
        }
        if self.world.next_turn_pending {
            if self.wait <= 0.0 {
                self.start(Routine::NextTurn);
            }
            return;
        }
        if let Some(deeds) = self.world.leftovers.front().cloned() {
            self.direct(|cx| {
                cx.w.leftovers.pop_front();
            });
            self.start(Routine::Leftovers(deeds));
            return;
        }
        let st = &self.world.st;
        let Some(cur) = st.current() else { return };
        let turn = st.turn as usize;
        if cur.out() {
            self.direct(|cx| cx.w.next_turn_pending = true);
            return;
        }
        if st.roller >= 0 && self.world.out(st.roller as usize) {
            // Reassign the roll to the seat now at the plate. Not through
            // `direct`: that would re-arm the clock hold on a tick. It is a
            // visible field (`MatchState::roller`), so it still owes the frame
            // identity its bump -- see the note on `seq`.
            self.world.st.roller = turn as i32;
            self.changed = true;
            self.seq += 1;
        }
        if self.wait > 0.0 {
            return;
        }
        // 开始 holds for a beat before 运营 opens -- the stage swap needs the
        // time to read, exactly as 结束 holds after the walk. `turn_start` parked
        // the turn here; this lifts it into 运营 once that beat is over.
        //
        // Through `direct`, not a bare write: `changed`/`seq` only move there
        // and in `execute`, so a raw assignment leaves `take_changed()` false
        // and the client keeps rendering 开始 for the whole turn.
        if self.world.st.step == stage::START {
            self.direct(|cx| cx.w.st.step = stage::OPS);
            self.wait = 1.2;
            return;
        }
        let st = &self.world.st;
        let actor = if st.step == stage::OPS && !st.skip_move && st.roller >= 0 {
            st.roller as usize
        } else {
            turn
        };
        // A bot or a taken-over (timed-out / gone) human is driven by its own
        // client (`docs/BOT-DRIVE.md`): the engine only runs the clock under a
        // human and stays out of the way, so there is no routine to start --
        // the driver's `act` opens the next one.
        if st.players[actor].ai || st.players[actor].bot {
            return;
        }
        {
            // A solo match has nobody waiting on the local player: the turn
            // clock exists to keep a *networked* table moving, so here it never
            // expires and nothing takes a human's turn over.
            if self.mode == MatchMode::Solo {
                return;
            }
            if !self.timed_out {
                // Still held (anim ack pending, cap not yet reached): do not
                // consume base/bonus.
                if !self.clock_running() {
                    return;
                }
                // Drain order is **bonus first, then base** (`docs/SERVER.md`
                // §Turn clock). Legacy matches keep the old base-first order so
                // a pre-settings recording's countdowns remain identical.
                if self.world.legacy_clock {
                    if self.base_time[turn] > 0.0 {
                        self.base_time[turn] = (self.base_time[turn] - dt).max(0.0);
                    } else {
                        self.bonus_time[turn] = (self.bonus_time[turn] - dt).max(0.0);
                    }
                } else if self.bonus_time[turn] > 0.0 {
                    self.bonus_time[turn] = (self.bonus_time[turn] - dt).max(0.0);
                } else {
                    self.base_time[turn] = (self.base_time[turn] - dt).max(0.0);
                }
                if self.base_time[turn] + self.bonus_time[turn] > 0.0 {
                    self.timeout_grace = 0.0;
                    return;
                }
                self.timeout_grace += dt;
                if self.timeout_grace < TURN_TIMEOUT_GRACE {
                    return;
                }
                self.timed_out = true;
                self.host_log(
                    "text",
                    turn as i32,
                    Msg::new("log.timeout").player_id("who", turn),
                );
            }
        }
    }

    /// `TickAsk` / `TickAuction` -- bots answer after a short delay; time-outs
    /// fall back to the default answer.
    ///
    /// Under the post-settings clock an ordinary prompt (`use_pool`) draws on
    /// each pending **human** seat's own pool (bonus then base). `Live::time_left`
    /// remains the soft window bots schedule against and the all-bot fallback
    /// deadline; a human is no longer force-completed just because that window
    /// closed if their pool still has time. Bankruptcy leftover auctions
    /// (`use_pool = false`) and every pre-settings (`legacy_clock`) prompt keep
    /// the old fixed-window behaviour.
    ///
    /// The engine answers nothing itself any more (`docs/BOT-DRIVE.md`): a bot
    /// and a taken-over human alike answer through their driver, and this only
    /// runs the clock under them so a seat's own server never waits on it
    /// forever. A driver that stops answering can therefore only ever stall
    /// its own seat -- once a seat's window is spent the prompt's precomputed
    /// answer is applied for it.
    ///
    /// Under the post-settings clock an ordinary prompt (`use_pool`) draws on
    /// each pending seat's own pool (bonus then base). `Live::time_left`
    /// remains the prompt's own soft window and the all-seat fallback
    /// deadline. Bankruptcy leftover auctions (`use_pool = false`) and every
    /// pre-settings (`legacy_clock`) prompt keep the old fixed-window
    /// behaviour.
    // Indexing by prompt player walks several parallel vectors at once.
    #[allow(clippy::needless_range_loop)]
    fn tick_live(&mut self, dt: f32) {
        let players: Vec<usize> = match &self.pending {
            Some(p) => p
                .live
                .ask
                .view
                .players
                .iter()
                .map(|&s| s as usize)
                .collect(),
            None => return,
        };
        let solo = self.mode == MatchMode::Solo;
        let uses_pool = self
            .pending
            .as_ref()
            .is_some_and(|p| self.prompt_uses_pool(&p.live));
        // Solo never drains a pool (nobody is waiting on the local player), so
        // there the soft window alone paces the prompt.
        let pool_clock = uses_pool && !solo;
        // A machine seat answers in milliseconds, so its prompt countdown must
        // not eat its clock: it neither drains its pool here nor holds the
        // table open below (`grant_auction_extend` skips it the same way). A
        // driver that stalls is still covered -- such a seat is force-defaulted
        // onto the prefill once the prompt's own soft window runs out.
        let auto: Vec<bool> = players.iter().map(|&s| self.auto_player(s)).collect();
        // Anim-ack hold per pending seat. A held seat loses no time to the
        // presentation it is waiting for.
        let held: Vec<bool> = players
            .iter()
            .map(|&s| !self.clock_running_for(s))
            .collect();
        // Prompt pool drain (post-settings ordinary prompts only). Each
        // pending seat spends its own pool; the anim-ack hold pauses
        // consumption for the held seat so presentation never costs clock.
        if pool_clock {
            let pending: Vec<bool> = self
                .pending
                .as_ref()
                .map(|p| (0..players.len()).map(|k| p.live.answers[k] < 0).collect())
                .unwrap_or_default();
            for k in 0..players.len() {
                if pending[k] && !auto[k] && !held[k] {
                    self.drain_pool(players[k], dt);
                }
            }
        }
        // Snapshot every prompted seat's pool total *before* the `live` borrow
        // so the force-default pass below can read them without fighting it.
        let pool: Vec<f32> = if pool_clock {
            players.iter().map(|&s| self.pool_total(s)).collect()
        } else {
            Vec::new()
        };
        let p = self.pending.as_mut().expect("checked above");
        let l = &mut p.live;
        // The prompt's own soft window is shared by every pending seat (and is
        // the real deadline for dedicated-window prompts: the opening mulligan,
        // the bankruptcy leftover auction, legacy-clock prompts). It freezes
        // while any held seat is still animating the commit that raised it --
        // including one raised before the first turn, when there is no turn
        // clock to speak of.
        let anim_held = held.iter().any(|&h| h);
        if !anim_held {
            l.time_left -= dt;
        }
        let before = (l.answers.clone(), l.bid);
        // A solo match never forces a *local* player's answer -- nobody is
        // waiting on them. The countdown still runs, because the prompt's
        // remaining seats and the walk-away fallback run on it. The mode is
        // the predicate, not the seat count: an online room with one human
        // still owes its table an answer.
        let hold = solo && (0..players.len()).any(|k| l.answers[k] < 0);
        // Force-default a pending seat whose pool is exhausted past the grace
        // window -- or a machine seat whose driver let the soft window run out
        // (it spends no pool, so nothing else would ever force it). Shared by
        // the auction and ordinary-prompt branches.
        let force_exhausted = |l: &mut Live| {
            if !pool_clock || hold {
                return;
            }
            for k in 0..players.len() {
                if l.answers[k] >= 0 {
                    continue;
                }
                if pool[k] <= -REMOTE_GRACE || (auto[k] && l.time_left <= 0.0) {
                    if matches!(l.kind(), "pick" | "mortgage") {
                        l.picked = l.ask.ai_picked[k].clone();
                        l.answers[k] = 0;
                    } else if l.kind() == "auction" {
                        l.answers[k] = 1; // pass
                    } else {
                        l.answers[k] = l.ask.view.fallback;
                    }
                }
            }
        };
        // Human seats whose window is spent but that are not yet forceable
        // (inside the grace band) still hold the prompt open. A machine seat
        // never does: it has no pool to spend.
        let pooling = |l: &Live| {
            pool_clock
                && (0..players.len()).any(|k| {
                    !auto[k]
                        && l.answers[k] < 0
                        && pool.get(k).copied().unwrap_or(0.0) > -REMOTE_GRACE
                })
        };
        let done = if l.kind() == "auction" {
            force_exhausted(l);
            let open = (0..players.len())
                .filter(|&k| l.answers[k] < 0 && l.bidder != players[k] as i32)
                .count();
            if uses_pool {
                open == 0 || (!pooling(l) && l.time_left <= 0.0 && !hold)
            } else {
                open == 0 || (l.time_left <= 0.0 && !hold)
            }
        } else {
            let picks = matches!(l.kind(), "pick" | "mortgage");
            let fallback = l.ask.view.fallback;
            if l.kind() == "mulligan" {
                // 初始重抽 is a hard barrier (rulebook 时点流程 step 6 before
                // 7/8): the game does not advance until every seat has an
                // answer, and the prompt's own window decides only for a seat
                // that never answers (keep -- the fallback). It is *not*, in
                // particular, cut short by the 恢复时间 pool (`use_pool` is
                // off), which is what used to end it after ~16 s while a
                // human was still deciding. Solo holds for its local player
                // like every other prompt.
                //
                // The window is still needed: an open tab keeps the seat's
                // presence alive, so a player who walks away is never taken
                // over and would otherwise wedge the whole table in the
                // opening forever.
                if l.answers.iter().all(|&a| a >= 0) {
                    true
                } else if hold || l.time_left > 0.0 {
                    false
                } else {
                    for k in 0..players.len() {
                        if l.answers[k] < 0 {
                            l.answers[k] = fallback;
                        }
                    }
                    true
                }
            } else if uses_pool {
                force_exhausted(l);
                if l.answers.iter().all(|&a| a >= 0) {
                    true
                } else if hold || pooling(l) {
                    // The local player is held, or a seat still has pool to
                    // spend on its decision.
                    false
                } else if l.time_left > 0.0 {
                    false
                } else {
                    for k in 0..players.len() {
                        if l.answers[k] < 0 {
                            if picks {
                                l.picked = l.ask.ai_picked[k].clone();
                                l.answers[k] = 0;
                            } else {
                                l.answers[k] = fallback;
                            }
                        }
                    }
                    true
                }
            } else {
                // Keep waiting while time is left, plus a short grace for remote humans.
                if l.answers.iter().all(|&a| a >= 0) {
                    true
                } else if hold || l.time_left > 0.0 || (l.time_left > -REMOTE_GRACE && !solo) {
                    false
                } else {
                    for k in 0..players.len() {
                        if l.answers[k] < 0 {
                            if picks {
                                l.picked = l.ask.ai_picked[k].clone();
                                l.answers[k] = 0;
                            } else {
                                l.answers[k] = fallback;
                            }
                        }
                    }
                    true
                }
            }
        };
        if (l.answers.clone(), l.bid) != before {
            self.changed = true;
            self.seq += 1;
        }
        if done {
            self.complete_prompt();
        }
    }

    // ---------------------------------------------------------------- input

    /// A player command (`Act`). `Err` carries the message shown to the player.
    pub fn act(&mut self, member: i32, m: &NetMessage) -> Result<(), Msg> {
        let _tg = rtimer::guard(&rtimer::ACT_NS);
        let i = self
            .player_index(member)
            .ok_or_else(|| Msg::new("err.not_in_match"))?;
        let s = &self.world.st.players[i];
        let human = !s.ai && !s.bot;
        if s.out() && m.act != "leave" {
            return Err(Msg::new(if s.bankrupt {
                "err.spectating"
            } else {
                "err.left_match"
            }));
        }
        let phase = self.world.st.phase.clone();
        let busy = self.pending.is_some();
        match m.act.as_str() {
            "ban" => {
                if phase != "ban" || self.world.st.turn != i as i32 {
                    return Err(Msg::new("err.not_your_ban"));
                }
                let c = m.persona.clone();
                if !c.is_empty() && !self.with_cx(|cx| cx.bannable(&c)) {
                    return Err(Msg::new("err.cannot_ban"));
                }
                self.direct(|cx| cx.do_ban(i, &c));
                self.after_choice();
            }
            "pick" => {
                if phase != "pick" || self.world.st.turn != i as i32 {
                    return Err(Msg::new("err.not_your_pick"));
                }
                let c = m.persona.clone();
                if !self.with_cx(|cx| cx.pickable(&c)) {
                    return Err(Msg::new("err.chara_taken"));
                }
                self.direct(|cx| cx.do_pick(i, &c));
                self.after_choice();
            }
            // Private pick-screen click: recorded (so a timeout in a replay
            // resolves the same way) but never broadcast. Legal any time
            // during the pick phase for a seat that has not picked yet -- the
            // player may mark a favourite while waiting. Does not advance the
            // turn or touch `time_left`.
            "preselect" => {
                if phase != "pick" || !self.world.st.players[i].persona.is_empty() {
                    return Err(Msg::new("err.no_preselect_now"));
                }
                let c = m.persona.clone();
                if c.is_empty() {
                    return Ok(());
                }
                if !self.with_cx(|cx| cx.pickable(&c)) {
                    return Err(Msg::new("err.chara_taken"));
                }
                self.world.hidden[i].pick_intent = c;
            }
            "deck" => {
                if phase != "deck" || self.world.st.players[i].deck_ready {
                    return Err(Msg::new("err.no_deck_now"));
                }
                let ok = self
                    .data
                    .persona(&self.world.st.players[i].persona)
                    .is_some_and(|c| crate::deck::is_complete(&self.data, c, &m.cards));
                if !ok {
                    return Err(Msg::new("err.deck_invalid"));
                }
                let cards = m.cards.clone();
                self.direct(|cx| cx.submit_deck(i, Some(&cards)));
                if self.world.st.players.iter().all(|s| s.deck_ready) {
                    self.begin_play();
                }
            }
            "answer" => self.answer(i, m)?,
            "vote" => self.vote(i, m.value == 1)?,
            "leave" => {
                let member = self.world.st.players[i].member;
                if phase != "play" {
                    self.member_left(member, false);
                } else if busy {
                    self.deferred.push(Deferred::Leave(i));
                    self.tick_live(0.0);
                } else {
                    self.start(Routine::Act(i, Box::new(m.clone())));
                }
            }
            "skill" => {
                if let Some(reason) = self.with_cx(|cx| cant_act(cx, i, m, busy)) {
                    return Err(reason);
                }
                self.start(Routine::Act(i, Box::new(m.clone())));
            }
            // `debug` only exists in debug builds; in release it falls through
            // to `err.unknown_act` like any unrecognized command.
            #[cfg(debug_assertions)]
            "debug" => self.debug_act(i, m)?,
            "roll" | "buy" | "build" | "mortgage" | "redeem" | "play" | "discard" | "end" => {
                if let Some(reason) = self.with_cx(|cx| cant_act(cx, i, m, busy)) {
                    return Err(reason);
                }
                // A duplicate `end` folds here without a routine: `execute`
                // would reset `wait` to the routine's (zero) delay and clip a
                // presentation hold the end-phase hooks set, and bump `seq`
                // for no state change. `end_turn_cmd` keeps the same guard
                // for a routine that was already in flight.
                if m.act == "end" && self.world.end_already_queued() {
                    return Ok(());
                }
                self.start(Routine::Act(i, Box::new(m.clone())));
            }
            _ => return Err(Msg::new("err.unknown_act")),
        }
        if phase == "play" && human && m.network_ms.is_finite() {
            // API clamps the measured delay; retain the cap here for direct
            // engine calls and replayed records. The credit belongs to the
            // same successful commit, so do not add a second seq/changed pair.
            let credit = (m.network_ms / 1000.0).clamp(0.0, 1.0) as f32;
            if credit > 0.0 {
                self.bonus_time[i] =
                    (self.bonus_time[i] + credit).min(self.world.clock.bonus_max());
            }
        }
        Ok(())
    }

    fn with_cx<R>(&self, f: impl FnOnce(&PlayCtx) -> R) -> R {
        let cx = PlayCtx::new(self.world.clone(), &self.data, &*self.rules, &[]);
        f(&cx)
    }

    /// `Answer` -- a human's reply to the live prompt.
    fn answer(&mut self, i: usize, m: &NetMessage) -> Result<(), Msg> {
        let money = self.world.st.players[i].money;
        let can_pay = self.with_cx(|cx| cx.can_pay(i));
        let data = self.data.clone();
        let p = self
            .pending
            .as_mut()
            .ok_or_else(|| Msg::new("err.prompt_over"))?;
        let l = &mut p.live;
        if m.prompt != l.ask.view.id {
            return Err(Msg::new("err.prompt_over"));
        }
        let k = l
            .ask
            .view
            .player_index(i as i32)
            .ok_or_else(|| Msg::new("err.prompt_not_yours"))?;
        if l.answers[k] >= 0 {
            return Err(Msg::new(if l.kind() == "auction" {
                "err.auction_passed"
            } else {
                "err.answered"
            }));
        }
        let picked = |items: &[String]| -> Vec<String> {
            let mut out: Vec<String> = vec![];
            for c in &m.cards {
                if items.contains(c) && !out.contains(c) {
                    out.push(c.clone());
                }
            }
            out
        };
        let mut bid_grant = false;
        match l.kind() {
            "auction" => {
                if m.value < 0 {
                    l.answers[k] = 1;
                } else {
                    let min = if l.bid <= 0 { 100 } else { l.bid + 100 };
                    if l.bidder == i as i32 {
                        return Err(Msg::new("err.already_top_bid"));
                    }
                    if m.value < min {
                        return Err(Msg::new("err.bid_min").n("min", min));
                    }
                    if !can_pay {
                        return Err(Msg::new("err.cannot_bid"));
                    }
                    // B4 (`PIPELINE-AUDIT` K10b) -- 规则书 L76 「需pay或spend
                    // 资金且资金不足时可以选择抵押拥有的地契」: a bid may be funded
                    // by 抵押, so eligibility is cash **plus** what the seat could
                    // raise, not cash alone. The old `m.value > money` gate let a
                    // short bidder not even bid. (`auction_tile` runs
                    // `raise_funds` on the winner and only voids if they go out.)
                    let raiseable: i32 = (0..self.data.tiles.len())
                        .filter(|&t| self.world.stake_can_mortgage(t as i32, i as i32))
                        .map(|t| self.data.tiles[t].price / 2)
                        .sum();
                    if m.value > money + raiseable {
                        return Err(Msg::new("err.poor"));
                    }
                    l.place_bid(i, m.value / 100 * 100);
                    bid_grant = true;
                }
            }
            "pick" => {
                let got = picked(&l.ask.view.items);
                if got.len() as i32 != l.ask.view.count {
                    return Err(Msg::new("err.pick_count").i("n", l.ask.view.count));
                }
                l.picked = got;
                l.answers[k] = 0;
            }
            "mortgage" => {
                if !l.ask.view.options.is_empty() && m.value == 1 {
                    l.picked.clear();
                    l.answers[k] = 1;
                } else {
                    let got = picked(&l.ask.view.items);
                    let sum: i32 = got
                        .iter()
                        .filter_map(|t| t.parse::<usize>().ok())
                        .map(|t| data.tiles[t].price / 2)
                        .sum();
                    if sum < l.ask.view.bid {
                        return Err(Msg::new("err.mortgage_short")
                            .n("need", l.ask.view.bid)
                            .n("sum", sum));
                    }
                    l.picked = got;
                    l.answers[k] = 0;
                }
            }
            "tile" => {
                let n = l.ask.view.items.len() as i32;
                let v = if m.value < 0 { n } else { m.value };
                if v > n {
                    return Err(Msg::new("err.no_option"));
                }
                l.answers[k] = v;
            }
            "money" => {
                // A free amount in `0..=view.price`; no option list exists.
                let max = l.ask.view.price.max(0);
                if m.value < 0 || m.value > max {
                    return Err(Msg::new("err.no_option"));
                }
                l.answers[k] = m.value;
            }
            "multi" => {
                // Bitmask of exactly `count` distinct options. The popcount
                // check is the "cannot select one effect twice" guarantee.
                let n = l.ask.view.options.len() as i32;
                let bits = m.value;
                if n <= 0 || bits < 0 || (bits >> n) != 0 {
                    return Err(Msg::new("err.no_option"));
                }
                if bits.count_ones() as i32 != l.ask.view.count {
                    return Err(Msg::new("err.pick_count").i("n", l.ask.view.count));
                }
                l.answers[k] = bits;
            }
            _ => {
                if m.value < 0 || m.value as usize >= l.ask.view.options.len() {
                    return Err(Msg::new("err.no_option"));
                }
                l.answers[k] = m.value;
            }
        }
        let complete = l.kind() != "auction" && l.answers.iter().all(|&a| a >= 0);
        let is_auction = l.kind() == "auction";
        self.changed = true;
        self.seq += 1;
        if bid_grant {
            // AUCTION_EXTEND is a grant to every still-pending human pool (see
            // `grant_auction_extend`); `place_bid` already raised the soft window.
            self.grant_auction_extend();
        }
        if complete {
            self.complete_prompt();
        } else if is_auction {
            self.tick_live(0.0);
        }
        Ok(())
    }

    // ---------------------------------------------------------------- vote

    /// Every seat still in the match votes -- humans by hand, bot seats (any
    /// mentality) by the engine via [`Self::auto_vote`] (user ruling
    /// 2026-10-09). An `ai` seat used to be dropped here, which left an
    /// advanced bot (`ai` off, held for its driver) as a voter nobody answered
    /// -- and a solo vote never expires.
    fn voters(&self) -> Vec<usize> {
        (0..self.world.player_count())
            .filter(|&p| !self.world.out(p))
            .collect()
    }

    /// `Vote` -- start or answer the vote to end the match by score.
    fn vote(&mut self, i: usize, yes: bool) -> Result<(), Msg> {
        if self.world.st.phase != "play" {
            return Err(Msg::new("err.not_playing"));
        }
        if self.vote.id == 0 {
            if !yes {
                return Err(Msg::new("err.no_vote"));
            }
            if self.vote_cooldown > 0.0 {
                return Err(Msg::new("err.vote_cooldown").i("s", self.vote_cooldown.ceil() as i64));
            }
            let voters = self.voters();
            if !voters.contains(&i) {
                return Err(Msg::new("err.vote_out"));
            }
            self.vote_seq += 1;
            self.vote = MatchVote {
                id: self.vote_seq,
                by: i as i32,
                players: voters.iter().map(|&p| p as i32).collect(),
                answers: voters
                    .iter()
                    .map(|&p| if p == i { 1 } else { -1 })
                    .collect(),
                time_left: VOTE_SECONDS,
            };
            self.host_log(
                "vote",
                i as i32,
                Msg::new("log.vote_start").player_id("who", i),
            );
            // Bot seats agree the moment the vote opens. Waiting for the next
            // tick left the table (and, in Solo, the whole match -- a solo
            // vote never expires) hanging on a scheduler that may be stopped,
            // and always burned a beat before the tally moved.
            self.fill_auto_votes();
        } else {
            let k = self
                .vote
                .players
                .iter()
                .position(|&s| s == i as i32)
                .ok_or_else(|| Msg::new("err.vote_not_yours"))?;
            if self.vote.answers[k] >= 0 {
                return Err(Msg::new("err.voted"));
            }
            self.vote.answers[k] = yes as i32;
            self.host_log(
                "vote",
                i as i32,
                Msg::new(if yes { "log.vote_yes" } else { "log.vote_no" }).player_id("who", i),
            );
        }
        self.changed = true;
        self.seq += 1;
        self.check_vote();
        self.arm_clock();
        Ok(())
    }

    /// Cast every outstanding **machine** vote ([`Self::auto_vote`] -- every
    /// bot seat, any mentality, plus a human the machine has taken over). The
    /// policy is the standard bot's: always **yes** (`autopilot.ts`
    /// `vote: () => ({ act: "vote", value: 1 })`). Returns whether any answer
    /// moved.
    ///
    /// Called when the vote opens ([`Self::vote`]) so the bots agree at once,
    /// and again each tick for a seat that only *becomes* machine-driven
    /// during the vote (a human deferred out of the match).
    fn fill_auto_votes(&mut self) -> bool {
        let mut moved = false;
        for k in 0..self.vote.players.len() {
            let s = self.vote.players[k] as usize;
            if self.vote.answers[k] < 0 && (self.world.out(s) || self.auto_vote(s)) {
                self.vote.answers[k] = 1;
                moved = true;
            }
        }
        moved
    }

    fn tick_vote(&mut self, dt: f32) {
        if self.vote_cooldown > 0.0 {
            self.vote_cooldown -= dt;
        }
        if self.vote.id == 0 {
            return;
        }
        // Solo never expires a vote -- see `tick_choice`. The mode is the
        // predicate, not the human count: an online room with one human still
        // owes its table an answer.
        //
        // The window is presentation too: a held voter still animating the
        // vote commit does not lose the answer window to it.
        let voters: Vec<usize> = self.vote.players.iter().map(|&s| s as usize).collect();
        if self.mode != MatchMode::Solo && !self.clock_paused_any(&voters) {
            self.vote.time_left -= dt;
        }
        if self.fill_auto_votes() {
            self.changed = true;
            self.seq += 1;
            // The machine-held seats no longer need waiting on.
            self.arm_clock();
        }
        if self.mode != MatchMode::Solo && self.vote.time_left <= 0.0 {
            self.end_vote(false, Msg::new("vote.timeout"));
        } else {
            self.check_vote();
        }
    }

    fn check_vote(&mut self) {
        if let Some(k) = self.vote.answers.iter().position(|&a| a == 0) {
            self.end_vote(
                false,
                Msg::new("vote.against").player_id("who", self.vote.players[k]),
            );
        } else if self.vote.id != 0 && self.vote.answers.iter().all(|&a| a == 1) {
            self.end_vote(true, Msg::default());
        }
    }

    fn end_vote(&mut self, pass: bool, reason: Msg) {
        self.vote = MatchVote::default();
        self.changed = true;
        self.seq += 1;
        if pass {
            self.host_log("vote", -1, Msg::new("log.vote_passed"));
            self.finish_now("vote");
        } else {
            self.vote_cooldown = VOTE_COOLDOWN;
            self.host_log(
                "vote",
                -1,
                Msg::new("log.vote_failed").msg("reason", reason),
            );
        }
        self.arm_clock();
    }

    // ---------------------------------------------------------------- lifecycle

    /// End the match now and rank by score (`Finish()`).
    pub fn finish(&mut self) {
        self.finish_now("settle");
    }

    fn finish_now(&mut self, reason: &'static str) {
        if self.pending.is_some() {
            // Keep what players have seen; drop the unfinished routine.
            self.pending = None;
            self.flush_deferred();
        }
        if self.world.st.phase == "play" {
            self.direct(|cx| cx.finish(reason, None));
        } else {
            self.deferred.push(Deferred::Finish(reason.into()));
        }
    }

    /// Skip the remaining pre-game phases with random personas and preset decks.
    pub fn quick_start(&mut self) {
        if matches!(self.world.st.phase.as_str(), "play" | "ended") {
            return;
        }
        self.direct(|cx| {
            for i in 0..cx.w.player_count() {
                if cx.w.st.players[i].persona.is_empty() {
                    let c = cx.random_persona(true);
                    cx.w.st.players[i].persona = c;
                }
                let d = cx.data;
                cx.w.bind_skills(d, cx.rules, i as i32);
                if !cx.w.st.players[i].deck_ready {
                    cx.submit_deck(i, None);
                }
            }
        });
        self.begin_play();
    }

    /// A member disconnected or left a room before play (`MemberLeft`): the
    /// machine takes over the player.
    pub fn member_left(&mut self, member: i32, can_return: bool) {
        let Some(i) = self.player_index(member) else {
            return;
        };
        if self.pending.is_some() {
            self.deferred.push(Deferred::Left(i, can_return));
            self.tick_live(0.0);
        } else {
            self.apply_left(i, can_return);
        }
    }

    fn apply_left(&mut self, i: usize, can_return: bool) {
        if self.world.st.players[i].ai || self.ended() {
            return;
        }
        let playing = self.world.st.phase == "play";
        let turn = self.world.st.turn == i as i32;
        self.direct(|cx| {
            cx.w.st.players[i].ai = true;
            let key = match (playing, can_return) {
                (true, true) => "log.dropped_returnable",
                (true, false) => "log.dropped",
                (false, true) => "log.left_returnable",
                (false, false) => "log.left",
            };
            let text = Msg::new(key).player_id("who", i);
            cx.w.log("ai", i as i32, text);
        });
        if turn {
            self.wait = CHOICE_WAIT;
        }
    }

    /// The member reconnected (`MemberBack`).
    pub fn member_back(&mut self, member: i32) {
        let Some(i) = self.player_index(member) else {
            return;
        };
        let away = if let Some(k) = self.presentation_away.iter().position(|m| *m == member) {
            self.presentation_away.remove(k);
            self.changed = true;
            self.seq += 1;
            true
        } else {
            false
        };
        if self.pending.is_some() {
            self.deferred
                .retain(|d| !matches!(d, Deferred::Left(s, _) if *s == i));
            self.deferred.push(Deferred::Back(i));
        } else {
            self.apply_back(i);
        }
        if away {
            // `apply_back` is a no-op for an ordinary human (ai=false), so
            // re-arm here as well: the current frame must include the
            // returning member, not just the next commit. With ai=true or a
            // deferred Back, the later apply_back will re-arm again safely.
            self.arm_clock();
        }
    }

    fn apply_back(&mut self, i: usize) {
        let s = &self.world.st.players[i];
        if self.ended() || !s.ai || s.bot || s.out() {
            return;
        }
        self.direct(|cx| {
            cx.w.st.players[i].ai = false;
            cx.w.log(
                "ai",
                i as i32,
                Msg::new("log.reconnected").player_id("who", i),
            );
        });
    }
}

fn run(cx: &mut PlayCtx, r: &Routine) -> Flow<()> {
    match r {
        Routine::Opening => cx.opening(),
        Routine::NextTurn => cx.next_turn(),
        Routine::Leftovers(d) => cx.auction_leftovers(d.clone()),
        Routine::Ai(ask) => {
            cx.resume_prompt((**ask).clone())?;
            Ok(())
        }
        Routine::Act(i, m) => {
            let i = *i;
            match m.act.as_str() {
                "roll" => {
                    let turn = cx.w.st.turn as usize;
                    cx.main_move(turn, i)
                }
                // Retired: buy / build are settle-time offers only. The parse
                // path still accepts these acts (replay / old clients) and
                // rejects them with a clear reason rather than failing to
                // deserialize the record.
                "buy" | "build" => {
                    cx.w.log("text", i as i32, Msg::new("err.buy_build_at_settle"));
                    Ok(())
                }
                "mortgage" => cx.deed_mortgage(i, m.value as usize, 0).map(|_| ()),

                "redeem" => cx.deed_redeem(i, m.value as usize).map(|_| ()),
                "play" => cx.play_from_hand(i, &m.card),
                "skill" => cx.use_skill(i, &m.card),
                "discard" => cx.discard(i, &m.card),
                "end" => cx.end_turn_cmd(i),
                "leave" => cx.forfeit(i),
                _ => Ok(()),
            }
        }
    }
}

/// `DoAct` checks for the turn commands.
fn cant_act(cx: &PlayCtx, i: usize, m: &NetMessage, busy: bool) -> Option<Msg> {
    let st = &cx.w.st;
    let my_turn = cx.playing() && st.turn == i as i32;
    match m.act.as_str() {
        "roll" => {
            if !cx.playing() || st.step != stage::OPS || busy {
                return Some(Msg::new("err.no_roll_now"));
            }
            if st.skip_move && st.turn == i as i32 {
                return Some(cx.rules.gate_refusal_msg(Gate::Move, i));
            }
            // The turn's main move is already spent (an off-board main-move expiry
            // teleport, or a `run_planned_move` that ran it early): 「一回合只能触发
            // 一次［主要移动］效果,多次触发［主要移动］时无效」. Refuse the roll
            // and let `end` through below.
            if cx.w.turn.main_moved && st.turn == i as i32 {
                return Some(Msg::new("err.roll_main_used"));
            }
            if st.roller != i as i32 {
                if st.turn != i as i32 || st.roller < 0 {
                    return Some(Msg::new("err.not_your_roll"));
                }
                return Some(Msg::new("err.roller_other").player_id("who", st.roller));
            }
            None
        }
        "skill" => {
            // 「运营阶段」 -- the same window every other turn action gets.
            if !cx.playing() || st.step != stage::OPS || busy {
                return Some(Msg::new("err.skill_not_now"));
            }
            if m.card.is_empty() {
                return Some(Msg::new("err.skill_unknown"));
            }
            // The ruleset's act / on-board gates. A card the ruleset exempts
            // from the act gate (`exemption_prop`) skips that one check.
            // Mirrors `cannot_play` for hand plays.
            if !cx.w.gate_open(cx.rules, Gate::OnBoard, i) {
                return Some(cx.rules.gate_refusal_msg(Gate::OnBoard, i));
            }
            if !cx.w.gate_open(cx.rules, Gate::Act, i) && !cx.rules.card_act_exemption(&m.card) {
                return Some(cx.rules.gate_refusal_msg(Gate::Act, i));
            }
            // The rule's own gate (`On::Play`'s) and its declared **activation
            // cost** (ENG-COST): `cant_play` refuses a short player and the
            // run charges the amount before the body, so no rule body has to
            // carry the pay-and-check algebra itself.
            cx.rules_cant_play(i, &m.card)
        }
        // Retired: buy / build are settle-time offers only. The parse path
        // still accepts these acts (replay / old clients) and rejects them
        // with a clear reason.
        "buy" | "build" => Some(Msg::new("err.buy_build_at_settle")),
        "mortgage" => cx.guard_mortgage(i, m.value, busy),
        "redeem" => cx.guard_redeem(i, m.value, busy),
        "play" => cx.cant_play(i, &m.card, busy),
        "discard" => {
            if !cx.playing() || !cx.over_hand(i) {
                return Some(Msg::new("err.not_over_hand"));
            }
            if !cx.w.hidden[i].hand.contains(&m.card) {
                return Some(Msg::new("err.no_such_card"));
            }
            None
        }
        "end" => {
            if !my_turn {
                return Some(Msg::new("err.not_your_turn"));
            }
            // The end is already queued (or the seat's extra turn has opened
            // on its late duplicate): every other gate would only toast a
            // command the handler folds anyway.
            if cx.w.end_already_queued() {
                return None;
            }
            if busy {
                return Some(Msg::new("err.busy"));
            }
            if st.step == stage::OPS && !st.skip_move && !cx.w.turn.main_moved {
                return Some(Msg::new("err.roll_first"));
            }
            if st.step == stage::MOVE {
                return Some(Msg::new("err.moving"));
            }
            if cx.over_hand_blocking(i) {
                return Some(Msg::new("err.over_hand").i(
                    "limit",
                    i64::from(cx.w.st.players[i].hand_limit().unwrap_or_default()),
                ));
            }
            None
        }
        _ => None,
    }
}
