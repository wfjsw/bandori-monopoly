//! G0/G2 of `docs/GUARDS.md`: the serialized **condition** per guarded entry,
//! compiled once at ruleset build and evaluated natively before the wasm guard
//! is instantiated.
//!
//! Distinct layers (user ruling 2026-10-07): **category / condition / guard**
//! each reject what only they can; nothing is rejected twice. The condition is
//! part of the decision, so every path that asks a guard goes through one
//! [`admits`] / [`admits_bool`] / [`admits_gate`] entry point.
//!
//! Wire form: [`CompiledCondition::blob`] is `rules_cond::Cond::to_bytes(false)` (the
//! lean postcard AST). The host compiles from source (`compile`, the `cel`
//! parser); the browser glue loads the blob with `rules-cond`'s `runtime-only`
//! feature and never ships the parser.

use rules_cond::view::CondView;
pub use rules_cond::{
    CandidateCtx, ChainLink, Cond, MoveSnap, PlayerSnap, TileSnap, WindowCtx, WindowScope,
};

/// Name-stable hash for string identities (persona / group / card id).
/// Re-exported from [`rules_cond::id_of`] -- one hash, one spelling.
pub use rules_cond::id_of;

use crate::world::{CardWorld, Trigger};

// ---------------------------------------------------------------------------
// CondView over a SnapSrc (docs/GUARDS.md §4.2b)
// ---------------------------------------------------------------------------

/// A [`CondView`] over any [`SnapSrc`] plus the candidate being probed. This
/// is the host accessor implementation: adding a condition name = a [`CondView`]
/// method + a body here (and on [`rules_cond::SnapshotView`] / `LiveSnap`).
///
/// The methods call [`SnapSrc`] on `self.src` (the other type), never
/// `self.<same-name>` -- a CondView method that re-enters itself via method
/// resolution is an instant stack overflow (the previous attempt's bug).
pub struct SnapView<'a, S: SnapSrc> {
    pub src: &'a S,
    pub trigger: Trigger,
    /// The candidate being probed (`owner` seat). Named `owner_seat` so it
    /// never shadows [`CondView::owner`] under method resolution.
    pub owner_seat: i32,
    pub card: &'a str,
    pub placed: bool,
}

impl<'a, S: SnapSrc> SnapView<'a, S> {
    /// Window-only view (no candidate); candidate accessors answer defaults.
    pub fn window(src: &'a S) -> SnapView<'a, S> {
        SnapView {
            src,
            trigger: src.trigger(),
            owner_seat: -1,
            card: "",
            placed: false,
        }
    }

    pub fn candidate(src: &'a S, owner: i32, card: &'a str, placed: bool) -> SnapView<'a, S> {
        SnapView {
            src,
            trigger: src.trigger(),
            owner_seat: owner,
            card,
            placed,
        }
    }
}

