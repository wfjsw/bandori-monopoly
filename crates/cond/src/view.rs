//! The read-only query surface a condition evaluates against.
//!
//! One vocabulary: a condition and a guard read the world through the same
//! names (the card SDK's `ctx::*` read-only host queries, flattened). The
//! host implements [`CondView`] for its live snapshot (`game-rules`'s
//! `LiveSnap` / `SnapView`, `rules-native`'s mirror); [`crate::ctx::WindowCtx`]
//! + [`crate::ctx::CandidateCtx`] implement it for the eager snapshot the
//!   tests and the precompiled-conds runtime use.
//!
//! Accessors are **lazy** in principle: [`crate::vocab`]'s getters call the
//! view on demand. The evaluator still **eagerly** copies the used names into
//! the CEL context (see `eval.rs`) because a CEL `Context` wants owned
//! `'static` values -- a live trait-object indirection per probe measured
//! slower than the copy (GUARDS.md §4.2b).

/// Read-only queries a condition name may make. Int-only: every accessor
/// returns `i64` (or `bool`, bound as a CEL bool).
///
/// Seat ids are `0..player_count`; `-1` means "none". Tile ids are board
/// indices (`-1` = no tile). `slot` / `tok` are the candidate's latches.
pub trait CondView {
    // -- window / trigger ---------------------------------------------------
    /// Trigger kind wire **spelling** (`kind` / `trigger.kind`): engine
    /// camelCase or `"r:{key}:{id}"`. CEL `kind` is a string.
    /// `Cow` because a ruleset spelling is formatted (`"r:{key}:{id}"`).
    fn kind(&self) -> std::borrow::Cow<'_, str>;
    /// Trigger actor seat (`actor`), `-1` = none.
    fn actor(&self) -> i64;
    /// Trigger target seat (`target`), `-1` = none.
    fn target(&self) -> i64;
    /// The trigger's tile (`tile.id`), `-1` = none.
    fn tile_id(&self) -> i64;
    /// `tile.position` -- the board slot the event happened at (`-1` where
    /// there is none). Equal to `tile.id` without a swap.
    fn tile_position(&self) -> i64 {
        self.tile_id()
    }
    fn tile_owner(&self) -> i64;
    fn tile_houses(&self) -> i64;
    fn tile_mortgaged(&self) -> i64;
    fn tile_price(&self) -> i64;
    /// The amount involved (`value`).
    fn value(&self) -> i64;
    fn step(&self) -> i64;
    /// `by_card` owner seat (`by`), `-1` = none.
    fn by(&self) -> i64;
    fn pay_is_rent(&self) -> bool;
    /// The pending payment's wire kind (`pay_kind`), `-1` = no payment.
    fn pay_kind(&self) -> i64;
    /// 1 = the pending payment's shape is `Fixed` (`pay_is_fixed`).
    fn pay_is_fixed(&self) -> i64;
    /// Is the pending payment a command total (`pay_total_stage`); neutral
    /// `true` without a payment.
    fn pay_total_stage(&self) -> bool;
    /// Is this the one window of a 「[分摊]」 command total
    /// (`pay_split_total`)?
    fn pay_split_total(&self) -> bool;
    /// The `ChargePaying` window came from a skill cost (`charge_is_skill`).
    fn charge_is_skill(&self) -> bool;
    /// Does the answered subject card declare `RANGE_CARD`?
    fn subject_range_card(&self) -> bool;
    /// Is an extreme armed for this play?
    fn extreme_armed(&self) -> bool;
    /// Declared, unresolved negating answers on the answered link.
    fn pending_negation(&self) -> i64;
    /// Depth of the offered link, 0 = the root.
    fn chain_depth(&self) -> i64;
    /// The innermost open settle's tile (`settle.tile`), `-1` = no settle.
    fn settle_tile(&self) -> i64;
    /// `settle.owner` -- `-1` = no settle / unowned.
    fn settle_owner(&self) -> i64;
    /// `settle.houses`.
    fn settle_houses(&self) -> i64;
    /// `settle.mortgaged`.
    fn settle_mortgaged(&self) -> bool;
    /// `settle.outcome` -- `-1` = not finished / no settle.
    fn settle_outcome(&self) -> i64;
    /// Move face (`move.roll`), `-1` = none (binds CEL `null`).
    fn move_roll(&self) -> i64;
    /// Move kind (`move.kind`), `-1` = none (binds CEL `null`).
    fn move_kind(&self) -> i64;
    fn move_remaining(&self) -> i64;
    /// `t.Move.Main` (`move.is_main_move`).
    fn move_main(&self) -> bool;
    /// `move.by_skill` -- the move was shaped or started by a skill.
    fn move_by_skill(&self) -> bool;
    /// `move.rolled` -- a die was cast for this walk.
    fn move_rolled(&self) -> bool;
    /// `move.effective` -- the length the move will take.
    fn move_effective(&self) -> i64;
    /// The move's actual start tile (`trigger::move_from()`), `-1` = none.
    /// A planned start is stamped here before the roll windows.
    fn move_from(&self) -> i64 {
        -1
    }
    /// `t.Move.Dir` (`move.dir`) -- 1 forward, -1 backward; `1` when the
    /// window has no move (matches the guest's `trigger::move_dir()`).
    fn move_dir(&self) -> i64;
    /// `move.tag(name)` -- the move's per-card tag counter
    /// (`t.Move.Tags`, `trigger::move_tag(name)`); missing name = 0.
    fn move_tag_named(&self, name: &str) -> i64;
    /// Eager table for `move.tag(name)` (window-scope, not per-candidate).
    fn move_tag_table(&self) -> Vec<(String, i64)>;
    /// The cards whose bodies are currently resolving (`resolving('id')`);
    /// absent = nothing resolving.
    fn resolving_table(&self) -> Vec<(String, i64)> {
        Vec::new()
    }
    fn roll_source(&self) -> i64;
    /// The roll's purpose (`0` = effect, `1` = move); `-1` outside a roll.
    fn roll_purpose(&self) -> i64;
    /// Has the roll transaction more than one cast?
    fn roll_rerolled(&self) -> bool;
    /// The face a pick did not take (`-1` = none).
    fn roll_unused_face(&self) -> i64;
    fn abnormal(&self) -> bool;
    fn turn_player(&self) -> i64;
    fn turn_key(&self) -> i64;
    /// Effect-chain length (`effect.count` / `chain.count`).
    fn chain_count(&self) -> i64;
    /// Chain link kind **spellings**, in order. The IR `SetId::ChainKinds`
    /// bitset stores `id_of(spelling)` of each (a 128-bit set keyed by the
    /// same hash string literals bake to).
    fn chain_kinds(&self) -> Vec<String>;
    /// Chain link `hits` seats, in order.
    fn chain_hits(&self) -> Vec<i64>;
    /// The trigger's card id hash (`trigger_card`), same encoding as
    /// [`CondView::card_id`] -- comparable to `card.id` and to a card-id
    /// literal (`id_of("…")`). `0` when the trigger carries no card.
    fn trigger_card(&self) -> i64;
    /// The trigger's card is a `skill:` card (`card.is_skill`).
    fn trigger_card_is_skill(&self) -> bool {
        false
    }
    /// The trigger's counter / message name hash (`counter_name`), same
    /// encoding as [`crate::id_of`] -- `Trigger.name` on a `CounterChanged`
    /// hook (the counter name) or an `On::Message` entry (the message name).
    /// `0` when empty. `counter_is('cp')` is the string spelling.
    fn counter_name(&self) -> i64;

