//! The world a card effect can see and change.
//!
//! `game-core`'s match state implements this in the `WasmRules` bridge. The
//! `Clone` bound is what makes replay work: every run starts from a clone of the
//! snapshot, and only a run that finishes replaces the real state. The RNG
//! **must** live inside the world so that a replayed run draws the same numbers.
//!
//! The methods are the card-facing vocabulary of the match: dice, board,
//! players, piles, field cards. Anything that needs a player decision is
//! deliberately absent: the host surfaces it as a [`crate::Prompt`] and the run
//! is replayed with the answer.

use game_core::msg::Msg;

/// `skill:<owner>:<skill>` -> `owner` (the persona or group name).
/// `game_core::data::skill_id`'s format; neither name contains `:` in the
/// shipped data, so the first `:` split is the owner.
pub(crate) fn skill_id_owner(id: &str) -> Option<String> {
    let rest = id.strip_prefix("skill:")?;
    let (owner, _) = rest.split_once(':')?;
    if owner.is_empty() {
        None
    } else {
        Some(owner.to_string())
    }
}

/// The trigger a counteraction is checked against.
///
/// The card-world's view of [`game_core::engine::rules::Trigger`], with the
/// same grouping: the move payload is one optional [`TriggerMove`], the pay /
/// buy payloads one optional struct each. The guest ABI and CEL still see the
/// old flat encoding with its sentinels whenever the group is `None`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trigger {
    pub kind: crate::TriggerKind,
    pub player_id: i32,
    pub target: i32,
    /// The tile this trigger is about (settled on, passed, mortgaged, ...).
    /// The **governing tile**: identity readers take it.
    pub tile: i32,
    /// The board **position** of the event, `-1` where there is none
    /// (`trigger::position`). Equal to `tile` with no swap.
    pub position: i32,
    /// On an `event` raise: how many copies of the drawn card were still in
    /// the deck when it was popped. `0` elsewhere.
    pub ordinal: i32,
    /// The amount (`t.Pay.amount` on pay triggers). On a fold stage this is
    /// the **composed** figure and `fold_input` is what bodies read.
    pub value: i32,
    /// Did a body write `value` (`trigger::set_pay_amount` / a move roll)?
    /// The settle body sees the `settleBefore` window's answer as `-1`
    /// (untouched) or the written figure -- see [`Trigger::value`].
    pub value_set: bool,
    /// Did a body write `target` (`trigger::set_pay_target`)? The raise seeds
    /// `target` with the declaration, so this marks a real rewrite.
    pub target_set: bool,
    /// How this stage composes its responders' writes (MONEY-01).
    pub fold: game_core::engine::rules::Fold,
    /// The stage input, read as `value` by every responder while `fold` is set.
    pub fold_input: i32,
    /// Running [`game_core::engine::rules::Fold::Mul`] product in millionths.
    pub fold_milli: i64,
    /// The turn stage (0 = no turn; 1 开始 / 2 运营 / 3 移动 / 4 结束) active
    /// when this trigger ran.
    pub step: i32,
    /// The player whose card caused this trigger, or `None`.
    pub by_card: Option<i32>,
    /// Was this run as part of the turn's main move? Meaningful even
    /// without a move payload (a tile settle body needs it).
    pub is_main_move: bool,
    /// The move that caused this trigger, when one did.
    pub mv: Option<TriggerMove>,
    /// The payment a `pay` / `paid` trigger is about.
    pub pay: Option<TriggerPay>,
    /// The purchase a buy trigger is about (`docs/PURCHASE.md`).
    pub buy: Option<TriggerBuy>,
    /// Where a `diceRollBefore` / `diceRollResult` face came from.
    pub roll_source: game_core::engine::rules::RollSource,
    /// The roll transaction this trigger belongs to (v109). `None` on every
    /// non-roll trigger.
    pub roll: Option<TriggerRoll>,
    /// How a counter invalidated this link -- see [`game_core::engine::rules::Negation`].
    pub negation: game_core::engine::rules::Negation,
    /// Recipients a counter spared from settlement.
    pub spared: Vec<i32>,
    /// Position within the current chain, 1-based. 0 = not on a chain.
    pub seq: u32,
    /// The link this one answers. 0 = this is the effect declaration itself.
    pub answers: u32,
    /// The effects this link declares, recipients already named.
    pub effects: Vec<game_core::engine::rules::Effect>,
    /// The cards a `drew` trigger is about.
    pub cards: Vec<String>,
    /// The card id on card/event/counteracted triggers.
    pub card: Option<String>,
    /// The counter name on a `CounterChanged` raise, or the message name on
    /// an `On::Message` dispatch.
    pub name: Option<String>,
    /// Unique per raise; shared by every job it dispatches. `0` outside a
    /// raise and on a hand-built trigger.
    pub uid: i32,
    /// The instance/row this raise is about (`-1` = none). Never restamped
    /// per hook job -- the job's own instance is `self_uid()`.
    pub instance: i32,
    /// The transition this raise is about. `None` outside the zone family.
    pub zone: Option<game_kinds::ZoneChange>,
    /// The playing card's outcome on `card` / `cardAfter`; `None` elsewhere.
    pub play_outcome: Option<game_kinds::PlayOutcome>,
    /// Why the player left on `beforeOut`; `None` elsewhere.
    pub out_cause: Option<game_kinds::OutCause>,
    /// A `BuyGate` refusal's reason key.
    pub reason: Option<String>,
    /// 真奈 join: the seat self-targeted effects of counters answering **this
    /// link** are redirected to (「改为你」). Set at declaration time when a
    /// `SELF_REDIRECT` counter is declared against this link; `None` outside
    /// a join. Scoped to the link -- does not leak into other plays.
    pub join_redirect: Option<i32>,
    /// 真奈 join: a joiner used the redirect (shielded the redirect target).
    /// Set by the joiner's body; read by the join opener to decide its draw.
    pub join_used: bool,
    /// The innermost open settle's tile (`settle.tile`), `-1` when none.
    pub settle_tile: i32,
    /// The settle's terminal outcome (`settle.outcome`), only on `tileResolved`.
    pub outcome: Option<game_core::engine::SettleOutcome>,
    /// The **instance** whose card caused this trigger, `None` otherwise.
    pub by_card_instance: Option<i32>,
    /// The seat a landed `redirect` moved this designation from.
    pub redirected_from: Option<i32>,
    /// The settle this trigger belongs to, from `settleBody` on.
    pub settle_facts: Option<game_core::engine::rules::SettleFacts>,
    /// The `ChargePaying` window came from a skill cost (`charge_is_skill`).
    pub charge_skill: bool,
    /// The card whose effect this link *is*: the raised play's card on a root
    /// link, the counter card's own id on a counter link (so an entry answering
    /// it sees the counter as its subject).
    pub subject_card: Option<String>,
    /// The join window opened on this link, when one is open.
    pub join: Option<TriggerJoin>,
    /// This counter was declared inside an open join window, so the body reads
    /// the window it is answering: `join::open()` answers `1` instead of
    /// opening a second one (design G06 §6.4). Transient.
    pub joined_in_window: bool,
    /// Declared, unresolved answers on this link (indices into the chain, in
    /// declaration order). Empty on a new counter link.
    pub answers_declared: Vec<u32>,
    /// The card a copy resolves (mortis). Set when the entry resolved a copied
    /// card, read by `trigger::link_copied`. `None` otherwise.
    pub copied: Option<String>,
    /// The nearest enclosing link with a roll face ([`ROLL_ROOT_NONE`] = none).
    /// A counter body's face write propagates here after it settles.
    pub roll_root: u32,
    /// Declared, unresolved negating answers on this link, stamped before the
    /// body runs (`trigger::pending_negation`).
    pub pending_negation: i32,
    /// An extreme is armed on this play or declared on this link, stamped
    /// before the body runs (`trigger::extreme_armed`).
    pub extreme_armed: bool,
    /// The activation this raise belongs to; 0 outside a routine
    /// (`trigger::activation_ordinal`).
    pub activation_ordinal: i32,
    /// Did the abnormal this trigger announces hold the move? Meaningful only
    /// on the `effect` / `abnormal` raises of an abnormal
    /// (`trigger::abnormal_blocked`).
    pub abnormal_blocked: bool,
    /// Did the `abnormalChoice` holder let a received movement abnormal land?
    /// Written by `trigger::allow_abnormal`; read by the gate after the
    /// window. Meaningful only on that raise.
    pub abnormal_allowed: bool,
    /// The kind of every link from the root to this one, root first
    /// (`trigger::answered_kind`).
    pub answered_kinds: Vec<crate::TriggerKind>,
}

/// [`Trigger::roll_root`] sentinel: no enclosing roll link.
pub const ROLL_ROOT_NONE: u32 = u32::MAX;

/// The join window a `SELF_REDIRECT` effect opened on a link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerJoin {
    /// The `SELF_REDIRECT` declarer.
    pub opener: i32,
    /// Participating seats, seat order; only these are offered.
    pub seats: Vec<i32>,
    /// Per seat, parallel to `seats`: declared a counter in this window.
    pub declared: Vec<bool>,
    /// Per seat, parallel to `seats`: the counter landed and called `shield`.
    pub used: Vec<bool>,
    /// Per seat, parallel to `seats`: the designation the joiner named
    /// (`ctx::cancel_designation` while this body runs), `-1` when none.
    pub designated: Vec<i32>,
    /// Has `open()` completed its round at least once this pass?
    pub opened: bool,
}

impl From<&game_core::engine::rules::JoinState> for TriggerJoin {
    fn from(j: &game_core::engine::rules::JoinState) -> Self {
        Self {
            opener: j.opener,
            seats: j.seats.clone(),
            declared: j.declared.clone(),
            used: j.used.clone(),
            designated: j.designated.clone(),
            opened: j.opened,
        }
    }
}

/// The roll transaction a roll trigger belongs to (v109, design G03 §5.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerRoll {
    pub id: i32,
    pub purpose: i32,
    pub source: i32,
    pub rerolled: bool,
    pub chosen_index: i32,
    pub unused_face: i32,
    /// `(value, source)` per cast, in cast order.
    pub casts: Vec<(i32, i32)>,
    pub final_face: Option<i32>,
}

/// The move that caused a trigger.
///
/// Mirror of [`game_core::engine::rules::TriggerMove`] using the card-sdk
/// [`card_sdk::abi::MoveKind`], so guest-facing code does not reach into
/// `game-core`'s copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerMove {
    pub kind: card_sdk::abi::MoveKind,
    /// Does the move settle where it lands?
    pub settles: bool,
    /// Per-card counters on the move (card-owned state, e.g. a marker-funded roll).
    pub tags: Vec<(String, i32)>,
    /// Was this the turn's main move?
    pub is_main_move: bool,
    /// The direction the move travels.
    pub dir: game_core::engine::rules::Dir,
    /// The move's move start.
    pub from: i32,
    /// Steps the move has left to walk.
    pub remaining: i32,
    /// The move's path length.
    pub total: i32,
    pub roll: Option<i32>,
    /// The move was shaped or started by a rule whose card id starts with
    /// `skill:` (cond `move.by_skill`).
    pub by_skill: bool,
    /// Was this settle initiated by a card (`settle_tile_at`), not by the
    /// player's own move landing? `trigger::is_settle_redirect()`.
    pub settle_redirect: bool,
    /// A die was cast for this walk (`trigger::move_rolled()`).
    pub rolled: bool,
    /// The length the move will take (`trigger::move_effective_steps()`).
    pub effective: i32,
    /// The governing tiles walked so far (`trigger::move_path*`).
    pub path: Vec<i32>,
    /// Did an abnormal land somewhere in this walk's span
    /// (`trigger::move_abnormal()`)?
    pub abnormal: bool,
}