impl<S: SnapSrc> CondView for SnapView<'_, S> {
    // -- window / trigger ---------------------------------------------------
    fn kind(&self) -> std::borrow::Cow<'_, str> {
        self.trigger.kind.spelling()
    }
    fn actor(&self) -> i64 {
        self.trigger.player_id as i64
    }
    fn target(&self) -> i64 {
        self.trigger.target as i64
    }
    fn tile_id(&self) -> i64 {
        self.trigger.tile as i64
    }
    fn tile_position(&self) -> i64 {
        self.trigger.position as i64
    }
    fn tile_owner(&self) -> i64 {
        if self.trigger.tile >= 0 {
            self.src.tile_owner(self.trigger.tile) as i64
        } else {
            -1
        }
    }
    fn tile_houses(&self) -> i64 {
        if self.trigger.tile >= 0 {
            self.src.houses_of(self.trigger.tile) as i64
        } else {
            0
        }
    }
    fn tile_mortgaged(&self) -> i64 {
        if self.trigger.tile >= 0 {
            self.src.mortgaged_of(self.trigger.tile) as i64
        } else {
            0
        }
    }
    fn tile_price(&self) -> i64 {
        if self.trigger.tile >= 0 {
            self.src.tile_price(self.trigger.tile) as i64
        } else {
            0
        }
    }
    fn value(&self) -> i64 {
        self.trigger.shown_value() as i64
    }
    fn step(&self) -> i64 {
        self.trigger.step as i64
    }
    fn by(&self) -> i64 {
        self.trigger.by_card.map(|b| b as i64).unwrap_or(-1)
    }
    fn pay_is_rent(&self) -> bool {
        self.trigger.pay.map(|p| p.is_rent).unwrap_or(false)
    }
    fn pay_kind(&self) -> i64 {
        self.trigger
            .pay
            .map(|p| p.kind.as_i32() as i64)
            .unwrap_or(-1)
    }
    fn pay_is_fixed(&self) -> i64 {
        self.trigger
            .pay
            .map(|p| (p.shape == game_core::engine::PayShape::Fixed) as i64)
            .unwrap_or(0)
    }
    fn pay_total_stage(&self) -> bool {
        self.trigger.pay.map(|p| p.total_stage).unwrap_or(true)
    }
    fn pay_split_total(&self) -> bool {
        self.trigger.pay.map(|p| p.split_total).unwrap_or(false)
    }
    fn charge_is_skill(&self) -> bool {
        self.trigger.charge_skill
    }
    fn subject_range_card(&self) -> bool {
        self.src.subject_range_card()
    }
    fn extreme_armed(&self) -> bool {
        self.src.extreme_armed()
    }
    fn pending_negation(&self) -> i64 {
        self.src.pending_negation()
    }
    fn chain_depth(&self) -> i64 {
        self.src.chain_depth()
    }
    fn settle_tile(&self) -> i64 {
        self.trigger.settle_tile as i64
    }
    fn settle_owner(&self) -> i64 {
        if self.trigger.settle_tile >= 0 {
            self.src.tile_owner(self.trigger.settle_tile) as i64
        } else {
            -1
        }
    }
    fn settle_houses(&self) -> i64 {
        if self.trigger.settle_tile >= 0 {
            self.src.houses_of(self.trigger.settle_tile) as i64
        } else {
            0
        }
    }
    fn settle_mortgaged(&self) -> bool {
        self.trigger.settle_tile >= 0 && self.src.mortgaged_of(self.trigger.settle_tile) != 0
    }
    fn settle_outcome(&self) -> i64 {
        self.trigger
            .outcome
            .map(|o| o.as_i32() as i64)
            .unwrap_or(-1)
    }
    fn move_roll(&self) -> i64 {
        // Negative face is the pre-cast sentinel; reads as `null`.
        self.trigger
            .mv
            .as_ref()
            .and_then(|m| m.roll)
            .filter(|&r| r >= 0)
            .map(|r| r as i64)
            .unwrap_or(-1)
    }
    fn move_kind(&self) -> i64 {
        self.trigger
            .mv
            .as_ref()
            .map(|m| m.kind as i64)
            .unwrap_or(-1)
    }
    fn move_remaining(&self) -> i64 {
        self.trigger.mv.as_ref().map(|m| m.remaining).unwrap_or(0) as i64
    }
    fn move_main(&self) -> bool {
        self.trigger.is_main_move
    }
    fn move_by_skill(&self) -> bool {
        self.trigger
            .mv
            .as_ref()
            .map(|m| m.by_skill)
            .unwrap_or(false)
    }
    fn move_rolled(&self) -> bool {
        self.trigger.mv.as_ref().map(|m| m.rolled).unwrap_or(false)
    }
    fn move_effective(&self) -> i64 {
        self.trigger.mv.as_ref().map(|m| m.effective).unwrap_or(0) as i64
    }
    fn move_from(&self) -> i64 {
        self.trigger.mv.as_ref().map(|m| m.from).unwrap_or(-1) as i64
    }
    fn move_dir(&self) -> i64 {
        self.trigger
            .mv
            .as_ref()
            .map(|m| m.dir.as_i32() as i64)
            .unwrap_or(1)
    }
    fn move_tag_named(&self, name: &str) -> i64 {
        self.trigger
            .mv
            .as_ref()
            .and_then(|m| m.tags.iter().find(|(k, _)| k == name))
            .map(|(_, v)| *v as i64)
            .unwrap_or(0)
    }
    fn move_tag_table(&self) -> Vec<(String, i64)> {
        self.trigger
            .mv
            .as_ref()
            .map(|m| m.tags.iter().map(|(k, v)| (k.clone(), *v as i64)).collect())
            .unwrap_or_default()
    }
    fn roll_source(&self) -> i64 {
        self.trigger.roll_source.as_i32() as i64
    }
    fn roll_purpose(&self) -> i64 {
        self.trigger
            .roll
            .as_ref()
            .map(|r| r.purpose as i64)
            .unwrap_or(-1)
    }
    fn roll_rerolled(&self) -> bool {
        self.trigger
            .roll
            .as_ref()
            .map(|r| r.rerolled)
            .unwrap_or(false)
    }
    fn roll_unused_face(&self) -> i64 {
        self.trigger
            .roll
            .as_ref()
            .map(|r| r.unused_face as i64)
            .unwrap_or(-1)
    }
    fn abnormal(&self) -> bool {
        matches!(self.trigger.kind, crate::TriggerKind::Abnormal)
    }
    fn turn_player(&self) -> i64 {
        self.src.turn_player() as i64
    }
    fn turn_key(&self) -> i64 {
        self.src.turn_key() as i64
    }
    fn chain_count(&self) -> i64 {
        self.trigger.effects.len() as i64
    }
    fn chain_kinds(&self) -> Vec<String> {
        self.trigger
            .effects
            .iter()
            .map(|e| e.kind.clone())
            .collect()
    }
    fn chain_hits(&self) -> Vec<i64> {
        self.trigger
            .effects
            .iter()
            .map(|e| e.target as i64)
            .collect()
    }
    fn trigger_card(&self) -> i64 {
        match self.trigger.card.as_deref() {
            Some(card) if !card.is_empty() => id_of(card),
            _ => 0,
        }
    }
    fn counter_name(&self) -> i64 {
        match self.trigger.name.as_deref() {
            Some(name) if !name.is_empty() => id_of(name),
            _ => 0,
        }
    }

    // -- candidate / owner --------------------------------------------------
    fn owner(&self) -> i64 {
        self.owner_seat as i64
    }
    fn owner_money(&self) -> i64 {
        if self.owner_seat >= 0 {
            self.src.money(self.owner_seat) as i64
        } else {
            0
        }
    }
    fn owner_hand(&self) -> i64 {
        if self.owner_seat >= 0 {
            self.src.hand_size(self.owner_seat) as i64
        } else {
            0
        }
    }
    fn owner_pos(&self) -> i64 {
        if self.owner_seat >= 0 {
            self.src.player_pos(self.owner_seat) as i64
        } else {
            0
        }
    }
    fn owner_out(&self) -> i64 {
        if self.owner_seat >= 0 {
            self.src.player_out(self.owner_seat) as i64
        } else {
            0
        }
    }
    fn owner_tiles(&self) -> i64 {
        if self.owner_seat >= 0 {
            self.src.owned_count(self.owner_seat) as i64
        } else {
            0
        }
    }
    fn card_id(&self) -> i64 {
        id_of(self.card)
    }
    fn card_placed(&self) -> bool {
        self.placed
    }
    fn card_counter(&self, name: &str) -> i64 {
        if self.owner_seat >= 0 {
            self.src.card_counter(self.owner_seat, self.card, name) as i64
        } else {
            0
        }
    }
    fn slot(&self, name: &str) -> i64 {
        if self.owner_seat >= 0 {
            self.src.state_get(self.owner_seat, name) as i64
        } else {
            0
        }
    }
    fn held_named(&self, name: &str) -> i64 {
        // Same data the guest's `ctx::held(owner, name)` reads
        // (`CardWorld::held`).
        if self.owner_seat >= 0 {
            self.src.held_count(self.owner_seat, name) as i64
        } else {
            0
        }
    }
    fn cand_set(&self, key: &str) -> Vec<i64> {
        // Host fills the blocked list from the skill dispatch, not the raw world.
        let _ = key;
        Vec::new()
    }

    // -- player table -------------------------------------------------------
    fn money(&self, seat: i64) -> i64 {
        self.src.money(seat as i32) as i64
    }
    fn hand(&self, seat: i64) -> i64 {
        self.src.hand_size(seat as i32) as i64
    }
    fn pos(&self, seat: i64) -> i64 {
        self.src.player_pos(seat as i32) as i64
    }
    fn out(&self, seat: i64) -> i64 {
        self.src.player_out(seat as i32) as i64
    }
    fn state(&self, seat: i64, key: &str) -> i64 {
        // Sugar keys published through the one `state` door (CondView contract).
        match key {
            bandori_std::cel::KEY_CHARGE => {
                self.src
                    .held_count(seat as i32, bandori_std::cel::KEY_CHARGE) as i64
            }
            bandori_std::cel::KEY_CRYSTALS => {
                self.src
                    .group_pool(seat as i32, bandori_std::cel::KEY_CRYSTALS) as i64
            }
            bandori_std::cel::KEY_PERSONA => {
                id_of(&self.src.persona_name(seat as i32).unwrap_or_default())
            }
            bandori_std::cel::KEY_GROUP => {
                id_of(&self.src.group_name(seat as i32).unwrap_or_default())
            }
            _ => self.src.state_get(seat as i32, key) as i64,
        }
    }
    fn state_table(&self) -> Vec<(i64, String, i64)> {
        let mut rows = Vec::new();
        for s in 0..self.src.player_count() {
            // Sugar keys first so the eager fill and `IrCtx.state` agree.
            for k in bandori_std::cel::STATE_KEYS {
                rows.push((s as i64, (*k).to_string(), self.state(s as i64, k)));
            }
            for (k, v) in self.src.state_entries(s) {
                if !bandori_std::cel::STATE_KEYS.contains(&k.as_str()) {
                    rows.push((s as i64, k, v as i64));
                }
            }
        }
        rows
    }
    fn tiles(&self, seat: i64) -> i64 {
        self.src.owned_count(seat as i32) as i64
    }
    fn seat_count(&self) -> i64 {
        self.src.player_count() as i64
    }

    // -- board --------------------------------------------------------------
    fn tile_named(&self, name: &str) -> i64 {
        self.src.tile_named(name) as i64
    }
    fn tile_is(&self, tile: i64, kind: &str) -> bool {
        self.src.tile_is(tile as i32, kind)
    }
    fn tile_attr(&self, tile: i64, attr: &str) -> i64 {
        self.src.tile_attr(tile as i32, attr) as i64
    }
    fn tile_in(&self, player: i64, tile: i64, class: &str) -> bool {
        self.src.tile_in(player as i32, tile as i32, class)
    }
    fn tile_class_names(&self) -> Vec<String> {
        // Ruleset class vocabulary (no engine class table).
        class_names()
    }

    // -- eager function tables ---------------------------------------------
    fn slot_table(&self) -> Vec<(String, i64)> {
        // Same keys `fill_candidate_extras` registers.
        SLOT_NAMES
            .iter()
            .map(|n| {
                let v = if self.owner_seat >= 0 {
                    slot_value(self.src, self.owner_seat, n)
                } else {
                    0
                };
                (n.to_string(), v)
            })
            .collect()
    }
    fn held_named_table(&self) -> Vec<(String, i64)> {
        if self.owner_seat < 0 {
            return Vec::new();
        }
        self.src
            .held_names(self.owner_seat, "")
            .into_iter()
            .map(|n| {
                let v = self.src.held_count(self.owner_seat, &n) as i64;
                (n, v)
            })
            .collect()
    }
    fn card_counter_table(&self) -> Vec<(String, i64)> {
        if self.owner_seat < 0 {
            return Vec::new();
        }
        self.src
            .card_counter_names(self.owner_seat, self.card)
            .into_iter()
            .map(|n| {
                let v = self.src.card_counter(self.owner_seat, self.card, &n) as i64;
                (n, v)
            })
            .collect()
    }
    fn tile_id_table(&self) -> Vec<(String, i64)> {
        collect_tile_ids(self.src).into_iter().collect()
    }
    fn tile_kind_list(&self, kind: &str) -> Vec<i64> {
        let count = self.src.tile_count();
        let mut out = Vec::new();
        for tile in 0..count {
            if self.src.tile_is(tile, kind) {
                out.push(tile as i64);
            }
        }
        out
    }
    fn tile_kind_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        let count = self.src.tile_count();
        for tile in 0..count {
            let k = self.src.tile_kind_of(tile);
            if !k.is_empty() && !names.iter().any(|n| n == &k) {
                names.push(k);
            }
        }
        names
    }

    // -- turn plan / counters ----------------------------------------------
    fn plan_fixed_roll(&self) -> i64 {
        self.src.fixed_roll() as i64
    }
    fn gains_this_turn(&self, seat: i64) -> i64 {
        if seat < 0 {
            return 0;
        }
        self.src.gains_this_turn(seat as i32) as i64
    }
    fn targeted_count(&self, seat: i64) -> i64 {
        if seat < 0 {
            return 0;
        }
        self.src.targeted_count(seat as i32) as i64
    }

    // -- candidate instance -------------------------------------------------
    fn card_tile(&self) -> i64 {
        if self.owner_seat < 0 || self.card.is_empty() {
            return -2;
        }
        self.src.card_tile(self.owner_seat, self.card) as i64
    }

    // -- board geometry ----------------------------------------------------
    fn tile_count(&self) -> i64 {
        self.src.tile_count() as i64
    }
    fn dist(&self, a: i64, b: i64) -> i64 {
        let n = self.src.tile_count() as i64;
        if n <= 0 {
            return 0;
        }
        let d = ((b - a) % n + n) % n;
        d.min(n - d)
    }
    fn players_on(&self, tile: i64, except: i64) -> i64 {
        // `ctx::players_on` counts present standers.
        let count = self.src.tile_count() as i64; // unused; seats drive the scan
        let _ = count;
        (0..self.src.player_count() as i64)
            .filter(|&s| s != except && self.out(s) == 0 && self.pos(s) == tile)
            .count() as i64
    }
    fn next_dist(&self, p: i64, dir: i64) -> i64 {
        let n = self.src.tile_count() as i64;
        let pos = self.pos(p);
        if n <= 0 || pos < 0 {
            return -1;
        }
        let mut best = i64::MAX;
        for o in 0..self.src.player_count() as i64 {
            if o == p || self.out(o) != 0 {
                continue;
            }
            let q = self.pos(o);
            if q < 0 {
                continue;
            }
            let fwd = if dir >= 0 {
                ((q - pos) % n + n) % n
            } else {
                ((pos - q) % n + n) % n
            };
            if fwd > 0 && fwd < best {
                best = fwd;
            }
        }
        if best == i64::MAX {
            -1
        } else {
            best
        }
    }
    fn others_within(&self, p: i64, radius: i64) -> i64 {
        let pos = self.pos(p);
        if pos < 0 {
            return 0;
        }
        (0..self.src.player_count() as i64)
            .filter(|&o| {
                if o == p || self.out(o) != 0 {
                    return false;
                }
                let d = self.dist(pos, self.pos(o));
                d > 0 && d <= radius
            })
            .count() as i64
    }
    fn owned_within(&self, p: i64, radius: i64) -> i64 {
        let pos = self.pos(p);
        if pos < 0 {
            return 0;
        }
        (0..self.src.tile_count() as i64)
            .filter(|&t| self.src.tile_owner(t as i32) as i64 == p && self.dist(pos, t) <= radius)
            .count() as i64
    }
    fn on_path(&self, me: i64, them: i64) -> i64 {
        let roll = self.move_roll();
        if roll < 0 {
            return 0;
        }
        let steps = roll.abs();
        let n = self.src.tile_count() as i64;
        let pos = self.pos(them);
        if n <= 0 || pos < 0 {
            return 0;
        }
        (1..=steps)
            .filter(|i| {
                let t = ((pos + i) % n + n) % n;
                self.src.tile_owner(t as i32) as i64 == me
            })
            .count() as i64
    }
    fn between(&self, p: i64) -> i64 {
        let roll = self.move_roll();
        if roll < 0 {
            return 0;
        }
        let roll = roll.abs();
        // G04 item 12: the span's origin is the move's actual start (a
        // `set_start` override stamped before the windows), not the pre-plan
        // position.
        let start = if self.move_from() >= 0 {
            self.move_from()
        } else {
            self.pos(p)
        };
        let n = self.src.tile_count() as i64;
        if n <= 0 || start < 0 {
            return 0;
        }
        let backward = self.move_dir() < 0;
        (0..self.src.player_count() as i64)
            .filter(|&o| {
                if o == p || self.out(o) != 0 {
                    return false;
                }
                let q = self.pos(o);
                if q < 0 {
                    return false;
                }
                let fwd = ((q - start) % n + n) % n;
                let d = if backward { (n - fwd) % n } else { fwd };
                // C-Q66: both the start and planned end are excluded.
                (1..roll).contains(&d)
            })
            .count() as i64
    }
}