    // -- candidate / owner --------------------------------------------------
    /// The candidate's owner seat (`owner` / `owner.id`).
    fn owner(&self) -> i64;
    /// Owner overlay (`owner.money` etc.). Same numbers as `money(owner())`
    /// in a well-filled snapshot; the overlay is the per-probe answer.
    fn owner_money(&self) -> i64;
    fn owner_hand(&self) -> i64;
    fn owner_pos(&self) -> i64;
    fn owner_out(&self) -> i64;
    fn owner_stay(&self) -> i64 {
        self.state(self.owner(), "stay")
    }
    fn owner_stun(&self) -> i64 {
        self.state(self.owner(), "stun")
    }
    fn owner_exile(&self) -> i64 {
        self.state(self.owner(), "exile")
    }
    fn owner_tiles(&self) -> i64;
    /// The candidate card's id hash (`card.id`).
    fn card_id(&self) -> i64;
    /// Is the candidate's running instance in play (`card.placed`)?
    fn card_placed(&self) -> bool;
    /// Named counter `name` on the candidate instance (`card.counter('name')`).
    /// The host maps wire names onto its counter fields; missing = 0.
    fn card_counter(&self, name: &str) -> i64;
    /// Per-card latch (`slot(name)`); missing = 0.
    fn slot(&self, name: &str) -> i64;
    /// Per-card token counter (`tok('name')`, the guest's `ctx::tok(owner,
    /// name)`); missing = 0.
    fn held_named(&self, name: &str) -> i64;
    /// Membership list behind `cand_has(key, x)`. Missing key = empty list.
    /// The key is the host's set name (the bake string content installs).
    fn cand_set(&self, key: &str) -> Vec<i64>;