/// The payment a `pay` / `paid` trigger is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct TriggerPay {
    /// The in-flight kind (`set_pay_kind`).
    pub kind: game_core::engine::PayKind,
    /// The in-flight shape (`set_pay_shape`).
    pub shape: game_core::engine::PayShape,
    /// Is this payment rent, as against a buy / build / forced loss?
    pub is_rent: bool,
    /// Is this a command total (not a share, not a staged command)?
    pub total_stage: bool,
    /// Is this the one window of a 「[分摊]」 command total?
    pub split_total: bool,
}

/// The purchase a buy trigger is about (`docs/PURCHASE.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerBuy {
    pub kind: card_sdk::abi::BuyKind,
    /// The payee (the bank for land / agent / card / auction buys).
    pub seller: game_core::engine::rules::Payee,
    /// The price the buyer would be charged.
    pub price: i32,
    /// Ownership after the deal. `None` = the deal keeps its default (the buyer).
    pub deal_owner: Option<game_kinds::Payee>,
    /// Houses after the deal. `None` = as standing.
    pub deal_houses: Option<i32>,
    /// Mortgage after the deal.
    pub deal_mortgaged: bool,
}

impl Default for Trigger {
    fn default() -> Self {
        Self {
            kind: crate::TriggerKind::None,
            player_id: 0,
            target: 0,
            tile: 0,
            // `-1` like [`Trigger::new`]: a defaulted trigger is about no
            // tile, so `trigger::position` must not read a false slot 0.
            position: -1,
            value: 0,
            value_set: false,
            target_set: false,
            fold: game_core::engine::rules::Fold::Replace,
            fold_input: 0,
            fold_milli: 1_000_000,
            step: 0,
            by_card: None,
            is_main_move: false,
            mv: None,
            pay: None,
            buy: None,
            roll_source: Default::default(),
            roll: None,
            negation: Default::default(),
            spared: Vec::new(),
            seq: 0,
            answers: 0,
            effects: Vec::new(),
            cards: Vec::new(),
            card: None,
            name: None,
            uid: 0,
            instance: -1,
            ordinal: 0,
            reason: None,
            join_redirect: None,
            join_used: false,
            settle_tile: -1,
            outcome: None,
            by_card_instance: None,
            redirected_from: None,
            settle_facts: None,
            zone: None,
            play_outcome: None,
            out_cause: None,
            charge_skill: false,
            subject_card: None,
            join: None,
            joined_in_window: false,
            answers_declared: Vec::new(),
            copied: None,
            roll_root: ROLL_ROOT_NONE,
            pending_negation: 0,
            extreme_armed: false,
            activation_ordinal: 0,
            abnormal_blocked: false,
            abnormal_allowed: false,
            answered_kinds: Vec::new(),
        }
    }
}

impl Trigger {
    /// The figure a responder reads as `value` (the stage input on a fold
    /// stage).
    pub fn shown_value(&self) -> i32 {
        if self.fold.is_fold() {
            self.fold_input
        } else {
            self.value
        }
    }

    /// A responder wrote `v`; compose it into the stage (MONEY-01).
    pub fn fold_write(&mut self, v: i32) {
        game_core::engine::rules::fold_apply(
            self.fold,
            self.fold_input,
            &mut self.value,
            &mut self.fold_milli,
            v,
        );
    }

    /// A trigger with the given kind and actor, everything else at its default
    /// (no move / pay / buy payload, `target = player_id`, `tile = -1`).
    pub fn new(kind: crate::TriggerKind, player_id: i32) -> Self {
        Self {
            kind,
            player_id,
            target: player_id,
            tile: -1,
            position: -1,
            value: 0,
            value_set: false,
            target_set: false,
            fold: game_core::engine::rules::Fold::Replace,
            fold_input: 0,
            fold_milli: 1_000_000,
            step: 0,
            by_card: None,
            is_main_move: false,
            mv: None,
            pay: None,
            buy: None,
            roll_source: game_core::engine::rules::RollSource::Unattributed,
            roll: None,
            by_card_instance: None,
            redirected_from: None,
            settle_facts: None,
            negation: game_core::engine::rules::Negation::None,
            spared: Vec::new(),
            seq: 0,
            answers: 0,
            effects: Vec::new(),
            cards: Vec::new(),
            card: None,
            name: None,
            uid: 0,
            instance: -1,
            ordinal: 0,
            reason: None,
            join_redirect: None,
            join_used: false,
            settle_tile: -1,
            outcome: None,
            zone: None,
            play_outcome: None,
            out_cause: None,
            charge_skill: false,
            subject_card: None,
            join: None,
            joined_in_window: false,
            answers_declared: Vec::new(),
            copied: None,
            roll_root: ROLL_ROOT_NONE,
            pending_negation: 0,
            extreme_armed: false,
            activation_ordinal: 0,
            abnormal_blocked: false,
            abnormal_allowed: false,
            answered_kinds: Vec::new(),
        }
    }

    /// Did a counter negate this link at all?
    pub fn is_cancelled(&self) -> bool {
        self.negation != game_core::engine::rules::Negation::None
    }

    /// Negate the activation: the link never happened.
    pub fn negate_activation(&mut self) {
        self.negation = game_core::engine::rules::Negation::Activation;
    }

    /// Negate the effect: it happened, but settles to nothing. Does not weaken
    /// a stronger negation already in place.
    pub fn negate_effect(&mut self) {
        use game_core::engine::rules::Negation;
        if self.negation == Negation::None {
            self.negation = Negation::Effect;
        }
    }

    /// Take one recipient out of settlement.
    pub fn spare(&mut self, seat: i32) {
        if !self.spared.contains(&seat) {
            self.spared.push(seat);
        }
    }

    /// Append a declared effect. The recipient is named now, at declaration.
    pub fn declare(&mut self, effect: game_core::engine::rules::Effect) {
        self.effects.push(effect);
    }
}

/// The caller frame saved by [`CardWorld::enter_invoke`] and restored by
/// [`CardWorld::leave_invoke`] on every exit path (including a trap-free
/// no-op): the caller's card, its dest and dest target, the caller instance,
/// and the trigger card payload the invocation replaced.
pub struct InvokeSaved {
    pub(crate) card: String,
    pub(crate) dest: i32,
    pub(crate) dest_to: Option<i32>,
    /// The **caller's** `current_uid` (`-1` for a hand card).
    pub(crate) instance: i32,
    pub(crate) trigger_card: Option<String>,
    pub(crate) trigger_cards: Vec<String>,
}

impl Default for InvokeSaved {
    fn default() -> Self {
        Self {
            card: String::new(),
            dest: 0,
            dest_to: None,
            instance: -1,
            trigger_card: None,
            trigger_cards: Vec::new(),
        }
    }
}