// ---------------------------------------------------------------------------
// Snapshot sources (docs/GUARDS.md §4.2)
// ---------------------------------------------------------------------------

/// The reads [`fill_window`] / [`fill_candidate`] need. Blanket-implemented for
/// every [`CardWorld`]; a live-world adapter (see
/// [`crate::wasm_rules::LiveSnap`]) implements it over `(&World, &GameData,
/// &Trigger)` so the counteract pre-filter builds a window context **without**
/// cloning the world. Nothing here mutates.
pub trait SnapSrc {
    fn trigger(&self) -> Trigger;
    // -- offer-time answer facts (design G06 §6.2). The defaults are the
    // neutral values; only a live offer world answers them.
    /// Does the answered link's subject card declare `RANGE_CARD`?
    fn subject_range_card(&self) -> bool {
        false
    }
    /// Is an extreme armed on this play or declared on the link?
    fn extreme_armed(&self) -> bool {
        false
    }
    /// Declared, unresolved negating answers on the answered link.
    fn pending_negation(&self) -> i64 {
        0
    }
    /// Depth of the triggered link, 0 = the effect's own link.
    fn chain_depth(&self) -> i64 {
        self.trigger().seq.saturating_sub(1) as i64
    }
    /// Card ids currently resolving, innermost last. Empty by default so a
    /// fixture world needs no change.
    fn resolving(&self) -> Vec<String> {
        Vec::new()
    }
    fn tile_named(&self, name: &str) -> i32;
    /// Board tile count (ids are `0..tile_count`).
    fn tile_count(&self) -> i32;
    /// The tile standing at board slot `position` (`position` itself without
    /// a swap). Fixture worlds answer the identity.
    fn tile_standing_at(&self, position: i32) -> i32 {
        position
    }
    /// Is any instance carrying a swap binding? False bypasses the per-slot
    /// conversion in [`Self::tile_standing_map`].
    fn has_swaps(&self) -> bool {
        false
    }
    /// Per board slot, the tile standing there -- the identity vector unless a
    /// swap actually binds something.
    fn tile_standing_map(&self) -> Vec<i64> {
        let n = self.tile_count();
        if n <= 0 || !self.has_swaps() {
            return (0..n.max(0) as i64).collect();
        }
        (0..n).map(|p| self.tile_standing_at(p) as i64).collect()
    }
    /// Board name of `tile` (the `tile_named` spelling, line breaks already
    /// stripped). Empty when the id is out of range. `fill_window` registers
    /// every name so a condition's `tile_named('…')` resolves.
    fn tile_name(&self, tile: i32) -> String;
    /// Data kind wire spelling for `tile` (ruleset data; empty = unknown).
    fn tile_kind_of(&self, tile: i32) -> String {
        let _ = tile;
        String::new()
    }
    /// ABI v56 generic tile queries (the host `tile_is` / `tile_attr` /
    /// `tile_in`). Defaults fall back safely for fixture worlds.
    fn tile_is(&self, tile: i32, kind: &str) -> bool {
        let _ = (tile, kind);
        false
    }
    fn tile_attr(&self, tile: i32, attr: &str) -> i32 {
        // Fixture fallback only -- `"house"` is `TileData.house` (build cost),
        // not the standing house count (`houses_of`).
        match attr {
            "price" => self.tile_price(tile),
            _ => {
                let _ = tile;
                0
            }
        }
    }
    fn tile_in(&self, player_id: i32, tile: i32, class: &str) -> bool {
        let _ = (player_id, tile, class);
        false
    }
    /// Fast path for `fill_tile_generic`: push every true `(player, tile,
    /// class)` triple for `tile` in one pass and return `true`, or return
    /// `false` to fall back to per-probe [`Self::tile_in`] (the default; a
    /// world says `true` only when it can answer exactly).
    fn tile_class_rows(
        &self,
        tile: i32,
        classes: &[String],
        out: &mut Vec<(i64, i64, String)>,
    ) -> bool {
        let _ = (tile, classes, out);
        false
    }
    fn player_count(&self) -> i32;
    fn money(&self, player_id: i32) -> i32;
    fn group_pool(&self, player_id: i32, name: &str) -> i32;
    fn group_pool_total(&self, player_id: i32) -> i32 {
        let _ = player_id;
        0
    }
    fn counter_names_at(&self, _uid: i32) -> Vec<String> {
        Vec::new()
    }
    /// On-card counter of the instance at `uid` (an instance read the
    /// name-keyed `card_counter` cannot express for a second copy).
    fn counter_at(&self, _uid: i32, _name: &str) -> i32 {
        0
    }
    /// The instance's tile, or -1 when unplaced / unknown.
    fn tile_at(&self, _uid: i32) -> i32 {
        -1
    }
    fn hand_size(&self, player_id: i32) -> i32;
    fn player_pos(&self, player_id: i32) -> i32;
    fn player_out(&self, player_id: i32) -> i32;
    fn state_get(&self, player_id: i32, key: &str) -> i32;
    /// The seat's player-state `(key, value)` pairs (`MatchPlayer.state`),
    /// for the baked `state(p, 'key')` table. Live worlds walk the real map;
    /// the `CardWorld` blanket probes the well-known status keys via
    /// [`Self::state_get`] and omits zeros (so a test world that never sets
    /// state answers empty). Missing keys are simply absent -- `state(p, k)`
    /// answers 0 for them.
    fn state_entries(&self, player_id: i32) -> Vec<(String, i32)>;
    fn persona_skill_id(&self, player_id: i32) -> Option<String>;
    fn group_skill_id(&self, player_id: i32) -> Option<String>;
    /// The player's persona **name** -- the spelling `ctx::persona_is`
    /// matches. `persona_is(p, "名")` compares `id_of(name)` to this.
    fn persona_name(&self, player_id: i32) -> Option<String>;
    /// The player's group **name** -- the spelling `ctx::in_group` matches.
    /// `group_is(p, "Group")` compares `id_of(name)` to this.
    fn group_name(&self, player_id: i32) -> Option<String>;
    /// Named token counter (`ctx::held`); 0 when absent.
    fn held_count(&self, player_id: i32, name: &str) -> i32;
    /// Non-zero named token counters (`ctx::held_names`); `held('name')` missing = 0.
    fn held_names(&self, player_id: i32, prefix: &str) -> Vec<String>;
    fn owned_count(&self, player_id: i32) -> i32;
    fn card_pool(&self, player_id: i32, card: &str, name: &str) -> i32;
    /// Named counter `name` on the instance of `card` at `player_id`
    /// (ruleset counter keys, or any
    /// `FieldCard::counters` key). Missing = 0.
    fn card_counter(&self, player_id: i32, card: &str, name: &str) -> i32 {
        let _ = (player_id, card, name);
        0
    }
    /// Non-zero named counters on that instance (`card.counter('name')`;
    /// missing = 0). Hosts iterate the instance's counter keys. The two
    /// on-card wire names (`card-sdk::abi::counter::{CP, CRYSTALS}` /
    /// `bandori_std::counter`) stay a content-side mapping onto the instance's
    /// named counters -- `card_counter` reads them by name.
    fn card_counter_names(&self, player_id: i32, card: &str) -> Vec<String> {
        let _ = (player_id, card);
        Vec::new()
    }
    fn tile_owner(&self, tile: i32) -> i32;
    fn houses_of(&self, tile: i32) -> i32;
    fn mortgaged_of(&self, tile: i32) -> i32;
    fn tile_price(&self, tile: i32) -> i32;
    fn turn_player(&self) -> i32;
    fn turn_key(&self) -> i32;
    /// This turn's fixed main-move roll (`ctx::fixed_roll()`); `-1` = unset.
    fn fixed_roll(&self) -> i32;
    /// Money-ins for `player_id` this turn (`ctx::gains_this_turn`).
    fn gains_this_turn(&self, player_id: i32) -> i32;
    /// Hostile targetings of `player_id` this turn (`ctx::targeted_count`).
    fn targeted_count(&self, player_id: i32) -> i32;
    /// Where the `card` instance on `player_id`'s field sits
    /// (`ctx::self_tile()`'s raw host value): `-2` = no such instance,
    /// `-1` = with its owner.
    fn card_tile(&self, player_id: i32, card: &str) -> i32;
}