    // -- player table (any seat) -------------------------------------------
    fn money(&self, seat: i64) -> i64;
    fn hand(&self, seat: i64) -> i64;
    fn pos(&self, seat: i64) -> i64;
    fn out(&self, seat: i64) -> i64;
    fn stay(&self, seat: i64) -> i64 {
        self.state(seat, "stay")
    }
    fn stun(&self, seat: i64) -> i64 {
        self.state(seat, "stun")
    }
    fn exile(&self, seat: i64) -> i64 {
        self.state(seat, "exile")
    }
    /// In the game and standing on a board square (`!out && !exiled`).
    fn present(&self, seat: i64) -> bool {
        self.out(seat) == 0 && self.exile(seat) == 0
    }
    /// The seat's player-state value for `key` (`state(p, 'key')` /
    /// `MatchPlayer.state`). Missing = 0.
    ///
    /// Hosts match-dispatch the keyed int reads. Engine keys (`"stay"`,
    /// `"stun"`, `"stunStart"`, `"exile"`, …) come from `MatchPlayer.state`;
    /// content sugar keys are whatever the ruleset's `CondExt` bakes (see
    /// docs/GUARDS.md §4.2b for this ruleset's table). One door: sugar lowers
    /// to `state(p, key)`.
    fn state(&self, seat: i64, key: &str) -> i64;
    /// Every `(seat, key, value)` row for the baked `state` table. The eager
    /// evaluator copies this into `_state`; missing pairs answer 0. Must agree
    /// with [`CondView::state`].
    fn state_table(&self) -> Vec<(i64, String, i64)>;
    /// Owned-tile count.
    fn tiles(&self, seat: i64) -> i64;
    /// Seat count (for `neighbor`).
    fn seat_count(&self) -> i64;

    // -- board --------------------------------------------------------------
    /// `tile_named(name) -> id`; `-1` when unknown (the guest's convention).
    fn tile_named(&self, name: &str) -> i64;
    /// ABI v56: `tile_is(tile, kind)` -- data tile kind by wire spelling.
    fn tile_is(&self, tile: i64, kind: &str) -> bool;
    /// ABI v56: `tile_attr(tile, attr)` -- generic i32 field read.
    /// `kind` / `color` strings are [`Self::tile_is`] / future string attrs.
    fn tile_attr(&self, tile: i64, attr: &str) -> i64;
    /// ABI v56: `tile_in(player, tile, class)` -- ruleset class membership
    /// (`buyable` / `shop` / `livehouse` / `color:<g>`).
    fn tile_in(&self, player: i64, tile: i64, class: &str) -> bool;
    /// Every `(player, tile, class)` for which [`Self::tile_in`] is true, over
    /// `player = -1, 0..seat_count`, every tile and
    /// [`CondView::tile_class_names`]. The default probes `tile_in` one by
    /// one; a view that holds the true triples already overrides this with a
    /// direct read.
    fn tile_in_rows(&self) -> Vec<(i64, i64, String)> {
        let n = self.tile_count();
        let seats = self.seat_count();
        let classes = self.tile_class_names();
        let mut rows = Vec::new();
        for t in 0..n {
            for p in std::iter::once(-1).chain(0..seats) {
                for c in &classes {
                    if self.tile_in(p, t, c) {
                        rows.push((p, t, c.clone()));
                    }
                }
            }
        }
        rows
    }
    /// The ruleset's tile-class vocabulary (the strings [`CondView::tile_in`]
    /// accepts). Hosts answer from their class table.
    fn tile_class_names(&self) -> Vec<String>;