pub trait CardWorld: Clone + 'static {
    // ---------------------------------------------------------- dice & log
    /// Sum of `count` d`sides` from the match RNG; also records a `"dice"`
    /// event (the roll animation -- every roll path posts exactly one). The
    /// Effect-purpose face producer; [`Self::do_move_roll`] is the Move-purpose
    /// sibling and must post one `"dice"` event too.
    /// Announce which effect a card just applied. Unlike [`Self::log`] this
    /// reaches the player as a popup as well as a log line -- the two are
    /// additive. Defaults to a plain log so test worlds need not implement it.
    fn effect(&mut self, player_id: i32, msg: Msg) {
        self.log(player_id, msg);
    }

    /// Mint a row for a body placement, re-using the uid the same-ordered
    /// placement of an earlier pass minted. A re-run then lands on the same
    /// instance instead of adding a second row for one placement. The world
    /// outside a drive has no placement log; it mints every time.
    fn place_or<F>(&mut self, card: &str, place: F) -> i32
    where
        F: FnOnce(&mut Self) -> i32,
    {
        let _ = card;
        place(self)
    }

    fn roll(&mut self, player_id: i32, count: i32, sides: i32) -> i32;
    /// 1 = settle number ranges at their max, -1 = min. 「以理论最大值或
    /// 最小值结算」.
    fn extreme(&self) -> i32 {
        0
    }
    fn set_extreme(&mut self, _v: i32) {}
    /// Did the play being resolved come from the hand?
    fn play_from_hand(&self) -> bool {
        true
    }
    fn set_play_from_hand(&mut self, _v: bool) {}
    /// Did the play place a card? (`PlayRecord::placed`)
    fn placed_during_play(&self) -> bool {
        false
    }
    fn set_placed_during_play(&mut self, _v: bool) {}
    /// The card id of the play being resolved, `None` outside a play.
    fn play_card(&self) -> Option<String> {
        None
    }
    /// A gain whose amount skills and crits may not bend.
    fn gain_fixed(&mut self, _player_id: i32, _amount: i32, _reason: crate::Msg) -> i32 {
        0
    }
    /// Flip a placed card face-down / face-up.
    fn set_card_face_down(&mut self, _player_id: i32, _card: &str, _down: bool) -> bool {
        false
    }
    /// Sum the planned move's dice tables into one face.
    fn do_move_roll(&mut self, _player_id: i32) -> i32 {
        0
    }
    /// The innermost open roll transaction id, `-1` when none.
    fn open_roll_id(&self) -> i32 {
        -1
    }
    /// A roll transaction by id.
    fn roll_transaction(&self, _id: i32) -> Option<&game_core::engine::roll::RollTransaction> {
        None
    }
    /// Choose a cast of a roll transaction (clamped).
    fn roll_pick(&mut self, _id: i32, _index: i32) {}
    /// The face a pick did not take, `-1` when none.
    fn roll_unused_face(&self, _id: i32) -> i32 {
        -1
    }
    /// More than one cast on the transaction?
    fn roll_rerolled(&self, _id: i32) -> bool {
        false
    }
    /// Every face `player_id` has cast this turn.
    fn rolls_by_player(&self, _player_id: i32) -> Vec<i32> {
        Vec::new()
    }
    /// Arm the current move's 「是否触发结算」 answer (1 = settle, 2 = skip).
    fn set_move_settle_answer(&mut self, _player_id: i32, _answer: i32) {}
    /// The armed move answer (0 = unanswered).
    fn move_settle_answer(&self, _player_id: i32) -> i32 {
        0
    }
    /// Arm the turn-end half of `player_id`'s answer. The seat is explicit:
    /// the blocking effect usually lands on someone else's turn, and the
    /// answer must reach the blocked seat's own turn end.
    fn set_turn_end_settle_answer(&mut self, _player_id: i32, _answer: i32) {}
    /// `player_id`'s armed turn-end answer (0 = unanswered).
    fn turn_end_settle_answer(&self, _player_id: i32) -> i32 {
        0
    }
    /// Log line (a localizable message from the card).
    fn log(&mut self, player_id: i32, msg: Msg);

    // ------------------------------------------------------------- flash
    /// Request the card **flash** for THIS activation at this point (overrides
    /// the `Auto` scope classification; a no-op under `Flash::Never`). The
    /// lazy 「效果适用」 header is flushed first. v55.
    fn flash(&mut self) {}
    /// Suppress the card flash for THIS activation (runtime decision). Wins
    /// over [`Self::flash`] / `Flash::Always`, loses to `Flash::Never`.
    fn no_flash(&mut self) {}
    /// Proactively flash another card as a "look here" cue -- its own
    /// `"flash"` event, parent-linked under the activation.
    fn flash_card(&mut self, _card_id: &str, _msg: Msg) {}
    /// Like [`Self::flash_card`] with an explicit identity key (the same key
    /// in one drive flashes once even if its position shifts between runs).
    fn flash_card_keyed(&mut self, _key: &str, _card_id: &str, _msg: Msg) {}
    /// Proactively flash a tile as a "look here" cue.
    fn flash_tile(&mut self, _tile: i32, _msg: Msg) {}

    // ------------------------------------------------------------- board
    fn tile_count(&self) -> i32;
    /// Tile index of a name (a data key), or -1.
    fn tile_named(&self, name: &str) -> i32;
    /// Board name of `tile` (the `tile_named` spelling). Empty when unknown --
    /// the default for worlds without a data table.
    fn tile_name(&self, tile: i32) -> String {
        let _ = tile;
        String::new()
    }
    fn tile_owner(&self, tile: i32) -> i32;
    /// Add a co-holder to the tile's deed (「视为同时拥有」).
    fn add_co_owner(&mut self, _tile: i32, _player_id: i32) -> bool {
        false
    }
    fn is_co_owner(&self, _tile: i32, _player_id: i32) -> bool {
        false
    }
    /// Does the player hold the deed (primary or co-holder)?
    fn owns_tile(&self, tile: i32, player_id: i32) -> bool {
        self.tile_owner(tile) == player_id
    }
    /// Is the player's own stake of the tile mortgaged?
    fn mortgaged_for(&self, tile: i32, player_id: i32) -> bool {
        self.owns_tile(tile, player_id) && self.mortgaged_of(tile) != 0
    }
    fn player_pos(&self, player_id: i32) -> i32;
    /// Tile `steps` around the board loop from a player (-1 when the player is out).
    fn tile_steps_ahead(&self, player_id: i32, steps: i32) -> i32;
    fn rent_of(&self, tile: i32) -> i32;
    fn buy_price(&self, tile: i32) -> i32;
    /// Hook-aware purchase quotes for `tiles` on `player_id`'s behalf at
    /// `kind` (a [`card_sdk::abi::BuyKind`] as `i32`). Parallel
    /// `(price, eligible)`; `price = -1` when the tile is not buyable.
    ///
    /// The default is the native land+houses figure (`buy_price`) -- what a
    /// stub world can answer. [`crate::Run`] overrides with
    /// `CardRules::buy_quote`, the same path `buy` charges, so quote ==
    /// charge (HOST-07 / ABI v53).
    fn buy_quotes(&self, _player_id: i32, _kind: i32, tiles: &[i32]) -> Vec<(i32, bool)> {
        tiles
            .iter()
            .map(|&t| {
                if self.tile_in(-1, t, "buyable") {
                    (self.buy_price(t), true)
                } else {
                    (-1, false)
                }
            })
            .collect()
    }
    fn build_cost(&self, tile: i32) -> i32;
    /// The price a house on `tile` would actually cost this turn.
    fn build_price(&self, tile: i32) -> i32 {
        self.build_cost(tile)
    }
    /// The turn's build percentage (100 = full).
    fn build_cost_percent(&self) -> i32 {
        100
    }
    /// The turn's layered build cut.
    fn build_discount(&self) -> i32 {
        0
    }
    /// Does `tile` take a house for `player_id`, ignoring ownership?
    fn tile_buildable(&self, _player_id: i32, _tile: i32) -> bool {
        true
    }
    fn mortgage_value(&self, tile: i32) -> i32;
    fn owned_count(&self, player_id: i32) -> i32;
    fn owned_at(&self, player_id: i32, index: i32) -> i32;
    /// Data kind wire spelling for `tile` (ruleset data; empty = unknown).
    fn tile_kind_of(&self, tile: i32) -> String {
        let _ = tile;
        String::new()
    }
    /// 1 iff `tile`'s data kind equals the `kind` wire spelling
    /// (a ruleset tile-kind binding). Unknown tile -> false.
    /// Generic kind probe; no class vocabulary here.
    fn tile_is(&self, tile: i32, kind: &str) -> bool {
        let _ = (tile, kind);
        false
    }
    /// Generic i32 field read (`"group"` / `"tier"` / `"price"` / `"house"` /
    /// `"area"` / `"rent"` / `"index"`). `kind` / `color` strings are answered
    /// by [`Self::tile_is`] / future string attrs, not this API.
    /// Missing tile: `group`/`tier`/`area`/`index` -> -1, else 0. Unknown attr -> 0.
    fn tile_attr(&self, tile: i32, attr: &str) -> i32 {
        // Safe fallback for fixture worlds: the kept generic field readers.
        match attr {
            "group" => self.tile_group(tile),
            "price" => self.tile_price(tile),
            _ => {
                let _ = tile;
                0
            }
        }
    }
    /// Class membership (`"buyable"` / `"shop"` / venue-class / `"color:<g>"`,
    /// plus generic `class:` / `classFor:<p>:` props). Class strings are
    /// ruleset bindings. See [`crate::tile_class`] -- THE ruleset's class
    /// registration.
    fn tile_in(&self, player_id: i32, tile: i32, class: &str) -> bool {
        let _ = (player_id, tile, class);
        false
    }
    /// All true `(player, tile, class)` triples for `tile` at once, when the
    /// world can produce them exactly; `false` = use per-probe `tile_in`.
    fn tile_class_rows(
        &self,
        tile: i32,
        classes: &[String],
        out: &mut Vec<(i64, i64, String)>,
    ) -> bool {
        let _ = (tile, classes, out);
        false
    }
    /// What this turn's [触发结算]s have cost the player so far.
    fn paid_in_settle(&self) -> i32 {
        0
    }
    /// What `seat` paid other players during this turn's settles.
    fn paid_in_settle_by(&self, _seat: i32) -> i32 {
        0
    }
    /// A fresh rent quote from `payer` on `tile`, -1 = none.
    fn rent_quote(&mut self, _payer: i32, _tile: i32) -> i32 {
        -1
    }
    /// The scoped pay-factor product in milli (plan × open settles).
    fn pay_factor(&self) -> i32 {
        1000
    }
    /// Where the player stood when the turn started.
    fn turn_start_pos(&self, _player_id: i32) -> i32 {
        -1
    }
    /// Every face rolled this turn.
    fn turn_rolls(&self) -> Vec<i32> {
        Vec::new()
    }
    /// 「下次盖房时减免N（可溢出），盖房后减少1层」.
    fn set_build_discount(&mut self, _n: i32, _layers: i32) {}
    /// 「加盖房屋时半价」 -- 100 = full, 50 = half, 0 = free.
    fn set_build_cost_pct(&mut self, _pct: i32) {}
    /// The turn-start snapshot: starting square, whole keyed state map, the
    /// player's money and the board ownership arrays. The guest picks which
    /// keys to restore.
    fn turn_snapshot(&self, _player_id: i32) -> game_core::engine::TurnSnapshot {
        game_core::engine::TurnSnapshot {
            pos: -1,
            ..Default::default()
        }
    }
    /// Colour group (`TileData::group`; -1 for no tile).
    fn tile_group(&self, tile: i32) -> i32;
    /// The land price alone (cf. `buy_price`, which adds houses).
    fn tile_price(&self, tile: i32) -> i32;
    /// House count on the tile.
    fn houses_of(&self, tile: i32) -> i32;
    /// The house count a **rent** lookup reads (the counted value a
    /// 「房屋数视为…」 override may lift). Real houses are untouched.
    fn rent_houses_of(&self, tile: i32) -> i32 {
        self.houses_of(tile)
    }
    /// Set the tile's house count (house transfer effects).
    fn set_houses(&mut self, tile: i32, n: i32);
    /// Add (or remove, with negative `n`) houses; returns the new count.
    fn add_house(&mut self, tile: i32, n: i32) -> i32;
    /// Is the tile mortgaged? (1 = mortgaged.)
    fn mortgaged_of(&self, tile: i32) -> i32;
    /// Mortgage/redeem outright (transfer effects; no money moves).
    fn set_mortgaged(&mut self, tile: i32, v: i32);
    /// Hand a deed over outright (no money moves).
    fn set_owner(&mut self, tile: i32, player_id: i32);
    /// Undirected board-loop distance between two tiles.
    fn dist(&self, a: i32, b: i32) -> i32;
    /// Steps forward from `a` to `b` around the board loop.
    fn tile_forward(&self, a: i32, b: i32) -> i32;
    /// The nearest other present player(s) to `by`: every seat at the minimal
    /// distance, in seat order. `kind` is `card_sdk::abi::DistanceKind` --
    /// `Forward` skips a co-located seat, anything else measures the shorter
    /// way round.
    fn nearest(&self, by: i32, kind: i32) -> Vec<i32>;
    /// [`nearest`](Self::nearest), plus every present seat holding an instance
    /// whose prop `key` equals `by`, distance-then-seat ordered and
    /// deduplicated, the raw set first. `None` is the plain query.
    fn nearest_with_prop(&self, by: i32, kind: i32, key: Option<&str>) -> Vec<i32>;
    /// Next present player in direction `dir` (±1), or -1.
    fn neighbor(&self, player_id: i32, dir: i32) -> i32;
    /// Present players on a tile, minus `except` (-1 = none).
    fn players_on_count(&self, tile: i32, except: i32) -> i32;
    fn players_on_at(&self, tile: i32, except: i32, index: i32) -> i32;

    // -------------------------------------------------------------- players
    fn player_count(&self) -> i32;
    fn player_out(&self, player_id: i32) -> i32;
    fn others_count(&self, player_id: i32) -> i32;
    fn others_at(&self, player_id: i32, index: i32) -> i32;
    fn money(&self, player_id: i32) -> i32;
    /// Money in, logged with its reason. Returns what was gained.
    fn gain(&mut self, player_id: i32, amount: i32, src: Msg) -> i32;
    /// Money out (what the player could pay), logged.
    fn pay(&mut self, player_id: i32, amount: i32, src: Msg) -> i32;
    /// A **raw** money adjustment -- `money += delta`, no payment pipeline, no
    /// money-lock check, no `payAfter`. Positive is a gain, negative a loss.
    /// Logged with `log.gain` / `log.lose`. Returns the amount actually moved.
    /// 规则书 「不受其他任何效果影响」 (ONE OF US's 「被分享方资金直接增加」).
    fn adjust_money_raw(&mut self, player_id: i32, delta: i32, src: Msg) -> i32 {
        if delta >= 0 {
            self.gain(player_id, delta, src)
        } else {
            self.pay(player_id, -delta, src)
        }
    }

    /// Adopt the recorded pile state of an already-applied host request.
    /// The default keeps standalone host fixtures independent of engine replay.
    fn after_host(
        &mut self,
        _answer: usize,
        _condition: Option<&game_core::engine::World>,
        _after_money: Option<&[i32]>,
        _after_pos: Option<(i32, i32)>,
    ) {
    }
    /// Drop the pile checkpoint recorded for `answer`. A re-run that makes a
    /// different request **kind** at that slot supersedes the old request: the
    /// pass top has already rewound the piles to the drive start, which is the
    /// state the re-run's own writes replay from, so the old effect's pile half
    /// must not be laid back over it (a consumed `Draw` else hands the card out
    /// a second time). The default keeps standalone host fixtures independent
    /// of engine replay.
    fn drop_pile_checkpoint(&mut self, _answer: usize) {}
    /// Write a `World` checkpoint back (`HostJournalEntry::condition`, the
    /// request's pre-state). Worlds that carry no `World` keep the default.
    fn restore_from_world(&mut self, _from: &game_core::engine::World) {}
    /// Apply a recorded guest-state decrease (`GuestOverlay::apply`).
    fn apply_state_overlay(&mut self, _overlay: &game_core::engine::GuestOverlay) {}

    // ------------------------------------------------------------ hand/deck
    /// Draw `n` cards (reshuffles when needed). Returns drawn count.
    fn draw(&mut self, player_id: i32, n: i32) -> i32;
    /// Draw without the immediate hand-limit trim (「可超过上限」). Default:
    /// same as [`Self::draw`] -- a world without a hand limit behaves the same.
    fn draw_over(&mut self, player_id: i32, n: i32) -> i32 {
        self.draw(player_id, n)
    }
    /// Put one copy of `card` into `player_id`'s pile at `dest` (wire [`Dest`] code
    /// -- 0 graveyard, 1 hand, 2 field, 3 banished, 4 deck top, 5 deck bottom,
    /// 6 deck shuffle). Named-card counterpart of [`Self::send_to_dest`].
    /// `counted` marks a draw arrival (the `handChanged` listener's flag).
    fn add_to_dest(&mut self, player_id: i32, card: &str, dest: i32, counted: bool);
    /// Take one copy of `card` out of `player_id`'s `src` pile *without* sending it
    /// anywhere; returns whether it was there.
    fn take_card(&mut self, player_id: i32, card: &str, src: crate::CardPile) -> bool;
    /// Every card id in a player's `pile`, in pile order (the deck top first).
    fn cards_in(&self, player_id: i32, pile: crate::CardPile) -> Vec<String>;
    fn to_discard(&mut self, player_id: i32, card: &str);
    /// Turn up to `count` cards of `owner`'s deck into an inspection frame for
    /// `looker`; returns how many were held. Raises `inspected` per card.
    fn inspection_begin(&mut self, _looker: i32, _owner: i32, _count: i32, _public: bool) -> i32 {
        0
    }
    /// Close `player`'s innermost frame; returns what went back to the deck.
    fn inspection_end(&mut self, _player: i32, _shuffle: bool) -> i32 {
        0
    }
    /// Publish a pile to the table. `reason` is the log line shown with it.
    fn reveal_pile(&mut self, _player: i32, _pile: crate::CardPile, _reason: Msg) {}
    /// Publish one card to the table.
    fn reveal_card(&mut self, _player: i32, _card: &str, _reason: Msg) {}
    /// Copies of `card` in hand.
    fn hand_count(&self, player_id: i32, card: &str) -> i32;
    /// Total cards in hand.
    fn hand_size(&self, player_id: i32) -> i32;
    /// Copies of `card` in the discard pile.
    fn discard_count(&self, player_id: i32, card: &str) -> i32;
    /// Draw-pile size.
    fn deck_count(&self, player_id: i32) -> i32;
    /// Discard-pile size (all ids).
    fn discard_size(&self, player_id: i32) -> i32;
    /// One copy hand -> discard; 1 when it was held.
    fn discard_from_hand(&mut self, player_id: i32, card: &str) -> i32;
    /// Remove one copy of `card` from the hand in place (the attach routine's
    /// own pile move); `false` when it was not held.
    fn take_from_hand(&mut self, _player_id: i32, _card: &str) -> bool {
        false
    }
    /// A live instance of `card` with `player_id` that is not `except`.
    fn live_instance_of(&self, _player_id: i32, _card: &str, _except: i32) -> Option<i32> {
        None
    }
    /// Shuffle the hand and/or the discard pile into the draw pile.
    fn shuffle_into_deck(&mut self, player_id: i32, hand: bool, discard: bool) -> i32;

    // -------------------------------------------------------- field cards
    /// `WhyNotBuildOn` -- may this player build here? `true` = yes.
    fn can_build_on(&self, _player_id: i32, _tile: i32) -> bool {
        true
    }
    /// Is this placed card face-down? (Field filters ignore face-down cards.)
    fn card_face_down(&self, _player_id: i32, _card: &str) -> bool {
        false
    }
    /// Place a field card; returns the new instance's uid, which is what
    /// addresses it afterwards. The *name* is not an identity -- one player may
    /// hold several copies of the same card in play.
    fn place_card(&mut self, player_id: i32, card: &str, note: Msg) -> i32;
    /// Place the card **on a tile** rather than with its owner;
    /// `tile: -1` is [`Self::place_card`]. Returns the new instance's uid.
    fn place_card_on(&mut self, player_id: i32, tile: i32, card: &str, note: Msg) -> i32;
    /// Where this card goes when its effect finishes. `cause` is the
    /// transition's [`game_kinds::ZoneChangeCause`] code.
    fn set_dest(&mut self, dest: i32, cause: i32);
    /// [`Self::set_dest`] aimed at another player's pile: `to` is whose
    /// discard/hand/deck it lands in, for 「将此卡放入[使用者]弃卡区」 when
    /// [使用者] is not the one holding it.
    fn set_transfer_to_dest(&mut self, to: i32, dest: i32, cause: i32);
    /// Move the running instance to `dest` **now** rather than when its effect
    /// finishes -- for a card that must be gone before the rest of the effect
    /// runs (a move or a settle follows). Lands in its own owner's pile;
    /// returns the owner it left, or `None` when it was not in play.
    fn send_to_dest(&mut self, dest: i32, cause: i32) -> Option<i32>;
    /// [`Self::send_to_dest`] aimed at another player's pile: `to` is whose.
    fn transfer_to_dest(&mut self, to: i32, dest: i32, cause: i32) -> Option<i32>;
    /// Re-apply a host request to this body's **own view** when its answer is
    /// replayed from the log. The shell applied the request to the live world
    /// on the pass that paused; the re-run's guest copy has to show the same
    /// result, or a body that reads right after the call (`is_placed`, a
    /// counter on the moved row) sees the pre-request state and the replayed
    /// run diverges from the pass that paused. `answer` is the logged return
    /// value. Only zone requests need it -- a plain answer carries no world
    /// change.
    fn replay_host(
        &mut self,
        _req: &crate::host::HostRequest,
        _answer: i32,
        _condition: Option<&game_core::engine::World>,
    ) {
    }
    /// Take the *running* instance off the field; returns the owner it left
    /// (or -1). No locator: the instance is the one the run was dispatched for.
    fn unplace_card(&mut self) -> i32;
    /// Take a *named* card off the player's field.
    fn unplace_card_named(&mut self, _player_id: i32, _card: &str) -> bool {
        false
    }
    // -------------------------------------------------------- active events
    // (`docs/EVENTS.md`) The engine owns the event deck and the active list;
    // these are the rule body's handles on it. Defaults are no-ops so test
    // worlds need not implement them.
    /// Expire the active event `id` (`ctx::event_expire`): unbind its rule
    /// instance and file it away. `removed` = 「永久移除」 rather than
    /// 「放入事件弃牌」.
    fn event_expire(&mut self, _id: &str, _removed: bool) {}
    /// Is `id` active and face-up? (`ctx::event_is_active`.)
    fn event_is_active(&self, _id: &str) -> bool {
        false
    }
    /// Put `id` on the top of the event deck (`ctx::event_deck_push`); the end
    /// of the deck list is the top. `face_down` = 「背面朝上放置于事件牌堆顶部」.
    fn event_deck_push(&mut self, _id: &str, _face_down: bool) {}
    /// Take `id` out of the event deck / discard / active list for good
    /// (`ctx::event_banish`) -- 「从所有非衍生事件中选择3个移除」.
    fn event_banish(&mut self, _id: &str) {}
    fn is_placed(&self) -> i32;
    /// Where the *running* instance sits (-1 = with its owner / gone).
    fn self_tile(&self) -> i32 {
        -1
    }
    /// The board **slot** the running instance sits at (-1 = with its owner /
    /// gone). [`Self::self_tile`] is the tile standing there.
    fn self_position(&self) -> i32 {
        -1
    }
    /// The tile standing at board **slot** `position` (`position` itself when
    /// nothing is bound there) -- the engine's `tile_at` reader.
    fn tile_standing_at(&self, position: i32) -> i32 {
        position
    }
    /// Is any instance carrying a swap binding? Default `false` -- a fixture
    /// world answering the identity on [`Self::tile_standing_at`] is right to.
    fn has_swaps(&self) -> bool {
        false
    }
    /// The board slot tile `tile` currently stands at (`tile` itself when
    /// nothing is bound to it) -- the engine's `position_of_tile` reader.
    fn position_of_tile(&self, tile: i32) -> i32 {
        tile
    }
    /// How many *extra* instances lie on `tile` (the tile carries them, so the
    /// count is identity-keyed).
    fn tile_extra_count(&self, _tile: i32) -> i32 {
        0
    }
    /// The board slot instance `uid` sits at (`-1` with its owner / gone).
    /// Fixture worlds fall back to the stored tile.
    fn instance_position(&self, uid: i32) -> i32 {
        self.tile_at(uid)
    }
    /// The **governing tile** of instance `uid` -- the tile standing at its
    /// slot (`-1` with its owner, `-2` when gone). Source of CEL `card.tile`
    /// and of the dispatch narrowing.
    fn governing_tile_at(&self, uid: i32) -> i32 {
        let t = self.tile_at(uid);
        if t < 0 {
            t
        } else {
            self.tile_standing_at(self.instance_position(uid))
        }
    }
    fn set_self_tile(&mut self, _tile: i32) -> bool {
        false
    }
    fn self_face_down(&self) -> bool {
        false
    }
    fn set_self_face_down(&mut self, _on: bool, _cause: i32) -> bool {
        false
    }
    fn self_immune(&self) -> bool {
        false
    }
    fn set_self_immune(&mut self, _on: bool) -> bool {
        false
    }
    fn set_self_immune_except_owner(&mut self, _on: bool) -> bool {
        false
    }
    /// Ids of the player's placed field cards, in placement order.
    fn placed_cards(&self, _player_id: i32) -> Vec<String> {
        Vec::new()
    }
    /// Does this card's rule text mention `needle`? 「every card whose effects mention a named counter」.
    fn card_text_mentions(&self, _card: &str, _needle: &str) -> bool {
        false
    }
    /// Sheet tags of `card` ([主] / [手] / [特] / …). Default none.
    fn card_tags(&self, _card: &str) -> Vec<String> {
        Vec::new()
    }
    /// A named on-card pool on a placed card (generic; ruleset names the key).
    fn card_pool(&self, _player_id: i32, _card: &str, _name: &str) -> i32 {
        0
    }
    /// Add to a named on-card pool on a placed card; `max` caps (0 = uncapped).
    fn add_card_pool(
        &mut self,
        _player_id: i32,
        _card: &str,
        _name: &str,
        _n: i32,
        _max: i32,
    ) -> i32 {
        0
    }
    /// Every card instance on `player_id`'s field, as `(uid, id)` in placement
    /// order. The hook dispatch walks this so two copies of a card are two hooks.
    fn field_instances(&self, _player_id: i32) -> Vec<(i32, String)> {
        Vec::new()
    }
    /// Standing board-owned pseudo cards (mark owners and kin), as `(uid, id)`.
    fn mark_rule_instances(&self) -> Vec<(i32, String)> {
        Vec::new()
    }
    /// Standing board-owned status hosts (`status:*`), as `(uid, id)`. Same
    /// shape as [`Self::mark_rule_instances`]; collected last among field hooks.
    fn status_rule_instances(&self) -> Vec<(i32, String)> {
        Vec::new()
    }
    /// The named counter on the instance at `uid`.
    fn pool_at(&self, uid: i32, name: &str) -> i32 {
        self.counter_at(uid, name)
    }
    fn add_pool_at(&mut self, uid: i32, name: &str, n: i32, max: i32) -> i32 {
        self.add_counter_at(uid, name, n, max)
    }
    /// One declared property of the instance at `uid` (`FieldCard::props`,
    /// `card_sdk::abi::prop` keys). Default `0`.
    fn prop_at(&self, _uid: i32, _key: &str) -> i32 {
        0
    }
    fn set_prop_at(&mut self, _uid: i32, _key: &str, _value: i32) -> i32 {
        0
    }
    /// A declared property of the rule instance governing `tile`
    /// (`FieldCard::props`, `card_sdk::abi::prop` keys). This is what a card
    /// that bends a tile writes instead of an engine flag (`docs/TILES.md`):
    /// 「无法获取[the pass reward]」 arms `prop::NO_REWARD` on the tile's the start-square tile rule
    /// instance, （soyo） writes `prop::GROUP`, and so on. Reads the first
    /// instance on the tile that carries the key; a tile with no rule instance
    /// reads as the key's default (`0`).
    fn tile_prop(&self, _tile: i32, _key: &str) -> i32 {
        0
    }
    /// Tri-state [`Self::tile_prop`] (ABI-12): `-1` absent, `0` present and
    /// clear, `1` present and non-zero. Lets a ternary prop tell an explicit
    /// `0` from "nobody wrote it".
    fn tile_prop_state(&self, _tile: i32, _key: &str) -> i32 {
        -1
    }
    /// Write a [`Self::tile_prop`] on every rule instance governing `tile`.
    /// Returns the stored value. The **source** owns the arming and the
    /// disarming; the reader is the tile instance.
    fn set_tile_prop(&mut self, _tile: i32, _key: &str, _value: i32) -> i32 {
        0
    }
    /// Take the instance at `uid` off play into `destination` (a guest `Dest`
    /// code; `-1` = its own leave destination). Answers the owner it left.
    fn unplace_at(&mut self, _uid: i32, _destination: i32, _cause: i32) -> i32 {
        -1
    }
    /// The zone of an instance (a [`game_kinds::Zone`] wire code).
    fn zone_of(&self, _uid: i32) -> i32 {
        0
    }
    fn attachment_host(&self, _uid: i32) -> i32 {
        -1
    }
    fn attached_cards(&self, _host: i32) -> Vec<i32> {
        Vec::new()
    }
    fn created_cards(&self, _creator: i32) -> Vec<i32> {
        Vec::new()
    }
    fn earliest_owned_tile(&self, _player_id: i32) -> i32 {
        -1
    }
    fn instance_owner(&self, _uid: i32) -> i32 {
        -1
    }
    fn set_instance_owner(&mut self, _uid: i32, _owner: i32) -> bool {
        false
    }
    fn set_created_by_at(&mut self, _uid: i32, _creator: i32) -> bool {
        false
    }
    fn set_ineffective_at(&mut self, _uid: i32, _on: bool) -> bool {
        false
    }
    fn is_ineffective_at(&self, _uid: i32) -> bool {
        false
    }
    fn attach_card(&mut self, _host: i32, _card: &str, _cause: i32, _face_down: bool) -> i32 {
        -1
    }
    fn detach_card(&mut self, _uid: i32, _destination: i32, _cause: i32) -> i32 {
        -1
    }
    fn rehome_card(&mut self, _tile: i32, _owner: i32) -> bool {
        false
    }
    fn play_hand_card(&mut self, _player_id: i32, _card: &str) -> bool {
        false
    }
    fn tile_at(&self, _uid: i32) -> i32 {
        -2
    }
    fn set_tile_at(&mut self, _uid: i32, _tile: i32) -> bool {
        false
    }
    fn is_face_down_at(&self, _uid: i32) -> bool {
        false
    }
    /// See [`card_sdk::ctx::is_own_placement`]; `false` where the caller has no
    /// per-run placement ledger.
    fn is_own_placement(&self, _uid: i32) -> bool {
        false
    }
    fn set_face_down_at(&mut self, _uid: i32, _on: bool, _cause: i32) -> bool {
        false
    }
    fn is_immune_at(&self, _uid: i32) -> bool {
        false
    }
    fn set_immune_at(&mut self, _uid: i32, _on: bool) -> bool {
        false
    }
    /// 「不受除拥有此卡的玩家以外的玩家的效果影响」: `immune`, or the except-owner
    /// flavour with `by` not the instance's owner.
    fn is_immune_from_at(&self, _uid: i32, _by: i32) -> bool {
        false
    }
    fn set_immune_except_owner_at(&mut self, _uid: i32, _on: bool) -> bool {
        false
    }
    /// A named counter on the *running card instance*. Sugar over
    /// [`Self::counter`]; the ruleset names the key.
    fn self_pool(&self, name: &str) -> i32 {
        self.counter(name)
    }
    fn set_self_pool(&mut self, name: &str, n: i32) -> i32 {
        self.set_counter(name, n)
    }
    fn add_self_pool(&mut self, name: &str, n: i32, max: i32) -> i32 {
        self.add_counter(name, n, max)
    }

    /// One declared **property** of the running rule instance
    /// (`FieldCard::props`, `card_sdk::abi::prop` keys). Default `0`.
    fn self_prop(&self, key: &str) -> i32 {
        let _ = key;
        0
    }
    fn set_self_prop(&mut self, key: &str, value: i32) -> i32 {
        let _ = (key, value);
        0
    }

    // ------------------------------------------------------ marks & tokens
    // Named counters and their bound units (user ruling 2026-10-10).

    /// On-card named counter of the running instance.
    fn counter(&self, name: &str) -> i32 {
        let _ = name;
        0
    }
    fn set_counter(&mut self, name: &str, n: i32) -> i32 {
        let _ = (name, n);
        0
    }
    fn add_counter(&mut self, name: &str, n: i32, max: i32) -> i32 {
        let _ = (name, n, max);
        0
    }
    /// On-card named counter of the instance at `uid`.
    fn counter_at(&self, uid: i32, name: &str) -> i32 {
        let _ = (uid, name);
        0
    }
    fn add_counter_at(&mut self, uid: i32, name: &str, n: i32, max: i32) -> i32 {
        let _ = (uid, name, n, max);
        0
    }
    /// The instance's stored maximum for counter `name`; `0` = uncapped.
    fn counter_max_at(&self, uid: i32, name: &str) -> i32 {
        let _ = (uid, name);
        0
    }
    /// Store the maximum for counter `name` (`0` clears); returns the stored
    /// value.
    fn set_counter_max_at(&mut self, uid: i32, name: &str, max: i32) -> i32 {
        let _ = (uid, name);
        max
    }
    /// On-card named counter of a placed card (first copy).
    fn card_counter(&self, player_id: i32, card: &str, name: &str) -> i32 {
        let _ = (player_id, card, name);
        0
    }
    fn add_card_counter(
        &mut self,
        player_id: i32,
        card: &str,
        name: &str,
        n: i32,
        max: i32,
    ) -> i32 {
        let _ = (player_id, card, name, n, max);
        0
    }
    /// Bind `count` units of the running instance's counter `kind` to `tile`.
    /// `stack`: merge onto the first match, or always push a fresh row.
    /// Returns the mark row's uid (the new row's, or the merged row's), or
    /// `-1` when `count <= 0`.
    fn place_mark(
        &mut self,
        tile: i32,
        kind: &str,
        category: &str,
        owner: i32,
        src: i32,
        count: i32,
        note: Msg,
        fresh: bool,
    ) -> i32 {
        let _ = (tile, kind, category, owner, src, count, note, fresh);
        -1
    }
    /// Place **one** paired mark spanning tiles `a` and `b` (one row per tile,
    /// each row's `partner` naming the other). Place-or-refuse atomic: returns
    /// `false` and places nothing when either tile already carries a matching
    /// mark for that owner.
    fn place_mark_pair(
        &mut self,
        a: i32,
        b: i32,
        kind: &str,
        category: &str,
        owner: i32,
        src: i32,
        count: i32,
        note: Msg,
        fresh: bool,
    ) -> bool {
        let _ = (a, b, kind, category, owner, src, count, note, fresh);
        false
    }
    fn count_marks(&self, tile: i32, filter: &game_core::state::MarkFilter<'_>) -> i32 {
        let _ = (tile, filter);
        0
    }
    fn bump_mark(
        &mut self,
        tile: i32,
        filter: &game_core::state::MarkFilter<'_>,
        delta: i32,
    ) -> i32 {
        let _ = (tile, filter, delta);
        0
    }
    fn remove_marks(&mut self, tile: i32, filter: &game_core::state::MarkFilter<'_>) -> i32 {
        let _ = (tile, filter);
        0
    }
    fn mark_src_at(&self, tile: i32, filter: &game_core::state::MarkFilter<'_>) -> i32 {
        let _ = (tile, filter);
        -1
    }
    fn mark_instance_at(&self, tile: i32, filter: &game_core::state::MarkFilter<'_>) -> i32 {
        let _ = (tile, filter);
        -1
    }
    /// Partner tile of the first matching mark on `tile`, or -1.
    fn mark_partner(&self, tile: i32, filter: &game_core::state::MarkFilter<'_>) -> i32 {
        let _ = (tile, filter);
        -1
    }
    /// The marked tile of the row at `uid`, or -1 when no such row.
    fn mark_tile_by_uid(&self, uid: i32) -> i32 {
        let _ = uid;
        -1
    }
    /// Drop the exact mark row at `uid`. Returns whether that row was present.
    fn remove_mark_by_uid(&mut self, uid: i32) -> bool {
        let _ = uid;
        false
    }
    /// Units of the running instance's counter `name` held by `player_id`.
    fn count_held(&self, name: &str, player_id: i32) -> i32 {
        let _ = (name, player_id);
        0
    }
    fn add_held(&mut self, name: &str, player_id: i32, n: i32, max: i32) -> i32 {
        let _ = (name, player_id, n, max);
        0
    }
    /// Name-keyed held count (any owner).
    fn count_held_name(&self, name: &str, player_id: i32) -> i32 {
        self.count_held(name, player_id)
    }
    /// Name-keyed held write. `max` is the live ceiling (`0` = uncapped /
    /// leave any stored ceiling alone). `instance` stamps or rebinds the
    /// owning card instance (`< 0` keeps an existing row's owner).
    fn set_held_name(&mut self, name: &str, player_id: i32, v: i32, max: i32, instance: i32) {
        let _ = (name, player_id, v, max, instance);
    }
    /// Live ceiling on the held row (`0` = uncapped / undeclared).
    fn held_max(&self, player_id: i32, name: &str) -> i32 {
        let _ = (player_id, name);
        0
    }
    fn move_units(
        &mut self,
        name: &str,
        from_tile: i32,
        from_player: i32,
        to_tile: i32,
        to_player: i32,
        n: i32,
    ) -> i32 {
        let _ = (name, from_tile, from_player, to_tile, to_player, n);
        0
    }
    /// The running instance's `FieldCard::uid`.
    fn self_uid(&self) -> i32 {
        -1
    }
    /// The world-snapshot keys and the uids that took them (`-1` = no instance:
    /// a hand play). World-snapshot ownership is cleanup bookkeeping, so a
    /// world implementation that has no snapshots may leave it empty.
    fn snapshot_owners(&self) -> Vec<(i32, Vec<i32>)> {
        Vec::new()
    }
    /// Record `uid` as a further owner of snapshot `key` (the instance a hand
    /// play placed, which its own hooks run as -- design G10 §7.6).
    fn add_snapshot_owner(&mut self, _key: i32, _uid: i32) {}

    /// Pin the running instance's uid (message dispatch: the handler runs as
    /// the receiver, not as a fresh nested card).
    fn set_self_uid(&mut self, uid: i32) {
        let _ = uid;
    }
    /// Names of the player's non-zero counters whose name starts with `prefix`.
    fn held_names(&self, _player_id: i32, _prefix: &str) -> Vec<String> {
        Vec::new()
    }
    /// Legacy name-keyed token read.
    fn held_count(&self, player_id: i32, name: &str) -> i32 {
        self.count_held_name(name, player_id)
    }
    fn set_held(&mut self, player_id: i32, name: &str, value: i32, max: i32) {
        self.set_held_name(name, player_id, value, max, -1);
    }
    fn add_held_by_name(&mut self, player_id: i32, name: &str, n: i32, max: i32) -> i32 {
        self.add_held(name, player_id, n, max)
    }

    // ---------------------------------------------------------- keyed state
    /// Dumb keyed storage: `{value, min, max, expires}` items. The engine holds
    /// them and enforces nothing (see [`game_core::state::StateVar`]) -- which
    /// keys mean what, and what their caps are, belongs to whoever uses them.
    /// The named accessors below (status layers, named counters, `slot`, ...) are sugar over
    /// this, not the other way round.
    fn state_var(&self, player_id: i32, key: &str) -> game_core::state::StateVar;
    fn state_get(&self, player_id: i32, key: &str) -> i32;
    /// Every `(key, value)` on this seat. Used to build a gate window without
    /// naming keys.
    fn state_pairs(&self, _player_id: i32) -> Vec<(String, i32)> {
        Vec::new()
    }
    /// Declare the generic state-flag bits for a key (see
    /// [`game_core::state::state_flag`]).
    fn state_set_flags(&mut self, player_id: i32, key: &str, flags: u8);
    /// The bound a consumer may enforce. 0 when none has been mandated.
    fn state_min(&self, player_id: i32, key: &str) -> i32;
    fn state_max(&self, player_id: i32, key: &str) -> i32;
    fn state_expires(&self, player_id: i32, key: &str) -> Option<game_core::state::Tick>;
    /// Write `value` raw. Deliberately not clamped to `min`/`max`.
    fn state_set(&mut self, player_id: i32, key: &str, value: i32) -> i32;
    /// Add `delta` raw. No clamping, no logging.
    fn state_add(&mut self, player_id: i32, key: &str, delta: i32) -> i32;
    /// Declare the bounds a consumer may enforce. Stored, not applied.
    fn state_set_bounds(&mut self, player_id: i32, key: &str, min: i32, max: i32);
    /// Declare when this counter wears off.
    fn state_set_expires(
        &mut self,
        player_id: i32,
        key: &str,
        expires: Option<game_core::state::Tick>,
    );
    /// Tick every timed counter whose expiry is due; `(key, left)` for each.
    fn tick_state(&mut self, player_id: i32, when: game_core::state::Tick) -> Vec<(String, i32)>;

    // -------------------------------------------------- per-player slots (V)
    /// A free-form counter. Sugar over the keyed state.
    fn slot(&self, player_id: i32, key: &str) -> i32 {
        
        self.state_get(player_id, key)
    }
    fn set_slot(&mut self, player_id: i32, key: &str, value: i32) {
        self.state_set(player_id, key, value);
    }
    fn inc_slot(&mut self, player_id: i32, key: &str, n: i32) -> i32 {
        self.state_add(player_id, key, n)
    }

    // ------------------------------------------------------- status pots
    /// The uid of `player_id`'s **group-skill field instance** (`skill:<group>:
    /// <skill>`, `FieldCard::group_skill`), or -1 when the player has none. This
    /// is the the group-skill counter holder -- see [`Self::group_pool`].
    fn group_skill_uid(&self, _player_id: i32) -> i32 {
        -1
    }
    /// The uid of `player_id`'s **persona-skill field instance**
    /// (`skill:<persona>:<skill>`, not `group_skill`), or -1 when the player has
    /// none. This is the owner of that seat's skill counters (火罐).
    fn persona_skill_uid(&self, _player_id: i32) -> i32 {
        -1
    }
    /// A named pool on the player's group-skill field instance
    /// ([`Self::group_skill_uid`]). 0 when there is no group skill; a write
    /// with no group skill is a no-op. The same pool every group skill and
    /// every card that names that pool reads and writes.
    fn group_pool(&self, player_id: i32, name: &str) -> i32 {
        let uid = self.group_skill_uid(player_id);
        if uid < 0 {
            0
        } else {
            self.pool_at(uid, name)
        }
    }
    /// Sum of every named counter on the group-skill instance (the generic
    /// "group pool" total when the ruleset uses one counter).
    fn group_pool_total(&self, player_id: i32) -> i32 {
        let uid = self.group_skill_uid(player_id);
        if uid < 0 {
            0
        } else {
            self.counter_names_at(uid)
                .into_iter()
                .map(|n| self.pool_at(uid, &n))
                .sum()
        }
    }
    /// Non-zero named counters on the instance at `uid`.
    fn counter_names_at(&self, _uid: i32) -> Vec<String> {
        Vec::new()
    }
    /// Add to that instance's named pool. `max` > 0 clamps, `max` = 0 is
    /// uncapped (exactly as [`Self::add_pool_at`]); returns the new count, or 0
    /// when the player has no group skill.
    fn add_group_pool(&mut self, player_id: i32, name: &str, n: i32, max: i32) -> i32 {
        let uid = self.group_skill_uid(player_id);
        if uid < 0 {
            0
        } else {
            self.add_pool_at(uid, name, n, max)
        }
    }
    /// [`Self::add_group_pool`] tagged as a reshuffle-time add
    /// (「只有洗牌时可以…添加奇迹水晶」): the write is the same; a real host
    /// also tags the visible outcome with the reshuffle source.
    fn add_group_pool_shuffled(&mut self, player_id: i32, name: &str, n: i32, max: i32) -> i32 {
        self.add_group_pool(player_id, name, n, max)
    }
    // -------------------------------------------- skill / group attachments
    // Group attachments on a placed card, and the bound group skill
    // (the first in placement order, [`Self::group_skill_uid`]) and the persona
    // skill are named; `group_skills` lists every group attachment, including the
    // 「take」ed `extra` copies.
    /// Rule id of the player's bound **group skill** (`skill:<group>:<skill>`).
    fn group_skill_id(&self, player_id: i32) -> Option<String> {
        let uid = self.group_skill_uid(player_id);
        if uid < 0 {
            None
        } else {
            self.field_instances(player_id)
                .into_iter()
                .find(|(u, _)| *u == uid)
                .map(|(_, id)| id)
        }
    }
    /// Rule id of the player's **persona skill** (`skill:<persona>:<skill>`).
    fn persona_skill_id(&self, _player_id: i32) -> Option<String> {
        None
    }
    /// The player's persona **name** -- the spelling [`Self::persona_is`]
    /// matches. Defaults to the owner component of the persona skill id
    /// (`skill:<persona>:<skill>`; neither name contains `:` in the shipped
    /// data); override with the direct lookup where one exists.
    fn persona_name(&self, player_id: i32) -> Option<String> {
        self.persona_skill_id(player_id)
            .and_then(|id| skill_id_owner(&id))
    }
    /// The player's group **name** -- the spelling [`Self::in_group`] matches.
    /// Defaults to the owner component of the group skill id
    /// (`skill:<group>:<skill>`); override with the direct lookup where one
    /// exists.
    fn group_name(&self, player_id: i32) -> Option<String> {
        self.group_skill_id(player_id)
            .and_then(|id| skill_id_owner(&id))
    }
    /// Every group-skill attachment on the player's field, as
    /// `(uid, rule id, extra)` in placement order. `extra` is a 「take」ed copy.
    fn group_skills(&self, _player_id: i32) -> Vec<(i32, String, i32)> {
        Vec::new()
    }
    /// Attach a group-skill instance to a player's field.
    /// Returns the new uid, or -1 when refused (not a group skill, player gone,
    /// or 「group-skill card effects do not stack」 -- an attachment of the same id is
    /// already there).
    fn add_group_skill(&mut self, _player_id: i32, _id: &str, _extra: bool) -> i32 {
        -1
    }
    /// Dumb add of `n` to a named counter; returns how many landed. The name is
    /// data. Cap / partial-gain policy lives in the rules-layer kernel.
    fn gain_marker(&mut self, player_id: i32, name: &str, n: i32, reason: Msg) -> i32;
    /// Legacy layered write (kind id → key). Prefer the split form:
    /// `gate` + `state_add` + [`Self::raise_after`].
    fn apply_abnormal(&mut self, player_id: i32, kind: i32, n: i32, to: i32);
    /// Queue a post-commit raise whose wire event name is caller-supplied
    /// data (the ruleset owns the vocabulary).
    fn raise_after(&mut self, _player_id: i32, _name: &str, _value: i32) {}
    /// Set this turn's main-move latch (`locked != 0` skips; `0` releases).
    /// Turn-flow, not status policy -- the move-gate host drives it.
    fn skip_main_move(&mut self, player_id: i32, locked: i32);
    /// [`Self::skip_main_move`] with `locked = 0`.
    fn clear_move_skip(&mut self, player_id: i32) {
        self.skip_main_move(player_id, 0);
    }
    fn give_extra_turn(&mut self, player_id: i32);
    /// End this player's turn now (generic auto-skip latch). `turn_start`
    /// honors it after the `turnStartBefore` / `turnStart` raises.
    fn end_turn_now(&mut self, player_id: i32);
    /// Teleport with the move's `main` flag named (no abnormal window). The
    /// engine runs the full move tail (`moveBefore` / [pass] / overlap /
    /// `moveAfter`); `settles` gates only the settle stages.
    fn teleport_as(&mut self, player_id: i32, tile: i32, settles: i32, is_main_move: i32);
    /// Like [`Self::log`], but the event carries `kind` (e.g. `"status"`)
    /// instead of the default `"text"`.
    fn log_as(&mut self, player_id: i32, kind: &str, msg: Msg);
    /// May this player act at all? Not out, with the act and on-board gates open.
    fn can_pay(&self, player_id: i32) -> i32;
    /// May this player still take the main move? 0 = available, 1 = not your
    /// turn, 2 = already moved, 3 = cannot move this turn. The spent read is
    /// against the running activation, so a replayed routine that already
    /// drove its own move does not read as spent.
    fn cant_move(&self, player_id: i32) -> i32 {
        self.cant_move_from(player_id, self.trigger().activation_ordinal)
    }
    /// [`Self::cant_move`] for a named activation: a move that same
    /// activation already drove does not read as spent.
    fn cant_move_from(&self, player_id: i32, activation_ordinal: i32) -> i32;
    /// Spend `n` of a named counter; 1 when the player had enough. The name is
    /// data; the spent-raise carries the name.
    fn spend_marker(&mut self, player_id: i32, name: &str, n: i32, reason: Msg) -> i32;
    /// Whose turn (-1 when none).
    fn turn_player(&self) -> i32;
    /// Current round number.
    fn round_no(&self) -> i32;
    /// `round * 100 + turn + 1` (once-per-turn latches).
    fn turn_key(&self) -> i32;
    /// Is the player's persona exactly `name`?
    fn persona_is(&self, player_id: i32, name: &str) -> i32;
    /// Replace the player's persona **name** -- the spelling [`Self::persona_is`]
    /// matches. Does not rebind skills; the caller swaps the persona skill
    /// separately (Two-in-One 「替换为sumimi的另一名角色」).
    fn set_persona(&mut self, player_id: i32, name: &str);
    /// The cosmetic skins of the player's character (ABI-09): every roster
    /// persona sharing their base character (`variant_of`), the current one
    /// excluded. Empty on a world without roster data.
    fn persona_skins(&self, player_id: i32) -> Vec<String> {
        let _ = player_id;
        Vec::new()
    }
    /// Does this player's persona belong to group `name`?
    fn in_group(&self, player_id: i32, name: &str) -> i32;

    // ------------------------------------------------- board & movement
    /// The the flat deed rent multiplier right now.
    fn rent_unit_mult(&self) -> i32;
    /// Nudge the the flat deed multiplier; returns the new value.
    fn add_rent_unit_bonus(&mut self, n: i32) -> i32;
    /// Move a player without settling (`settles: false`).
    fn teleport_to(&mut self, player_id: i32, tile: i32);

    // ---------------------------------------------------------- trigger
    fn trigger(&self) -> Trigger;
    /// Card bodies currently running, innermost last: `(card id, raise uid)`.
    /// Empty on a world that has no stack.
    fn resolving(&self) -> Vec<(String, i32)> {
        Vec::new()
    }
    /// The card whose entry is running (`""` when none) -- the frame's key
    /// next to [`Self::self_uid`].
    fn current_card(&self) -> &str {
        ""
    }
    fn set_trigger_move_roll(&mut self, roll: i32);
    fn set_trigger_value(&mut self, value: i32);
    /// Redirect the payee of a pending pay (`PayCtx.to`); -1 = the bank.
    fn set_trigger_target(&mut self, to: i32);
    /// Rewrite the pending payment's kind (guest `pay_kind` code).
    fn set_trigger_pay_kind(&mut self, _kind: i32) {}
    /// Rewrite the pending payment's shape (guest `pay_shape` code). Answers
    /// whether it was honoured -- a write after the first share leg is not.
    fn set_trigger_pay_shape(&mut self, _shape: i32) -> bool {
        false
    }
    /// The innermost open settle's tile (`settle.tile`), -1 outside one.
    fn settle_tile(&self) -> i32 {
        -1
    }
    /// The settle's terminal outcome (`settle.outcome`), -1 outside `tileResolved`.
    fn settle_outcome(&self) -> i32 {
        -1
    }
    /// Negate the trigger's effect (`trigger.Cancelled = true`).
    fn set_trigger_cancelled(&mut self);
    /// The `abnormalChoice` holder's yes: let the received abnormal land.
    fn set_trigger_abnormal_allowed(&mut self);
    /// Yu-Gi-Oh's *negate the effect*: the link happened, but settles to nothing.
    fn set_trigger_negate_effect(&mut self);
    /// Take one recipient out of settlement; the effect still settles for the rest.
    fn set_trigger_spare(&mut self, seat: i32);
    /// Append a declared effect to the current chain link, naming its recipient
    /// now -- at declaration, not at settlement. `kind` is the `TriggerKind`
    /// wire **spelling**.
    fn declare_trigger_effect(&mut self, kind: &str, target: i32, from: i32, tile: i32, value: i32);
    fn trig_card_is(&self, id: &str) -> i32;
    /// Also the generic `set_price` on a buy trigger.
    fn set_trigger_price(&mut self, v: i32);
    fn set_trigger_deal_owner(&mut self, v: Option<game_kinds::Payee>);
    fn set_trigger_deal_houses(&mut self, v: Option<i32>);
    fn set_trigger_deal_mortgaged(&mut self, v: i32);
    /// A `BuyGate` refusal's reason key, shown instead of a bare cancel.
    fn set_trigger_reason(&mut self, reason: &str);
    /// 真奈 join: the seat self-targeted effects of counters answering this
    /// link are redirected to (「改为你」). `None` outside a join.
    fn trigger_join_redirect(&self) -> Option<i32> {
        self.trigger().join_redirect
    }
    /// 真奈 join: mark that a joiner used the redirect (shielded the target).
    fn set_trigger_join_used(&mut self) {}
    /// The join window on the current link, when one is open.
    fn trigger_join(&self) -> Option<TriggerJoin> {
        self.trigger().join
    }
    /// 真奈 join: the running joiner shields the opener (idempotent).
    fn set_trigger_join_shield(&mut self) {
        self.set_trigger_join_used();
    }
    /// 真奈 join: record the designation the running joiner named.
    fn set_trigger_join_designation(&mut self, seat: i32) {
        let who = self.trigger().player_id;
        let Some(mut j) = self.trigger().join else {
            return;
        };
        if let Some(k) = j.seats.iter().position(|&s| s == who) {
            j.designated[k] = seat;
        }
    }
    /// The [反击] declarations of the current turn (`countered_by_this_turn`).
    fn counteracted_records(&self) -> Vec<game_core::engine::CounteractRecord> {
        Vec::new()
    }
    /// The most recent completed card play by a seat **other than** `seat`
    /// whose effect placed nothing on the field -- the copy source of
    /// `copies_previous` (mortis, design G06 §2.15). `None` when there is none.
    fn copy_source_card(&self, seat: i32) -> Option<String> {
        let _ = seat;
        None
    }

    // ----------------------------------------------- turn plan & scheduling
    // Defaults are no-ops so test worlds need not implement them.

    /// Call the running card's `On::Schedule(entry)` for `player_id` at a turn
    /// end: this turn's end, or -- `next_of_player` -- the end of `player_id`'s next
    /// turn (「你的下回合结束时」). `entry` names which Schedule entry to run;
    /// an unknown / unmatching id is a no-op.
    fn schedule_turn_end(
        &mut self,
        _player: i32,
        _next_of_player: bool,
        _early: bool,
        _entry: &str,
    ) {
    }
    /// `player_id`'s money cannot drop this turn.
    fn set_no_money_loss(&mut self, _player: i32) {}
    /// This turn's main-move roll (a fixed face, not a dice table).
    fn set_fixed_roll(&mut self, _n: i32, _source: i32) {}
    /// The fixed main-move roll, or -1 when none is set.
    fn fixed_roll(&self) -> i32 {
        -1
    }
    /// `player_id`'s next main move walks exactly `n` steps.
    fn set_next_steps(&mut self, _player: i32, _n: i32) {}
    /// Steps this turn's main move walked (0 = none).
    fn turn_main_steps(&self) -> i32 {
        0
    }
    /// Did an abnormal land during this turn's main move (the move latch)?
    fn turn_move_abnormal(&self) -> bool {
        false
    }
    /// Did the in-flight payment reach its `PaySplitAt` stage
    /// (`trigger::pay_split_ran`, NFO-CANCEL-01)?
    fn pay_split_ran(&self) -> bool {
        false
    }
    /// 「打出此卡的回合…」: the turn's dice-immunity flag.
    fn turn_dice_immune(&self) -> bool {
        false
    }
    /// Set the turn's dice-immunity flag; answers its previous value.
    fn set_turn_dice_immune(&mut self, _on: bool) -> bool {
        false
    }
    /// Move a named counter's advertised cap; returns the new cap. Storage
    /// only -- the pull-under is the rules-layer kernel's job. The name is data.
    fn add_marker_max(&mut self, player: i32, name: &str, n: i32) -> i32;
    /// Make `id` the running card for a nested `play_card`: a **fresh** instance
    /// a fresh instance, with a fresh `Dest`. The uid goes to -1 rather than being
    /// inherited -- otherwise the inner run would read the *outer* instance's
    /// named counters under its own name, which is not what "the inner card runs as
    /// itself" means. Returns what to hand back to [`Self::leave_card`]:
    /// `(card, dest, dest_to, uid)`.
    fn enter_card(&mut self, _id: &str) -> (String, i32, Option<i32>, i32) {
        (String::new(), 0, None, -1)
    }
    /// Restore the outer card after a nested `play_card`; returns the inner
    /// card's `Dest`. (The inner card's transfer target is not carried out --
    /// only the dest -- so a nested card that names another player's pile
    /// should use [`Self::transfer_to_dest`] to land there itself.)
    fn leave_card(&mut self, _saved: (String, i32, Option<i32>, i32)) -> i32 {
        0
    }
    /// Open a nested **invocation** of `id` with the target instance
    /// `instance` (or -1). This is [`Self::enter_card`] plus two facts the
    /// invoked body runs on: `current_uid` becomes the target instance and the
    /// trigger card payload is replaced by the invoked card (restored by
    /// [`Self::leave_invoke`]). Returns the caller frame.
    fn enter_invoke(&mut self, _id: &str, _instance: i32) -> InvokeSaved {
        InvokeSaved::default()
    }
    /// Restore the caller's frame after a nested invocation; returns the inner
    /// body's `Dest` (moving the target is the caller's job, I6).
    fn leave_invoke(&mut self, _saved: InvokeSaved) -> i32 {
        0
    }

    /// Whether `player_id` is mid-abnormal-move this turn.
    fn abnormal_count(&self, _player: i32) -> i32 {
        0
    }
    /// Where `player_id` stood before their first abnormal landing this turn;
    /// `-1` = none. 「回到起始地点」 restores from here.
    fn abnormal_origin(&self, _player: i32) -> i32 {
        -1
    }
    /// Whether `player_id` was named as a designate target this play.
    fn targeted_count(&self, _player: i32) -> i32 {
        0
    }
    /// 「当前回合内你每获得过一次资金」 -- money-ins for `player_id` this turn.
    fn gains_this_turn(&self, _player: i32) -> i32 {
        0
    }
    /// 「本回合开始后…失去资金的总额」 -- money `player_id` actually lost since
    /// their own turn started (ABI-11; zeroed at that turn start).
    fn losses_this_turn(&self, _player: i32) -> i32 {
        0
    }
    /// The **static targeting query**: which players the play being resolved
    /// (by `player_id`) designates (card `Targeting` + other players).
    /// Empty when the play names nobody.
    fn designations(&self, _player_id: i32) -> Vec<i32> {
        Vec::new()
    }
    /// The rest land.
    fn cancel_designation(&mut self, _seat: i32) {}
    /// Is `seat`'s designation on the play being resolved cancelled?
    fn designation_cancelled(&self, _seat: i32) -> bool {
        false
    }
    /// The tile `id` is bound to on `player_id`'s field (-1 = not on a tile), or -2
    /// when the player has no such card in play.
    fn placed_tile(&self, _player: i32, _id: &str) -> i32 {
        -2
    }
    /// Which of the play's tagged `ctx::n` numbers the group skill doubled, or -1.
    fn play_doubled(&self) -> i32 {
        -1
    }

    /// Arm the doubling for the run in progress. A third party -- the start square's
    /// group skill -- sets this on the *playing* card's context, which is why it
    /// is a setter on the shared world rather than a field the card owns.
    /// Default no-op so test worlds need not implement it.
    fn set_play_doubled(&mut self, n: i32) {
        let _ = n;
    }

    // ----------------------------------------- movement shaping (TurnCtx.plan)
    // Defaults are no-ops so test worlds need not implement them.
    //
    // What lives here is the move's own plan/geometry plus what a card shapes.
    // Deliberately *not* here, and why:
    //   - `by` / `forced` -- who imposed the move: a property of the trigger,
    //     which the counteraction already sees (`Trigger.by_card`).
    //   - `first_roll` -- history; the trigger's `value` at the `roll` point.
    //   - `roll_text` / `part_text` / `extra_text` -- presentation; the roll
    //     builds a `Msg` for its log line.
    //   - `heat` -- hardcoded card content (the 超燃甩头 event); the card does
    //     `add_extra_dice(1, 6, ...)`.
    //   - `more_steps` -- a queued follow-up walk, same store as `next_steps`.
    //   - `fixed_roll` -- the queue lives on TurnCtx; it seeds the plan.
    //   - `pay_factor` / `rent_factor` -- payment scalars: they act in the
    //     payment step, which also runs outside a move.
    //   - `settle_tile` -- the settle target is where the walk stops, so
    //     `stop_at` already names it.
    //   - `no_build` -- folded into `can_build = false`; one flag is enough.
    /// The planned length; keeps the sign of a reverse walk.
    fn set_steps(&mut self, _v: i32) {}
    /// A card has claimed the move at the pre-dice pass; later offers at the
    /// same pass stand down. One-shot -- the engine clears it with the move.
    fn set_plan_claimed(&mut self) {}
    /// Has any card claimed this move? `false` outside a move.
    fn plan_claimed(&self) -> bool {
        false
    }
    /// The card whose printed surface the instance at `uid` runs (its own card
    /// when unmarked); `None` when it is not in play.
    fn effective_card_at(&self, _uid: i32) -> Option<String> {
        None
    }
    /// Name another card's surface for this instance; `""` clears. `false`
    /// when `uid` is not in play.
    fn set_effective_card_at(&mut self, _uid: i32, _card: &str) -> bool {
        false
    }
    /// 「上一名玩家代替进行此次投掷」 (幻觉来了) -- attribute the roll to another
    /// seat. Shown on the log line as 「by」; the move still belongs to the
    /// original player (and 「影响投掷的效果服从于原本进行投掷的玩家」).
    fn set_roller(&mut self, _v: Option<game_kinds::Seat>) {}
    /// Walk backwards.
    fn set_reverse(&mut self, _v: bool) {}
    /// A negative roll walks backwards instead of clamping to 0.
    fn set_signed(&mut self, _v: bool) {}
    /// Force the walk to stop on this tile; `None` clears.
    fn set_stop_at(&mut self, _v: Option<game_kinds::Tile>) {}
    /// Only odd (1) / even (0) tiles count; -1 either.
    fn set_parity(&mut self, _v: i32) {}
    /// Settle where the walk lands. Clear it for 「不触发结算」.
    fn set_settles(&mut self, _v: bool) {}
    /// How the move gets there (0 = walk, 1 = teleport).
    fn set_kind(&mut self, _v: i32) {}
    /// The teleport's destination; `None` derives it from the roll.
    fn set_teleport_to(&mut self, _v: Option<game_kinds::Tile>) {}
    /// Did the walk stop before its full length? The walk loop sets it.
    fn move_stopped(&self) -> bool {
        false
    }
    /// The tile the walk begins on instead of the player's own; `None` for the player.
    fn set_start(&mut self, _v: Option<game_kinds::Tile>, _reason: &str) {}
    /// Extra steps added mid-walk (the walk grows as it runs).
    fn set_extra_steps(&mut self, _v: i32) {}
    /// Add to the extra steps (signed).
    fn add_extra_steps(&mut self, _v: i32) {}
    /// Drop a fixed step count so the next move rolls.
    fn clear_steps(&mut self) {}
    /// A forced move (not the main move unless `main_override`).
    fn set_forced(&mut self, _v: bool) {}
    /// 「视为主要移动」.
    fn set_main_override(&mut self, _v: bool) {}
    /// This teleport replaces the pending walk.
    fn void_walk(&mut self) {}
    /// Clear [`Self::void_walk`] again (a refused replacement re-arms the walk,
    /// `spec/abi/G04-move-plan.md` §4.4).
    fn clear_void_walk(&mut self) {}
    /// The planned teleport destination, -1 when none.
    fn move_planned_teleport(&self) -> i32 {
        -1
    }
    /// The plan half of the pay factor, milli.
    fn move_pay_factor(&self) -> i32 {
        1000
    }
    /// The move's rent factor, milli.
    fn move_rent_factor(&self) -> i32 {
        1000
    }
    fn move_effective_steps(&self) -> i32 {
        0
    }
    fn move_forced(&self) -> bool {
        false
    }
    fn trig_move_rolled(&self) -> bool {
        false
    }
    fn trig_move_effective_steps(&self) -> i32 {
        0
    }
    fn nearest_tile_on_axis(&self, _tile: i32, _axis: i32) -> i32 {
        -1
    }
    fn farthest_tile_on_axis(&self, _tile: i32, _axis: i32) -> i32 {
        -1
    }
    /// Floor applied to the final face (unsigned rolls only).
    fn set_min_roll(&mut self, _v: Option<i32>) {}
    /// The landing cannot be bought (「该次传送不可进行地契购买」).
    fn set_no_buy(&mut self, _v: bool) {}
    /// The landing cannot be built on.
    /// Passing the start square pays nothing on this walk.
    /// Replace the starting dice (default 1d20). `sides == 0` is a flat `count`.
    fn set_base_dice(&mut self, _count: i32, _sides: i32, _reason: &str) {}
    /// Drop every extra die another effect added to the plan.
    fn clear_dice(&mut self) {}
    /// Add one more die group to the starting dice.
    fn add_base_dice(&mut self, _count: i32, _sides: i32, _reason: &str) {}
    /// Add an extra die group to the roll.
    fn add_extra_dice(&mut self, _count: i32, _sides: i32, _reason: &str) {}
    /// Settle on this tile instead of the landing; -1 clears.
    fn set_settle_tile(&mut self, _v: i32) {}
    /// Scale money paid for this walk. Milli-units (500 = x0.5).
    fn set_pay_factor(&mut self, _v: i32) {}
    /// Compose a pay factor into a scope (`pay_factor_scope` code).
    fn multiply_pay_factor(&mut self, _milli: i32, _scope: i32) {}
    /// Scale rent paid for this walk, same units.
    fn set_rent_factor(&mut self, _v: i32) {}
    /// May this move build where it lands. `set_no_build` is the inverse
    /// fold (HOST-08).
    fn set_can_build(&mut self, _v: bool) {}
    /// The landing cannot be built on. Folded into `set_can_build(!on)` --
    /// one flag is enough. HOST-08.
    fn set_no_build(&mut self, v: bool) {
        self.set_can_build(!v);
    }
    /// May build away from the landing (`plan.build_anywhere`). HOST-08.
    fn set_build_anywhere(&mut self, _v: bool) {}
    /// Settle this walk as if landing on the 「the agent tile」.
    fn set_settle_as_agent(&mut self, _v: bool) {}
    /// 「使你的下次主要移动结果对那些玩家一起执行」 -- record a follower of the
    /// move being planned (the lead / follow pairing). After the mover settles
    /// the engine replays this move's result for each follower, in the order
    /// they were added.
    fn plan_add_follower(&mut self, _player_id: i32) {}
    /// A queued second walk, in steps.
    fn set_more_steps(&mut self, _v: i32) {}
    /// Card-owned per-move state (charge-roll counters etc.).
    fn set_tag(&mut self, _key: &str, _v: i32) {}
    /// v78: host-supplied recorded roll for a Filter body (`None` = none).
    fn recorded_roll(&self) -> Option<i32> {
        None
    }
    /// Roll the plan's direction die from the world RNG, record the face and
    /// aim the walk by its parity (odd = reverse; C-Q47). W3-KAORU-02.
    fn set_direction_dice(&mut self, _count: i32, _sides: i32) {}
    /// The direction face rolled for this raise (`None` = no direction die).
    fn direction_roll(&self) -> Option<i32> {
        None
    }
    fn move_tag(&self, _key: &str) -> i32 {
        0
    }
    /// Where the walk is forced to stop, or `None`.
    fn move_stop_at(&self) -> Option<game_kinds::Tile> {
        None
    }
    /// Parity: -1 either, 0 even, 1 odd.
    fn move_parity(&self) -> i32 {
        -1
    }
    /// Does the planned move settle where it lands?
    fn move_settles(&self) -> bool {
        true
    }
    /// The move being planned, captured whole so a
    /// `run_planned_move` host request can hand it to the engine (the shaping a card
    /// did via the plan ops lives on this run's world copy, which is discarded
    /// when the run suspends).
    fn move_plan(&self) -> game_core::engine::MoveCtx {
        game_core::engine::MoveCtx::default()
    }
    /// Mutable plan: the `run_planned_move` refusal cleanup re-arms the outer
    /// walk (`spec/abi/G04-move-plan.md` §4.4).
    fn plan_mut(&mut self) -> &mut game_core::engine::MoveCtx;
    /// How the planned move gets there (0 = walk, 1 = teleport).
    fn move_kind(&self) -> i32 {
        0
    }
    fn move_steps(&self) -> i32 {
        0
    }
    /// Steps left to walk.
    fn move_remaining(&self) -> i32 {
        0
    }
    /// Steps walked (`lastWalk` is written from this).
    fn move_total(&self) -> i32 {
        0
    }
    /// +1 forwards, -1 backwards.
    fn move_dir(&self) -> i32 {
        0
    }
}