impl<W: CardWorld> SnapSrc for W {
    #[inline]
    fn trigger(&self) -> Trigger {
        CardWorld::trigger(self)
    }
    #[inline]
    fn resolving(&self) -> Vec<String> {
        CardWorld::resolving(self)
            .into_iter()
            .map(|(c, _)| c)
            .collect()
    }
    #[inline]
    fn counter_names_at(&self, uid: i32) -> Vec<String> {
        CardWorld::counter_names_at(self, uid)
    }
    #[inline]
    fn counter_at(&self, uid: i32, name: &str) -> i32 {
        CardWorld::counter_at(self, uid, name)
    }
    #[inline]
    fn tile_at(&self, uid: i32) -> i32 {
        CardWorld::tile_at(self, uid)
    }
    #[inline]
    fn tile_named(&self, name: &str) -> i32 {
        CardWorld::tile_named(self, name)
    }
    #[inline]
    fn tile_standing_at(&self, position: i32) -> i32 {
        CardWorld::tile_standing_at(self, position)
    }
    #[inline]
    fn has_swaps(&self) -> bool {
        CardWorld::has_swaps(self)
    }
    #[inline]
    fn tile_count(&self) -> i32 {
        CardWorld::tile_count(self)
    }
    #[inline]
    fn tile_name(&self, tile: i32) -> String {
        CardWorld::tile_name(self, tile)
    }
    #[inline]
    fn tile_kind_of(&self, tile: i32) -> String {
        CardWorld::tile_kind_of(self, tile)
    }
    #[inline]
    fn tile_is(&self, tile: i32, kind: &str) -> bool {
        CardWorld::tile_is(self, tile, kind)
    }
    #[inline]
    fn tile_attr(&self, tile: i32, attr: &str) -> i32 {
        CardWorld::tile_attr(self, tile, attr)
    }
    #[inline]
    fn tile_in(&self, player_id: i32, tile: i32, class: &str) -> bool {
        CardWorld::tile_in(self, player_id, tile, class)
    }
    #[inline]
    fn tile_class_rows(
        &self,
        tile: i32,
        classes: &[String],
        out: &mut Vec<(i64, i64, String)>,
    ) -> bool {
        CardWorld::tile_class_rows(self, tile, classes, out)
    }
    #[inline]
    fn player_count(&self) -> i32 {
        CardWorld::player_count(self)
    }
    #[inline]
    fn money(&self, player_id: i32) -> i32 {
        CardWorld::money(self, player_id)
    }

    #[inline]
    fn group_pool(&self, player_id: i32, name: &str) -> i32 {
        CardWorld::group_pool(self, player_id, name)
    }
    fn group_pool_total(&self, player_id: i32) -> i32 {
        CardWorld::group_pool_total(self, player_id)
    }
    #[inline]
    fn hand_size(&self, player_id: i32) -> i32 {
        CardWorld::hand_size(self, player_id)
    }
    #[inline]
    fn player_pos(&self, player_id: i32) -> i32 {
        CardWorld::player_pos(self, player_id)
    }
    #[inline]
    fn player_out(&self, player_id: i32) -> i32 {
        CardWorld::player_out(self, player_id)
    }

    #[inline]
    fn state_get(&self, player_id: i32, key: &str) -> i32 {
        CardWorld::state_get(self, player_id, key)
    }
    fn state_entries(&self, player_id: i32) -> Vec<(String, i32)> {
        // Prefer the whole map; fall back to probing the engine knobs and
        // anything the guest named via `state_get`.
        let pairs = CardWorld::state_pairs(self, player_id);
        if !pairs.is_empty() {
            return pairs.into_iter().filter(|(_, v)| *v != 0).collect();
        }
        const KNOWN: &[&str] = &[
            game_core::state::key::HAND_LIMIT,
            game_core::state::key::START_HAND,
        ];
        KNOWN
            .iter()
            .filter_map(|k| {
                let v = CardWorld::state_get(self, player_id, k);
                if v != 0 {
                    Some((k.to_string(), v))
                } else {
                    None
                }
            })
            .collect()
    }
    #[inline]
    fn persona_skill_id(&self, player_id: i32) -> Option<String> {
        CardWorld::persona_skill_id(self, player_id)
    }
    #[inline]
    fn group_skill_id(&self, player_id: i32) -> Option<String> {
        CardWorld::group_skill_id(self, player_id)
    }
    #[inline]
    fn persona_name(&self, player_id: i32) -> Option<String> {
        CardWorld::persona_name(self, player_id)
    }
    #[inline]
    fn group_name(&self, player_id: i32) -> Option<String> {
        CardWorld::group_name(self, player_id)
    }
    #[inline]
    fn held_count(&self, player_id: i32, name: &str) -> i32 {
        CardWorld::held_count(self, player_id, name)
    }
    #[inline]
    fn held_names(&self, player_id: i32, prefix: &str) -> Vec<String> {
        CardWorld::held_names(self, player_id, prefix)
    }
    #[inline]
    fn owned_count(&self, player_id: i32) -> i32 {
        CardWorld::owned_count(self, player_id)
    }
    #[inline]
    fn card_pool(&self, player_id: i32, card: &str, name: &str) -> i32 {
        CardWorld::card_pool(self, player_id, card, name)
    }
    #[inline]
    fn card_counter(&self, player_id: i32, card: &str, name: &str) -> i32 {
        CardWorld::card_counter(self, player_id, card, name)
    }
    #[inline]
    fn card_counter_names(&self, player_id: i32, card: &str) -> Vec<String> {
        CardWorld::field_instances(self, player_id)
            .into_iter()
            .find(|(_, id)| id == card)
            .map(|(uid, _)| CardWorld::counter_names_at(self, uid))
            .unwrap_or_default()
    }
    #[inline]
    fn tile_owner(&self, tile: i32) -> i32 {
        CardWorld::tile_owner(self, tile)
    }
    #[inline]
    fn houses_of(&self, tile: i32) -> i32 {
        CardWorld::houses_of(self, tile)
    }
    #[inline]
    fn mortgaged_of(&self, tile: i32) -> i32 {
        CardWorld::mortgaged_of(self, tile)
    }
    #[inline]
    fn tile_price(&self, tile: i32) -> i32 {
        CardWorld::tile_price(self, tile)
    }
    #[inline]
    fn turn_player(&self) -> i32 {
        CardWorld::turn_player(self)
    }
    #[inline]
    fn turn_key(&self) -> i32 {
        CardWorld::turn_key(self)
    }
    #[inline]
    fn fixed_roll(&self) -> i32 {
        CardWorld::fixed_roll(self)
    }
    #[inline]
    fn gains_this_turn(&self, player_id: i32) -> i32 {
        CardWorld::gains_this_turn(self, player_id)
    }
    #[inline]
    fn targeted_count(&self, player_id: i32) -> i32 {
        CardWorld::targeted_count(self, player_id)
    }
    #[inline]
    fn card_tile(&self, player_id: i32, card: &str) -> i32 {
        // First field instance of this card id, same name-based lookup as
        // `card_pool`. `tile_at` answers `-2` when the uid is gone.
        CardWorld::field_instances(self, player_id)
            .into_iter()
            .find(|(_, id)| id == card)
            .map_or(-2, |(uid, _)| CardWorld::governing_tile_at(self, uid))
    }
}

/// Does this condition's **verdict** depend on hand contents? A counteraction
/// window's only world change is declarations removing cards from hands
/// (`build_round`), so
/// a verdict that reads no hand field is stable for the whole window and can be
/// memoised across laps. `owner_hand` is the candidate overlay's hand size;
/// `hand(p)` is the window's per-seat hand-size table.
pub fn cond_reads_hand(cond: &Cond) -> bool {
    cond.used_vars().iter().any(|v| v == "owner_hand")
        || cond.used_fns().iter().any(|f| f == "hand")
}