    // -- eager function tables (docs/GUARDS.md §4.2b: why eager) ------------
    /// Every `slot(name)` latch the host knows. Baked into `_<var>` for the
    /// eager function closures; a live view may answer from the world.
    fn slot_table(&self) -> Vec<(String, i64)>;
    /// Every `tok('name')` counter (non-zero ones; missing = 0).
    fn held_named_table(&self) -> Vec<(String, i64)>;
    /// Every `card.counter('name')` counter on the candidate instance
    /// (non-zero ones; missing = 0).
    fn card_counter_table(&self) -> Vec<(String, i64)>;
    /// Every `tile_named` spelling the host registers.
    fn tile_id_table(&self) -> Vec<(String, i64)>;
    /// Tile ids whose data kind equals `kind` (backing list for `tile_is`).
    fn tile_kind_list(&self, kind: &str) -> Vec<i64>;
    /// Every distinct data kind spelling on the board (ruleset data).
    fn tile_kind_names(&self) -> Vec<String>;

    // -- turn plan / counters ----------------------------------------------
    /// `plan.fixed_roll` -- this turn's fixed main-move roll
    /// (`ctx::fixed_roll()`); `-1` = unset (binds CEL `null`).
    fn plan_fixed_roll(&self) -> i64;
    /// `gains_this_turn(p)` -- money-ins for `p` this turn
    /// (`ctx::gains_this_turn`).
    fn gains_this_turn(&self, seat: i64) -> i64;
    /// `targeted_count(p)` -- hostile targetings of `p` this turn
    /// (`ctx::targeted_count`).
    fn targeted_count(&self, seat: i64) -> i64;

    // -- candidate instance -------------------------------------------------
    /// `card.tile` -- where the candidate instance sits. `-1` = with its
    /// owner, `-2` = not placed (the raw `ctx::self_tile()` host value; the
    /// guest wraps it in `Option` as `Some(-1)` / `None`).
    fn card_tile(&self) -> i64;

    // -- board geometry ----------------------------------------------------
    /// Board tile count (the ring size) -- backs `dist` and the path scans.
    fn tile_count(&self) -> i64;
    /// `dist(a, b)` -- undirected ring distance (`ctx::dist`).
    fn dist(&self, a: i64, b: i64) -> i64;
    /// `players_on(tile, except)` -- count of present players (`!out &&
    /// exile == 0`, matching `ctx::players_on(...).len()`) standing on
    /// `tile`, excluding `except`.
    fn players_on(&self, tile: i64, except: i64) -> i64;
    /// `next_dist(p, dir)` -- forward steps from `p` to the nearest other
    /// player still in (`!out`, matching `ctx::others`) in direction `dir`
    /// (meet_again's `next_dist`); `-1` when none.
    fn next_dist(&self, p: i64, dir: i64) -> i64;
    /// `others_within(p, radius)` -- count of other players still in (`!out`)
    /// with `0 < dist(pos(p), pos(o)) <= radius` (haruhikage's `within5`
    /// count, `includeSame: false`).
    fn others_within(&self, p: i64, radius: i64) -> i64;
    /// `owned_within(p, radius)` -- count of `p`'s deeds with
    /// `dist(pos(p), t) <= radius` (council_check's `near` count).
    fn owned_within(&self, p: i64, radius: i64) -> i64;
    /// `on_path(me, them)` -- count of `me`-owned tiles on `them`'s
    /// `1..=|move.roll|` forward path (repaint's `on_path` count). `0` when
    /// the window has no face.
    fn on_path(&self, me: i64, them: i64) -> i64;
    /// `between(p)` -- count of other players still in (`!out`) standing in
    /// `p`'s move span (`1..=|move.roll|` along `move.dir`; misaki_card's
    /// `between` count). `0` when the window has no face.
    fn between(&self, p: i64) -> i64;
}