/// Does evaluating this condition read the window's hand table (`hand(p)`)?
/// Only these need a **fresh** [`WindowScope`] after a declaration -- the
/// candidate overlay (`owner_hand`) is rebuilt per probe from the live world,
/// so a stale scope still answers it correctly.
pub fn cond_reads_window_hand(cond: &Cond) -> bool {
    cond.used_fns().iter().any(|f| f == "hand")
}

/// One guarded entry's compiled condition plus its lean wire bytes.
#[derive(Clone, Debug)]
pub struct CompiledCondition {
    /// Authoring source (tooling / `precheck`); `None` when loaded from bytes.
    pub src: Option<String>,
    /// `Cond::to_bytes(false)` -- what the runtime-only path loads.
    pub blob: Vec<u8>,
    pub cond: Cond,
}

/// Install this ruleset's CEL extension (sugar names, kind constants,
/// guard-const expansions). Idempotent; must run before the first `compile`
/// **or** `eval` -- the wasm32 build has no parser but still evaluates
/// precompiled conditions, and `install_functions` walks `ext::vocab()`.
pub fn install_vocab() {
    let _ = rules_cond::install_ext(bandori_std::cel::ext());
}

impl CompiledCondition {
    /// Host path: parse + lint + rewrite once (docs/GUARDS.md §4.3). Fail-closed:
    /// a parse / unknown-var / float error is a build error, never "treat as
    /// true" -- the clauses the condition carries are gone from the guard.
    #[cfg(any(not(target_arch = "wasm32"), feature = "native-rules"))]
    pub fn compile(src: &str) -> Result<Self, rules_cond::CondError> {
        install_vocab();
        let cond = rules_cond::compile(src)?;
        let blob = cond.to_bytes(false);
        Ok(Self {
            src: Some(src.to_string()),
            blob,
            cond,
        })
    }

    /// Runtime-only path (browser glue): decode a lean blob and evaluate. No
    /// parser, no `compile` feature.
    pub fn from_bytes(blob: &[u8]) -> Result<Self, rules_cond::CondError> {
        let cond = Cond::from_bytes(blob)?;
        Ok(Self {
            src: None,
            blob: blob.to_vec(),
            cond,
        })
    }

    pub fn eval(&self, win: &WindowCtx, cand: &CandidateCtx) -> bool {
        install_vocab();
        self.cond.eval(win, cand)
    }
}

// ---------------------------------------------------------------- precompiled blob

/// Envelope format version of [`PrecompiledConds`]. First byte on the wire
/// (postcard is not self-describing); bump on any layout change so older
/// blobs fail loudly instead of decoding into garbage.
pub const PRECOMPILED_CONDS_VERSION: u8 = 1;

/// One guarded entry's lean compiled condition, keyed the way
/// [`crate::RulesetBuilder::precompiled`] wants it.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PrecompiledCond {
    /// Card id (`CardInfo.id`), e.g. `AG:回家的路上绕个道`.
    pub card: String,
    /// Index into that card's `on` list.
    pub entry: i32,
    /// `rules_cond::Cond::to_bytes(false)` -- the runtime-only wire form.
    pub blob: Vec<u8>,
}

/// The shipped precompiled-condition blob (`docs/GUARDS.md` §8.2): every
/// guarded entry's [`CompiledCondition`], postcard in a versioned envelope.
///
/// `tools/build-ruleset.mjs` writes this next to the ruleset index as
/// `conds-<sha256>.bin`; the browser glue feeds it to
/// [`crate::RulesetBuilder::precompiled`] because its `rules-cond` build is
/// `runtime-only` (no CEL parser, §8.3). Native hosts compile the same
/// sources themselves and use this only to check agreement.
///
/// Entries are kept sorted by `(card, entry)` so the encoding -- and the
/// content hash -- is deterministic.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct PrecompiledConds {
    pub version: u8,
    pub entries: Vec<PrecompiledCond>,
}

impl PrecompiledConds {
    /// Collect every compiled condition of a built set, in canonical order.
    pub fn collect(
        cards: &[crate::CardInfo],
        condition: &[Vec<Option<CompiledCondition>>],
    ) -> Self {
        let mut entries = Vec::new();
        for (c, row) in cards.iter().zip(condition) {
            for (ei, p) in row.iter().enumerate() {
                if let Some(p) = p {
                    entries.push(PrecompiledCond {
                        card: c.id.clone(),
                        entry: ei as i32,
                        blob: p.blob.clone(),
                    });
                }
            }
        }
        entries.sort_by(|a, b| a.card.cmp(&b.card).then(a.entry.cmp(&b.entry)));
        Self {
            version: PRECOMPILED_CONDS_VERSION,
            entries,
        }
    }

    /// Postcard envelope. Deterministic (sorted entries).
    pub fn to_bytes(&self) -> Vec<u8> {
        postcard::to_allocvec(self).expect("PrecompiledConds is plain data")
    }

    /// Decode the envelope; rejects a wrong [`PRECOMPILED_CONDS_VERSION`] --
    /// no migration (same policy as `Cond::from_bytes`).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, crate::RuleError> {
        let bad = |m: String| crate::RuleError::Load(format!("precompiled conds blob: {m}"));
        let v: Self = postcard::from_bytes(bytes).map_err(|e| bad(e.to_string()))?;
        if v.version != PRECOMPILED_CONDS_VERSION {
            return Err(bad(format!(
                "wire version {}, this build reads {}",
                v.version, PRECOMPILED_CONDS_VERSION
            )));
        }
        Ok(v)
    }

    /// sha256 of the canonical envelope, hex. What `conds-<sha>.bin` is named
    /// after and what the index lists.
    pub fn sha256(&self) -> String {
        crate::host::hex_sha256(&self.to_bytes())
    }

    /// The ruleset-identity contribution (docs/GUARDS.md §8.2): one
    /// `card + entry + blob-hash` line per entry, sorted. Mixed into
    /// [`crate::Ruleset::sha256`] so record stamps / bundle ids change with
    /// the compiled conditions, not only with the module bytes.
    pub fn identity_lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .entries
            .iter()
            .map(|e| {
                format!(
                    "{}\u{1f}{}\u{1f}{}",
                    e.card,
                    e.entry,
                    crate::host::hex_sha256(&e.blob)
                )
            })
            .collect();
        lines.sort();
        lines
    }
}

/// Measurement counters (same shape as [`crate::bot_cost`]). Compiled out
/// unless the `bot-cost` feature is on; G3/G4 use these to measure how much the
/// conditions skip. Always-on twin counters are cheap `AtomicU64` bumps and
/// live in [`guard_cost`] so a test can read them without the feature.
pub mod guard_cost {
    use std::sync::atomic::AtomicU64;

    /// Admits calls that evaluated a condition.
    pub static COND_EVALS: AtomicU64 = AtomicU64::new(0);
    /// Condition rejected: the wasm guard was skipped (a `can_counteract`
    /// probe / hook guard / play gate never instantiated).
    pub static SKIPPED_BY_CONDITION: AtomicU64 = AtomicU64::new(0);
    /// Condition passed (or absent) and the guard was asked.
    pub static GUARD_ASKED: AtomicU64 = AtomicU64::new(0);
    /// ns spent in `Cond::eval`.
    pub static COND_EVAL_NS: AtomicU64 = AtomicU64::new(0);

    pub fn reset() {
        use std::sync::atomic::Ordering::Relaxed;
        COND_EVALS.store(0, Relaxed);
        SKIPPED_BY_CONDITION.store(0, Relaxed);
        GUARD_ASKED.store(0, Relaxed);
        COND_EVAL_NS.store(0, Relaxed);
    }
}

#[inline]
fn bump(stat: &std::sync::atomic::AtomicU64) {
    stat.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Evaluate the condition half of [`admits`]. `true` when the entry has no
/// condition or its condition accepts the (window, candidate) pair.
///
/// `scope` may be `None` only when `condition` is `None` -- a condition needs a
/// window scope to evaluate against. That shape lets a caller skip building
/// the (expensive) CEL scope entirely for unconditioned entries.
#[inline]
pub fn condition_allows(
    condition: Option<&CompiledCondition>,
    scope: Option<&WindowScope>,
    cand: &CandidateCtx,
) -> bool {
    let Some(condition) = condition else {
        return true;
    };
    let scope = scope.expect("a condition evaluation needs a window scope");
    install_vocab();
    bump(&guard_cost::COND_EVALS);
    #[cfg(feature = "bot-cost")]
    let t0 = std::time::Instant::now();
    let ok = scope.eval(&condition.cond, cand);
    #[cfg(feature = "bot-cost")]
    guard_cost::COND_EVAL_NS.fetch_add(
        t0.elapsed().as_nanos() as u64,
        std::sync::atomic::Ordering::Relaxed,
    );
    if !ok {
        bump(&guard_cost::SKIPPED_BY_CONDITION);
    }
    ok
}

/// The one shared gate: `admits = cond(window, candidate) && guard(...)`.
/// Every path that asks a guard goes through this -- counteraction offers,
/// hook dispatch, play gates / skill gates, the view's `playable` flags, the
/// bot paths, `rules-native`. No caller may call a guard directly: with
/// clauses removed from the guards (G4), skipping the condition would admit
/// what it should reject.
///
/// `guard` returns `Ok(true)` = the residual guard admits. A rejecting
/// condition short-circuits before the wasm guard is ever instantiated.
#[inline]
pub fn admits<E, F: FnOnce() -> Result<bool, E>>(
    condition: Option<&CompiledCondition>,
    scope: Option<&WindowScope>,
    cand: &CandidateCtx,
    guard: F,
) -> Result<bool, E> {
    if !condition_allows(condition, scope, cand) {
        return Ok(false);
    }
    bump(&guard_cost::GUARD_ASKED);
    let ok = guard()?;
    Ok(ok)
}

/// [`admits`] for the `On::Play` gate shape (`Ok(None)` = playable,
/// `Ok(Some(why))` = blocked). A rejecting condition **is** a block -- the
/// entry is part of the decision -- and the gate is skipped. `blocked`
/// supplies the reason the caller shows (so the UI/i18n remains in the caller's
/// hands).
#[inline]
pub fn admits_gate<T, E, F: FnOnce() -> Result<Option<T>, E>>(
    condition: Option<&CompiledCondition>,
    scope: Option<&WindowScope>,
    cand: &CandidateCtx,
    blocked: impl FnOnce() -> T,
    gate: F,
) -> Result<Option<T>, E> {
    if !condition_allows(condition, scope, cand) {
        bump(&guard_cost::GUARD_ASKED);
        return Ok(Some(blocked()));
    }
    bump(&guard_cost::GUARD_ASKED);
    let why = gate()?;
    Ok(why)
}

/// `admits` for a pure "does this entry apply" question with no residual
/// guard at all (`condition` only). Used when the guard was deleted (`None`) in G4.
#[inline]
pub fn admits_condition(
    condition: Option<&CompiledCondition>,
    scope: Option<&WindowScope>,
    cand: &CandidateCtx,
) -> bool {
    if !condition_allows(condition, scope, cand) {
        return false;
    }
    bump(&guard_cost::GUARD_ASKED);
    true
}

// ---------------------------------------------------------------------------
// Window / candidate snapshots (docs/GUARDS.md §4.2)
// ---------------------------------------------------------------------------

/// Build the window snapshot once per trigger / chain window and reuse it
/// across every candidate probe in that window ([`WindowScope`]). This is
/// where the G1 savings live: ~48 900 counteract probes share ~250 windows.
/// Build the `state(p, key)` map: `MatchPlayer.state` rows plus every
/// [`bandori_std::cel::STATE_KEYS`] sugar row (shared with `ir_fill`).
fn fill_state_map<S: SnapSrc>(world: &S, p: i32) -> std::collections::BTreeMap<String, i64> {
    use bandori_std::cel::{KEY_CHARGE, KEY_CRYSTALS, KEY_GROUP, KEY_PERSONA, STATE_KEYS};
    let mut state: std::collections::BTreeMap<String, i64> = world
        .state_entries(p)
        .into_iter()
        .map(|(k, v)| (k, v as i64))
        .collect();
    state.insert(
        KEY_CHARGE.to_string(),
        world.held_count(p, KEY_CHARGE) as i64,
    );
    state.insert(
        KEY_CRYSTALS.to_string(),
        world.group_pool(p, KEY_CRYSTALS) as i64,
    );
    state.insert(
        KEY_PERSONA.to_string(),
        id_of(&world.persona_name(p).unwrap_or_default()),
    );
    state.insert(
        KEY_GROUP.to_string(),
        id_of(&world.group_name(p).unwrap_or_default()),
    );
    for k in STATE_KEYS {
        state.entry((*k).to_string()).or_insert(0);
    }
    state
}

pub fn fill_window<S: SnapSrc>(world: &S) -> WindowCtx {
    let t = world.trigger();
    let tile_ids = collect_tile_ids(world);
    let mut tile_kinds = Vec::new();
    let mut tile_attrs = std::collections::BTreeMap::new();
    let mut tile_classes = Vec::new();
    for tile in 0..world.tile_count() {
        // Generic tile queries (kind / attr / class tables).
        fill_tile_generic(
            world,
            tile,
            &mut tile_kinds,
            &mut tile_attrs,
            &mut tile_classes,
        );
    }

    let players: Vec<PlayerSnap> = (0..world.player_count())
        .map(|p| {
            let mut snap = PlayerSnap {
                money: world.money(p) as i64,
                hand: world.hand_size(p) as i64,
                pos: world.player_pos(p) as i64,
                out: world.player_out(p) as i64,
                state: fill_state_map(world, p),
                tiles: world.owned_count(p) as i64,
                gains: world.gains_this_turn(p) as i64,
                targeted: world.targeted_count(p) as i64,
                ..PlayerSnap::default()
            };
            rules_cond::fill_named_layers(&mut snap);
            snap
        })
        .collect();

    let chain: Vec<ChainLink> = t
        .effects
        .iter()
        .map(|e| ChainLink {
            kind: e.kind.clone(),
            from: e.from as i64,
            hits: e.target as i64,
        })
        .collect();

    let mv = MoveSnap {
        // Match the guest's `trigger::move_roll()` (`card-sdk/ctx.rs`): a
        // negative face is the pre-cast sentinel (`value = -1` on the `roll`
        // pre-trigger) and reads as `null`, so `move.roll != null` means "a
        // real face exists" exactly as the guards wrote it.
        roll: t
            .mv
            .as_ref()
            .and_then(|m| m.roll)
            .filter(|&r| r >= 0)
            .map(|r| r as i64),
        kind: t.mv.as_ref().map(|m| m.kind as i64),
        remaining: t.mv.as_ref().map(|m| m.remaining).unwrap_or(0) as i64,
        // `t.Move.Main` (`trigger::move_is_main()` in the guest) lives on the
        // trigger itself, not the move payload.
        is_main_move: t.is_main_move,
        // `t.Move.Dir` (`trigger::move_dir()` in the guest) -- 1 forward,
        // -1 backward; the trigger default is 1 when no move caused it.
        dir: t.mv.as_ref().map(|m| m.dir.as_i32() as i64).unwrap_or(1),
        tags: t
            .mv
            .as_ref()
            .map(|m| m.tags.iter().map(|(k, v)| (k.clone(), *v as i64)).collect())
            .unwrap_or_default(),
        by_skill: t.mv.as_ref().map(|m| m.by_skill).unwrap_or(false),
        rolled: t.mv.as_ref().map(|m| m.rolled).unwrap_or(false),
        effective: t.mv.as_ref().map(|m| m.effective).unwrap_or(0) as i64,
        from: t.mv.as_ref().map(|m| m.from).unwrap_or(-1) as i64,
    };

    let tile = TileSnap {
        id: t.tile as i64,
        position: t.position as i64,
        owner: if t.tile >= 0 {
            world.tile_owner(t.tile) as i64
        } else {
            -1
        },
        houses: if t.tile >= 0 {
            world.houses_of(t.tile) as i64
        } else {
            0
        },
        mortgaged: if t.tile >= 0 {
            world.mortgaged_of(t.tile) as i64
        } else {
            0
        },
        price: if t.tile >= 0 {
            world.tile_price(t.tile) as i64
        } else {
            0
        },
    };

    WindowCtx {
        kind: t.kind.spelling().into_owned(),
        actor: t.player_id as i64,
        target: t.target as i64,
        tile,
        tile_at: world.tile_standing_map(),
        value: t.value as i64,
        step: t.step as i64,
        by: t.by_card.map(|b| b as i64).unwrap_or(-1),
        pay_is_rent: t.pay.map(|p| p.is_rent).unwrap_or(false),
        pay_kind: t.pay.map(|p| p.kind.as_i32() as i64).unwrap_or(-1),
        pay_is_fixed: t
            .pay
            .map(|p| (p.shape == game_core::engine::PayShape::Fixed) as i64)
            .unwrap_or(0),
        pay_total_stage: t.pay.map(|p| p.total_stage).unwrap_or(true),
        pay_split_total: t.pay.map(|p| p.split_total).unwrap_or(false),
        charge_is_skill: t.charge_skill,
        subject_range_card: world.subject_range_card(),
        extreme_armed: world.extreme_armed(),
        pending_negation: world.pending_negation(),
        chain_depth: world.chain_depth(),
        settle_tile: t.settle_tile as i64,
        settle_owner: if t.settle_tile >= 0 {
            world.tile_owner(t.settle_tile) as i64
        } else {
            -1
        },
        settle_houses: if t.settle_tile >= 0 {
            world.houses_of(t.settle_tile) as i64
        } else {
            0
        },
        settle_mortgaged: t.settle_tile >= 0 && world.mortgaged_of(t.settle_tile) != 0,
        settle_outcome: t.outcome.map(|o| o.as_i32() as i64).unwrap_or(-1),
        mv,
        roll_source: t.roll_source.as_i32() as i64,
        roll_purpose: t.roll.as_ref().map(|r| r.purpose as i64).unwrap_or(-1),
        roll_rerolled: t.roll.as_ref().map(|r| r.rerolled).unwrap_or(false),
        roll_unused_face: t.roll.as_ref().map(|r| r.unused_face as i64).unwrap_or(-1),
        // `abnormal` is the AbnormalGate window, not "this link was negated".
        // There is no `t.Abnormal` bool on `Trigger`; the closest signal is the
        // trigger kind itself.
        abnormal: matches!(t.kind, crate::TriggerKind::Abnormal),
        chain,
        turn_player: world.turn_player() as i64,
        turn_key: world.turn_key() as i64,
        trigger_card: match t.card.as_deref() {
            Some(card) if !card.is_empty() => id_of(card),
            _ => 0,
        },
        trigger_card_is_skill: t.card.as_deref().is_some_and(|c| c.starts_with("skill:")),
        name: t.name.clone().unwrap_or_default(),
        players,
        tile_ids,
        // Field names come from `rules_cond::ctx::WindowCtx` (out of scope).
        tile_kinds,
        tile_attrs,
        tile_classes,
        tile_count: world.tile_count() as i64,
        tile_owners: (0..world.tile_count())
            .map(|t| world.tile_owner(t) as i64)
            .collect(),
        plan_fixed_roll: (world.fixed_roll() >= 0).then(|| world.fixed_roll() as i64),
        resolving: world.resolving().into_iter().map(|c| (c, 1)).collect(),
    }
}

/// Play-gate window (docs/GUARDS.md §4.4 item 3): `cant_play` / skill gates have
/// **no** `Trigger` to source a window from -- same schema with `kind` absent
/// (`TriggerKind::None`). Everything else is ambient world state, actor = the
/// player being asked. Built once per ask; reused across the cards of one view.
pub fn fill_window_ambient<S: SnapSrc>(world: &S, player_id: i32) -> WindowCtx {
    let tile_ids = collect_tile_ids(world);
    let mut tile_kinds = Vec::new();
    let mut tile_attrs = std::collections::BTreeMap::new();
    let mut tile_classes = Vec::new();
    for tile in 0..world.tile_count() {
        fill_tile_generic(
            world,
            tile,
            &mut tile_kinds,
            &mut tile_attrs,
            &mut tile_classes,
        );
    }
    let players: Vec<PlayerSnap> = (0..world.player_count())
        .map(|p| {
            let mut snap = PlayerSnap {
                money: world.money(p) as i64,
                hand: world.hand_size(p) as i64,
                pos: world.player_pos(p) as i64,
                out: world.player_out(p) as i64,
                state: fill_state_map(world, p),
                tiles: world.owned_count(p) as i64,
                gains: world.gains_this_turn(p) as i64,
                targeted: world.targeted_count(p) as i64,
                ..PlayerSnap::default()
            };
            rules_cond::fill_named_layers(&mut snap);
            snap
        })
        .collect();
    WindowCtx {
        kind: String::new(),
        actor: player_id as i64,
        target: -1,
        tile: TileSnap {
            id: world.player_pos(player_id) as i64,
            position: world.player_pos(player_id) as i64,
            owner: {
                let t = world.player_pos(player_id);
                if t >= 0 {
                    world.tile_owner(t) as i64
                } else {
                    -1
                }
            },
            houses: 0,
            mortgaged: 0,
            price: 0,
        },
        tile_at: world.tile_standing_map(),
        value: 0,
        step: 0,
        by: -1,
        pay_is_rent: false,
        pay_kind: -1,
        pay_is_fixed: 0,
        pay_total_stage: true,
        pay_split_total: false,
        charge_is_skill: false,
        subject_range_card: false,
        extreme_armed: false,
        pending_negation: 0,
        chain_depth: 0,
        settle_tile: -1,
        settle_owner: -1,
        settle_houses: 0,
        settle_mortgaged: false,
        settle_outcome: -1,
        mv: MoveSnap::default(),
        roll_source: 0,
        roll_purpose: -1,
        roll_rerolled: false,
        roll_unused_face: -1,
        abnormal: false,
        chain: Vec::new(),
        turn_player: world.turn_player() as i64,
        turn_key: world.turn_key() as i64,
        // No trigger: no card. `trigger_card == card.id` is false here.
        trigger_card: 0,
        trigger_card_is_skill: false,
        // No trigger: no counter / message name either.
        name: String::new(),
        players,
        tile_ids,
        // Field names come from `rules_cond::ctx::WindowCtx` (out of scope).
        tile_kinds,
        tile_attrs,
        tile_classes,
        tile_count: world.tile_count() as i64,
        tile_owners: (0..world.tile_count())
            .map(|t| world.tile_owner(t) as i64)
            .collect(),
        plan_fixed_roll: (world.fixed_roll() >= 0).then(|| world.fixed_roll() as i64),
        resolving: world.resolving().into_iter().map(|c| (c, 1)).collect(),
    }
}

/// ABI v56: fill one tile's kind / attr / class rows for the window snapshot.
fn fill_tile_generic<S: SnapSrc>(
    world: &S,
    tile: i32,
    tile_kinds: &mut Vec<String>,
    tile_attrs: &mut std::collections::BTreeMap<(i64, String), i64>,
    tile_classes: &mut Vec<(i64, i64, String)>,
) {
    // Kind: ruleset-supplied wire spelling (no engine kind table).
    tile_kinds.push(world.tile_kind_of(tile));

    // Attrs: the seven documented fields.
    for attr in ["group", "tier", "price", "house", "area", "rent", "index"] {
        tile_attrs.insert(
            (tile as i64, attr.to_string()),
            world.tile_attr(tile, attr) as i64,
        );
    }

    // Classes: the ruleset vocabulary plus `color:<g>` for groups present on
    // the board. `player = -1` plus each live seat.
    let classes = class_names();
    if world.tile_class_rows(tile, &classes, tile_classes) {
        return;
    }
    let players: Vec<i32> = std::iter::once(-1).chain(0..world.player_count()).collect();
    for &p in &players {
        for c in &classes {
            if world.tile_in(p, tile, c.as_str()) {
                tile_classes.push((p as i64, tile as i64, c.clone()));
            }
        }
    }
}

/// The class vocabulary `tile_in` is probed over (built once).
pub fn class_names() -> Vec<String> {
    // Ruleset-registered class names, plus the generic colour classes.
    let mut classes: Vec<String> = crate::tile_class::class_names();
    for g in -2..=32 {
        classes.push(format!("color:{g}"));
    }
    classes
}

/// Every board name -> id, so `tile_named('the game车站')` / `tile_named('the start square')`
/// resolve to the same id the guest's `ctx::tile_named` returns. Unknown names
/// remain out of the map; the CEL `tile_named` answers `-1` for those (matching
/// the guest), never tile 0.
pub fn collect_tile_ids<S: SnapSrc>(world: &S) -> std::collections::BTreeMap<String, i64> {
    let mut tile_ids = std::collections::BTreeMap::new();
    for tile in 0..world.tile_count() {
        let name = world.tile_name(tile);
        if !name.is_empty() {
            tile_ids.insert(name, tile as i64);
        }
    }
    // Legacy §2.1 sample aliases (ruleset tile-name bindings): resolve through
    // the same `tile_named` lookup so a kind-spelled name still works if a
    // board ever carries one.
    for name in ["start", "shop", "deed", "agent", "venue"] {
        let id = world.tile_named(name);
        if id >= 0 {
            tile_ids.insert(name.to_string(), id as i64);
        }
    }
    tile_ids
}

/// Per-candidate overlay: the card + seat being probed. Built per (card, seat)
/// inside a window -- much cheaper than a window, so a fresh value is fine.
pub fn fill_candidate<S: SnapSrc>(world: &S, owner: i32, card: &str, placed: bool) -> CandidateCtx {
    let p = owner;
    let mut cand = CandidateCtx {
        owner: owner as i64,
        owner_money: world.money(p) as i64,
        owner_hand: world.hand_size(p) as i64,
        owner_pos: world.player_pos(p) as i64,
        owner_out: world.player_out(p) as i64,
        owner_tiles: world.owned_count(p) as i64,
        card_id: id_of(card),
        card_placed: placed,
        card_counters: world
            .card_counter_names(p, card)
            .into_iter()
            .map(|n| {
                let v = world.card_counter(p, card, &n) as i64;
                (n, v)
            })
            .collect(),
        card_tile: if placed {
            let t = world.card_tile(p, card);
            (t >= -1).then_some(t as i64)
        } else {
            None
        },
        slots: Default::default(),
        // Non-zero named counters only: `held('name')` missing = 0, so the
        // zero entries are exactly the absent ones. Same data
        // `ctx::held_names` / `ctx::held` read.
        held_names: world
            .held_names(p, "")
            .into_iter()
            .map(|n| {
                let v = world.held_count(p, &n) as i64;
                (n, v)
            })
            .collect(),
        // TODO(规则书): the blocked-group list is never filled, so
        // `cand_has('blocked', …)` / the `blocked(b)` sugar always answers
        // false on the CEL path. The IR path (`ir_fill`) does fill
        // `cand_pairs` from the world's `blocked_bands`, so the two evaluators
        // disagree. No production guard string reads it yet; wire the skill
        // dispatch's block list in here before one does.
        blocked_groups: Vec::new(),
        ..CandidateCtx::default()
    };
    fill_candidate_extras(world, owner, &mut cand, true);
    cand
}

/// `fill_candidate`, but every `card.*` instance read resolves through `uid`
/// instead of the first copy of `card`. Used where the candidate **is** the
/// running card (its own `condition`), so two copies of one id answer separately.
pub fn fill_candidate_uid<S: SnapSrc>(
    world: &S,
    owner: i32,
    card: &str,
    uid: i32,
    placed: bool,
) -> CandidateCtx {
    let mut cand = fill_candidate(world, owner, card, placed);
    if uid < 0 {
        return cand;
    }
    cand.uid = uid as i64;
    cand.card_counters = world
        .counter_names_at(uid)
        .into_iter()
        .map(|n| {
            let v = world.counter_at(uid, &n) as i64;
            (n, v)
        })
        .collect();
    if placed {
        let t = world.tile_at(uid);
        // `tile_at` answers `-1` for unplaced / unknown, which is a valid
        // `card_tile` (with the owner), not `None`.
        cand.card_tile = Some(t as i64);
    }
    cand
}

/// Slot names any condition reads (`slot('…')`). Each is a bare player-state
/// key -- the same one `ctx::slot(player_id, name)` reads via
/// `CardWorld::slot`, **not** a `slot:`-prefixed alias (that mismatch made
/// `slot('lastWalk') > 0` read 0 and silently close a counteraction window).
/// Extend this list when a new `slot('…')` shows up in a `condition`.
pub const SLOT_NAMES: &[&str] = &[
    "asUsualTurn",
    "lastWalk",
    // `追逐梦想的步伐` pass tag (`ctx::set_slot(player_id, SLOT_TAG, 1)`).
    "lock_dream_tag",
    // `甜甜圈爱好者` half-price window (`state::set(player_id, HALF, 1)`).
    "skill.manaDonut.half",
    // `（沙绫）总有一天要给这片天空命名` passed instance uid (`ctx::set_slot(player_id, SLOT_PASSED, ctx::self_uid())`).
    "saaya_sky_passed",
    // `one_of_us` partner seat+1 (`ctx::set_slot(owner, "one_of_us_partner", partner+1)`).
    "one_of_us_partner",
    // `no_road` designated rent-receiver seat (`ctx::set_slot(player_id, "noRoad.who", who)`).
    "noRoad.who",
    // `骰子已经掷下` turn-key lock, current spelling
    // (`ctx::set_slot(player_id, state_key::NO_COUNTERACT_TURN, turn_key)`) --
    // the name the card writes and its counter condition reads.
    "noCounteractTurn",
    // The same lock's older spelling: an older build's served `condition` blob still
    // reads `slot('diceCastActive')`, and build rulesets load under this glue.
    "diceCastActive",
    // `Change the world` once-per-turn tag -- a player slot before the latch
    // moved onto the instance's `cw_turn` counter; an older build's served `condition`
    // blob still reads `slot('change_world_turn')`, so keep it resolvable.
    "change_world_turn",
    // `here_the_world` held-cards count (`ctx::set_slot(player_id, SLOT_HELD_LEN, n)`).
    "here_held_len",
    // `想要成为人类` armed-boost latch (`ctx::set_slot(player_id, SLOT_BOOST, …)`,
    // total + 1); the `DiceRollAdd` filter pre reads it (G03).
    "want_human_boost",
    // `（灯）诗超绊` due-payment latch (`state::set(player_id, DUE, ...)`).
    "skill.tomoriPoem.due",
    // Deferred settle payment bend, live after the skill / borrower left play.
    "skill.tomoriPoem.halfPrice",
    // `（莉莉）坚定决心` passed-this-turn latch (`state::set(player_id, PASSED, ...)`).
    "skill.rimiResolve.passed",
    // `（鸫）素日日常` owed-money latch (`state::set(player_id, OWED, ...)`).
    "skill.tsugumiPlain.owed",
    // Standard player-state keys used by skill body-top checks.
    "skillState",
    // "charge" is not a state key -- it is a held token of the persona-skill
    // instance. The cond-ir `charge(p)` reader sources it from the token store.
    "skill.aveMujica.inTwo",
    "skill.ras.taken",
    "skill.roselia.first",
    "skill.sumimi.got",
    "skill.asahiAim.first",
    "skill.kasumiGroup.start",
    "skill.kanonLost.silent",
    "skill.soyoClear.armed",
    "skill.soyoClear.penalty",
    // The landing the re-colour wrote (`tile + 1`) and the saved-amount
    // baseline `skill:长崎素世:通透的颜色`'s `settleAfter` gate reads
    // (「若以此法单次免除了至少1500资金的[支付]」).
    "skill.soyoClear.coloured",
    "skill.soyoClear.waived",
    "skill.chuchu.builtLast",
    "skill.nyamuStream.state",
    "skill.mutsumiActor.state",
    "skill.kaedeSupport.state",
    "skill.sakikoLife.state",
    "skill.uikaImprisoned.state",
    "skill.kokoroPractice.waived",
    "skill.misakiOther.charge",
    "skill.uikaIdol.charge",
    "skill.takiCrychic.armed",
    // `soyo_crychic` teleport one-shot flag (`state::set(player_id, ARMED, 1)`).
    "skill.soyoCrychic.armed",
    // `CRYCHIC:春日影` borrower stand-down -- the borrowing card runs the
    // borrowed plan bodies itself while this is set (`state::set(player_id,
    // BORROWED, 1)`).
    "skill.soyoCrychic.borrowed",
    "skill.chuchu.builtThis",
    // `kaoru_thief` mark-turn latch (`ctx::set_slot(player_id, TURN, turn_key)`).
    "kaoru_thief_turn",
    // `umiri_card` user seat+1 (`ctx::set_slot(holder, USER_KEY, user + 1)`).
    "umiri_user",
    // `dream_ahead` overflow counter (`ctx::inc_slot(player_id, SLOT_X, 1)`).
    "dream_ahead_x",
    // PP fan counters (`skill_groups::fans::{UP,DOWN}` in the state dict).
    "ppFansUp",
    "ppFansDown",
    // `detour` next-roll 1d6 arm (`state::set(player_id, NEXT_ROLL, ...)`); the
    // `DiceRollPlan` condition reads the latched value.
    "latch:detour_next_roll",
    "latch:tsugu_ycm_discount",
    "latch:maze_warehouse_free_buy",
    "latch:council_check_no_build",
    "latch:nfo_gain",
    // `sayo` / `sayo_play` once-per-turn lock (`state::set(player_id, USED, turn_key)`).
    "skill.sayoThorns.used",
    // `nyamu` flip count (`state::set(player_id, FLIPPED, n)`).
    "skill.nyamu.flipped",
    // `nyamu` post-gain pot X latched at the payment declaration for
    // the pure `PaySplitAdd` filter (`state::set(player_id, BUMP_X, x)`).
    "skill.nyamu.bumpX",
    // `hina` borrowed-skill index (`state::set(player_id, BORROWED, k)`).
    "skill.hinaLottery.borrowed",
    // `arisa` passed-station latch (`ctx::set_slot(player_id, …, 1)`).
    "skill.arisa.passedStation",
    // `uika` 1d6 bonus count (`state::set(player_id, BONUS, n)`).
    "skill.uikaImprisoned.bonus",
    // `shifune` 尽力了吗: rolls left on the pair / the spell latch that keeps
    // the pay bend and build kickback up. The plan filter that adds the ±1d6
    // reads both (`On::Filter(Filter::DiceRollPlan(…))`).
    "skill.tukushiTry.left",
    "skill.tukushiTry.spell",
    // `shifune`'s paired partner seat; the plan filter admits either seat.
    "skill.tukushiTry.partner",
    // `star_beat` banked build layers (`ctx::inc_slot(player_id, "star_beat.layers", ±1)`).
    "star_beat.layers",
    // `no_breakup` armed marker (`ctx::set_slot(player_id, "latch:nb_armed", 1)`,
    // cleared by either `tileResolved` terminal).
    "nb_armed",
    // Fixture-only (COND-01): `TEST:condLiveProbe` bumps it in an earlier entry
    // of the same window; the next entry's condition must see the write.
    "cond.live",
];

/// Read one [`SLOT_NAMES`] key off a player. A latch stored under the
/// engine's `latch:` crossing prefix wins over the bare key, so a card may
/// arm a latch under either convention and a condition's `slot('name')`
/// still sees it.
pub fn slot_value<S: SnapSrc>(world: &S, owner: i32, name: &str) -> i64 {
    let v = world.state_get(owner, name);
    if v != 0 {
        return v as i64;
    }
    world.state_get(owner, &format!("latch:{name}")) as i64
}

/// Fill the per-candidate slot / token tables a condition may read
/// (`slot('asUsualTurn')`, `held(kind)`). Only worth the copy when the
/// condition actually names them -- the caller can pass `false` otherwise.
pub fn fill_candidate_extras<S: SnapSrc>(
    world: &S,
    owner: i32,
    cand: &mut CandidateCtx,
    with_slots: bool,
) {
    if with_slots {
        // The schema's `slot(name)` is per-card latch state keyed by name.
        // The host stores latches as bare player-state keys -- the same key
        // `ctx::slot(player_id, name)` reads through `CardWorld::slot`.
        for name in SLOT_NAMES {
            let v = slot_value(world, owner, name);
            // Register both spellings so a condition may write either the bare
            // name or the `latch:`-prefixed key.
            cand.slots.insert(name.to_string(), v);
            cand.slots.insert(format!("latch:{name}"), v);
        }
    }
}

/// A window scope helper: build once, evaluate every candidate against it.
pub fn window_scope(win: &WindowCtx) -> WindowScope {
    WindowScope::new(win)
}

/// [`window_scope`] for a snapshot built just for it (no copy of the tables).
pub fn window_scope_owned(win: WindowCtx) -> WindowScope {
    WindowScope::from_owned(win)
}
