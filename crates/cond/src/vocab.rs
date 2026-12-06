//! The condition vocabulary: **one definition per name**.
//!
//! Adding a condition name = one entry in [`VOCAB`] plus a [`CondView`]
//! accessor (and that accessor's implementation in each host view). Everything
//! else -- the schema/lint's name lists, the CEL type info, the binding, and
//! the evaluator's function registration -- is derived from this table.
//!
//! | scope | CEL spelling | binding |
//! |---|---|---|
//! | [`Scope::Window`] | `actor`, `move.is_main_move`, … | a flat window variable |
//! | [`Scope::Candidate`] | `owner`, `card.counter('name')`, … | a flat candidate variable |
//! | [`Scope::Func`] | `slot(…)`, `is_circle(…)`, … | a CEL function over the view |
//!
//! Window / candidate names with a dotted spelling (`move.is_main_move`) rewrite to a
//! flat `move_main` identifier (see [`crate::schema`]); the table carries both.
//! Extra CEL spellings that flatten to the same identifier live in
//! [`Name::aliases`] (`chain.count` is an alias of `effect.count`).

use crate::view::CondView;

/// Where a name binds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    /// A window-level scalar (trigger + ambient turn state).
    Window,
    /// A candidate-level scalar (the card + seat being probed).
    Candidate,
    /// A lookup function: `name(args...)` over the view. `cand` marks the
    /// ones whose backing table is per-candidate (`slot` / `tok` / `blocked`).
    Func { arity: usize, cand: bool },
}

/// CEL type of a name. Scalars are ints / bools / one string (`kind`);
/// `OptInt` binds `null` when the value is absent (`-1`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Type {
    Int,
    Bool,
    /// `null` when the accessor returns `-1` (e.g. `move.roll` with no face).
    OptInt,
    /// A CEL string (kind spellings). The IR stores `id_of(spelling)`.
    Str,
}

/// How a scalar name is fetched from a [`CondView`]. The fn pointer *is* the
/// binding: adding a name never touches `eval`'s body. `Str` names use
/// [`StrGetter`] instead (see [`val_of`]).
pub type Getter = fn(&dyn CondView) -> i64;
/// String-scalar fetch (kind spellings).
pub type StrGetter = fn(&dyn CondView) -> std::borrow::Cow<'_, str>;

/// How a function name is served. Each variant names the CEL call shape and
/// the hidden context variable the (eager) evaluator bakes from the view.
/// Baked `(a, b) -> value` table for `BinInt`.
type BinIntFill = fn(&dyn CondView) -> Vec<(i64, i64, i64)>;
/// Baked `(kind, tiles)` table for `TileIs`.
type TileIsFill = fn(&dyn CondView) -> Vec<(String, Vec<i64>)>;
/// Baked `(tile, attr) -> value` table for `TileAttr`.
type TileAttrFill = fn(&dyn CondView) -> Vec<(i64, String, i64)>;
/// Baked `(player, tile, class)` true-triples for `TileIn`.
type TileInFill = fn(&dyn CondView) -> Vec<(i64, i64, String)>;
/// Baked `(seat, key) -> value` table for `SeatStrInt`.
type SeatStrIntFill = fn(&dyn CondView) -> Vec<(i64, String, i64)>;

#[derive(Clone, Copy, Debug)]
pub enum FuncKind {
    /// `f(seat: int) -> int` over a per-seat map baked as `_<var>`.
    SeatInt {
        var: &'static str,
        field: fn(&dyn CondView, i64) -> i64,
    },
    /// `f(seat: int, id: int) -> bool` = `field(view, seat) == id`.
    SeatIntIs {
        var: &'static str,
        field: fn(&dyn CondView, i64) -> i64,
    },
    /// `f(name: string) -> int` over a string map baked as `_<var>`;
    /// unknown names answer `missing` (0 for slots, -1 for `tile_named`).
    StrInt {
        var: &'static str,
        missing: i64,
        fill: fn(&dyn CondView) -> Vec<(String, i64)>,
    },
    /// `f(key: int) -> int` over an int map baked as `_<var>`; missing = 0.
    IntInt {
        var: &'static str,
        fill: fn(&dyn CondView) -> Vec<(i64, i64)>,
    },
    /// `f(x: int) -> bool` = membership in the list baked as `_<var>`.
    IntHas {
        var: &'static str,
        fill: fn(&dyn CondView) -> Vec<i64>,
    },
    /// `f(key: id, member: id) -> bool` = `(key, member)` membership in the
    /// pair list baked as `_<var>` (`cand_has` is the only user). Keys are
    /// `id_of` hashes.
    PairHas {
        var: &'static str,
        fill: fn(&dyn CondView) -> Vec<(i64, i64)>,
    },
    /// `f(p: int, delta: int) -> int` = wrap-around neighbour of `p`.
    Neighbor,
    /// `f(a: int, b: int) -> int` computed from a hidden int (`_<var>`, the
    /// ring size) -- pure math, no table. `dist` is the only user.
    IntIntConst {
        var: &'static str,
        calc: fn(i64, i64, i64) -> i64,
    },
    /// `f(a: int, b: int) -> int` over a baked `(a, b) -> v` map; missing = 0.
    /// The geometry scans (`players_on`, `next_dist`, …) whose fill loops the
    /// view's seats / tiles.
    BinInt {
        var: &'static str,
        fill: BinIntFill,
    },
    /// `f(x: int) -> bool` -- a pure predicate over one int (no view, no
    /// table). `repeated_digits` is the only user.
    IntPred { calc: fn(i64) -> bool },
    /// `f(tile: int, kind: string) -> bool` over a baked kind -> tile list
    /// (`tile_is` is the only user).
    TileIs {
        var: &'static str,
        fill: TileIsFill,
    },
    /// `f(tile: int, attr: string) -> int` over a baked `(tile, attr) -> v` map
    /// (`tile_attr` is the only user).
    TileAttr {
        var: &'static str,
        fill: TileAttrFill,
    },
    /// `f(player: int, tile: int, class: string) -> bool` over baked true
    /// `(player, tile, class)` triples (`tile_in` is the only user).
    TileIn {
        var: &'static str,
        fill: TileInFill,
    },
    /// `f(seat: int, key: string) -> int` over a baked `(seat, key) -> v` map
    /// (`state` is the only user). Missing = 0. Mirrors [`FuncKind::TileAttr`].
    SeatStrInt {
        var: &'static str,
        fill: SeatStrIntFill,
    },
}

/// One vocabulary name.
pub struct Name {
    /// CEL spelling (`"actor"`, `"move.is_main_move"`, `"is_circle"`).
    pub cel: &'static str,
    /// Other CEL spellings that flatten to the same `flat` identifier
    /// (`chain.count` for `effect.count`, `trigger.kind` for `kind`).
    pub aliases: &'static [&'static str],
    /// Flat identifier after the schema's `root.field` rewrite (`"actor"`,
    /// `"move_main"`, `"is_circle"`). Same as `cel` for bare names.
    pub flat: &'static str,
    pub scope: Scope,
    pub ty: Type,
    /// Scalar fetch (`Scope::Window` / `Scope::Candidate`); zero for funcs.
    /// Unused when `ty == Type::Str` (see [`Self::get_str`]).
    pub get: Getter,
    /// String-scalar fetch; only `kind` is `Type::Str` today.
    pub get_str: StrGetter,
    /// Function shape (`Scope::Func`); `FuncKind::Neighbor` unused otherwise.
    pub func: FuncKind,
    /// How this name lowers to the IR. Kernel rows are [`LowerAs::Direct`].
    pub lower_as: crate::ext::LowerAs,
    /// One-line doc (kept in `docs/GUARDS.md`'s vocabulary table).
    pub doc: &'static str,
}

const NO_GET: Getter = |_| 0;
const NO_GET_STR: StrGetter = |_| std::borrow::Cow::Borrowed("");
const NO_FUNC: FuncKind = FuncKind::Neighbor;

/// The vocabulary. **The** definition of every condition name.
pub const VOCAB: &[Name] = &[
    // -- window / trigger ---------------------------------------------------
    Name {
        cel: "kind",
        aliases: &["trigger.kind"],
        flat: "kind",
        scope: Scope::Window,
        ty: Type::Str,
        get: NO_GET,
        get_str: |v| v.kind(),
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "trigger kind wire spelling (`trigger.kind` is an alias)",
    },
    Name {
        cel: "actor",
        aliases: &[],
        flat: "actor",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.actor(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "trigger actor seat, -1 = none",
    },
    Name {
        cel: "target",
        aliases: &[],
        flat: "target",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.target(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "trigger target seat, -1 = none",
    },
    Name {
        cel: "value",
        aliases: &[],
        flat: "value",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.value(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the amount involved",
    },
    Name {
        cel: "step",
        aliases: &[],
        flat: "step",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.step(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "turn stage (0 = no turn)",
    },
    Name {
        cel: "by",
        aliases: &[],
        flat: "by",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.by(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "`by_card` owner seat, -1 = none",
    },
    Name {
        cel: "pay_is_rent",
        aliases: &[],
        flat: "pay_is_rent",
        scope: Scope::Window,
        ty: Type::Bool,
        get: |v| v.pay_is_rent() as i64,
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "is this pay rent",
    },
    Name {
        cel: "pay_kind",
        aliases: &[],
        flat: "pay_kind",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.pay_kind(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the pending payment's wire kind, -1 = no payment",
    },
    Name {
        cel: "pay_is_fixed",
        aliases: &[],
        flat: "pay_is_fixed",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.pay_is_fixed(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "1 = the pending payment is a `Fixed` leg",
    },
    Name {
        cel: "pay_total_stage",
        aliases: &[],
        flat: "pay_total_stage",
        scope: Scope::Window,
        ty: Type::Bool,
        get: |v| v.pay_total_stage() as i64,
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "1 = a command total, 0 = a split leg or an already staged command (neutral 1 without a payment)",
    },
    Name {
        cel: "pay_split_total",
        aliases: &[],
        flat: "pay_split_total",
        scope: Scope::Window,
        ty: Type::Bool,
        get: |v| v.pay_split_total() as i64,
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "1 = the one window of a 「[分摊]」 command total (false on a whole payment and on every leg)",
    },
    Name {
        cel: "subject_range_card",
        aliases: &[],
        flat: "subject_range_card",
        scope: Scope::Window,
        ty: Type::Bool,
        get: |v| v.subject_range_card() as i64,
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "1 = the answered subject card declares `RANGE_CARD` (a number-interval result)",
    },
    Name {
        cel: "extreme_armed",
        aliases: &[],
        flat: "extreme_armed",
        scope: Scope::Window,
        ty: Type::Bool,
        get: |v| v.extreme_armed() as i64,
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "1 = an extreme is armed on this play or declared on the link",
    },
    Name {
        cel: "pending_negation",
        aliases: &[],
        flat: "pending_negation",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.pending_negation(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "declared, unresolved answers on the link whose entry declares a negation",
    },
    Name {
        cel: "chain_depth",
        aliases: &[],
        flat: "chain_depth",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.chain_depth(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "depth of the offered link, 0 = the effect's own link",
    },
    Name {
        cel: "charge_is_skill",
        aliases: &[],
        flat: "charge_is_skill",
        scope: Scope::Window,
        ty: Type::Bool,
        get: |v| v.charge_is_skill() as i64,
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the `ChargePaying` window is a skill-cost spend",
    },
    Name {
        cel: "settle.tile",
        aliases: &[],
        flat: "settle_tile",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.settle_tile(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the innermost open settle's tile, -1 = no settle",
    },
    Name {
        cel: "settle.owner",
        aliases: &[],
        flat: "settle_owner",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.settle_owner(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "owning seat of the settle tile, -1 = no settle / unowned",
    },
    Name {
        cel: "settle.houses",
        aliases: &[],
        flat: "settle_houses",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.settle_houses(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "house count on the settle tile",
    },
    Name {
        cel: "settle.mortgaged",
        aliases: &[],
        flat: "settle_mortgaged",
        scope: Scope::Window,
        ty: Type::Bool,
        get: |v| v.settle_mortgaged() as i64,
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the settle tile is mortgaged",
    },
    Name {
        cel: "settle.outcome",
        aliases: &[],
        flat: "settle_outcome",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.settle_outcome(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the settle's terminal outcome, -1 = not finished / no settle",
    },
    Name {
        cel: "roll_source",
        aliases: &[],
        flat: "roll_source",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.roll_source(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "where a roll came from, 0 = none (roll_source::NONE)",
    },
    Name {
        cel: "roll_purpose",
        aliases: &[],
        flat: "roll_purpose",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.roll_purpose(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "roll purpose, 0 = effect / 1 = move (-1 outside a roll)",
    },
    Name {
        cel: "roll_rerolled",
        aliases: &[],
        flat: "roll_rerolled",
        scope: Scope::Window,
        ty: Type::Bool,
        get: |v| v.roll_rerolled() as i64,
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the roll transaction has more than one cast",
    },
    Name {
        cel: "roll_unused_face",
        aliases: &[],
        flat: "roll_unused_face",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.roll_unused_face(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the face a pick did not take (-1 = none)",
    },
    Name {
        cel: "abnormal",
        aliases: &[],
        flat: "abnormal",
        scope: Scope::Window,
        ty: Type::Bool,
        get: |v| v.abnormal() as i64,
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the AbnormalGate window",
    },
    Name {
        cel: "turn_player",
        aliases: &[],
        flat: "turn_player",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.turn_player(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "whose turn it is",
    },
    Name {
        cel: "turn_key",
        aliases: &[],
        flat: "turn_key",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.turn_key(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "once-per-turn key; compared against `slot(…)`",
    },
    Name {
        cel: "plan.fixed_roll",
        aliases: &[],
        flat: "plan_fixed_roll",
        scope: Scope::Window,
        ty: Type::OptInt,
        get: |v| v.plan_fixed_roll(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "this turn's fixed main-move roll; `null` when unset",
    },
    Name {
        cel: "trigger_card",
        aliases: &[],
        flat: "trigger_card",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.trigger_card(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the trigger's card id hash; comparable to `card.id`",
    },
    Name {
        cel: "counter_name",
        aliases: &[],
        flat: "counter_name",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.counter_name(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the trigger's counter / message name hash (`Trigger.name`); `counter_is('…')` is the string spelling",
    },
    Name {
        cel: "tile.id",
        aliases: &[],
        flat: "tile_id",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.tile_id(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the trigger's tile, -1 = none",
    },
    Name {
        cel: "tile.position",
        aliases: &[],
        flat: "tile_position",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.tile_position(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the board slot the event happened at, -1 = none; `tile.id` is the tile",
    },
    Name {
        cel: "tile.owner",
        aliases: &[],
        flat: "tile_owner",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.tile_owner(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "owning seat, -1 = unowned",
    },
    Name {
        cel: "tile.houses",
        aliases: &[],
        flat: "tile_houses",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.tile_houses(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "house count",
    },
    Name {
        cel: "tile.mortgaged",
        aliases: &[],
        flat: "tile_mortgaged",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.tile_mortgaged(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "1 = mortgaged",
    },
    Name {
        cel: "tile.price",
        aliases: &[],
        flat: "tile_price",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.tile_price(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "price",
    },
    Name {
        cel: "move.roll",
        aliases: &[],
        flat: "move_roll",
        scope: Scope::Window,
        ty: Type::OptInt,
        get: |v| v.move_roll(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "face shown; `null` when none",
    },
    Name {
        cel: "move.kind",
        aliases: &[],
        flat: "move_kind",
        scope: Scope::Window,
        ty: Type::OptInt,
        get: |v| v.move_kind(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "move kind; `null` when no move",
    },
    Name {
        cel: "move.remaining",
        aliases: &[],
        flat: "move_remaining",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.move_remaining(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "steps left",
    },
    Name {
        cel: "move.is_main_move",
        aliases: &[],
        flat: "move_main",
        scope: Scope::Window,
        ty: Type::Bool,
        get: |v| v.move_main() as i64,
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "was this the turn's main move",
    },
    Name {
        cel: "move.by_skill",
        aliases: &[],
        flat: "move_by_skill",
        scope: Scope::Window,
        ty: Type::Bool,
        get: |v| v.move_by_skill() as i64,
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the move was shaped or started by a skill",
    },
    Name {
        cel: "move.rolled",
        aliases: &[],
        flat: "move_rolled",
        scope: Scope::Window,
        ty: Type::Bool,
        get: |v| v.move_rolled() as i64,
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "a die was cast for this walk",
    },
    Name {
        cel: "move.effective",
        aliases: &[],
        flat: "move_effective",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.move_effective(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the length the move will take",
    },
    Name {
        cel: "move.dir",
        aliases: &[],
        flat: "move_dir",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.move_dir(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "1 forward, -1 backward; 1 when no move",
    },
    Name {
        cel: "effect.count",
        aliases: &["chain.count"],
        flat: "effect_count",
        scope: Scope::Window,
        ty: Type::Int,
        get: |v| v.chain_count(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "effect-chain length (`chain.count` is an alias)",
    },
    // -- candidate ----------------------------------------------------------
    Name {
        cel: "owner",
        aliases: &[],
        flat: "owner",
        scope: Scope::Candidate,
        ty: Type::Int,
        get: |v| v.owner(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the candidate's owner seat",
    },
    Name {
        cel: "owner.id",
        aliases: &[],
        flat: "owner_id",
        scope: Scope::Candidate,
        ty: Type::Int,
        get: |v| v.owner(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "same as `owner`",
    },
    Name {
        cel: "owner.money",
        aliases: &[],
        flat: "owner_money",
        scope: Scope::Candidate,
        ty: Type::Int,
        get: |v| v.owner_money(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the owner's money",
    },
    Name {
        cel: "owner.hand",
        aliases: &[],
        flat: "owner_hand",
        scope: Scope::Candidate,
        ty: Type::Int,
        get: |v| v.owner_hand(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the owner's hand size",
    },
    Name {
        cel: "owner.pos",
        aliases: &[],
        flat: "owner_pos",
        scope: Scope::Candidate,
        ty: Type::Int,
        get: |v| v.owner_pos(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the owner's board position",
    },
    Name {
        cel: "owner.out",
        aliases: &[],
        flat: "owner_out",
        scope: Scope::Candidate,
        ty: Type::Int,
        get: |v| v.owner_out(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "1 = the owner is out of the game",
    },
    Name {
        cel: "owner.stay",
        aliases: &[],
        flat: "owner_stay",
        scope: Scope::Candidate,
        ty: Type::Int,
        get: |v| v.owner_stay(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the owner's stay count",
    },
    Name {
        cel: "owner.stun",
        aliases: &[],
        flat: "owner_stun",
        scope: Scope::Candidate,
        ty: Type::Int,
        get: |v| v.owner_stun(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the owner's stun count",
    },
    Name {
        cel: "owner.exile",
        aliases: &[],
        flat: "owner_exile",
        scope: Scope::Candidate,
        ty: Type::Int,
        get: |v| v.owner_exile(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the owner's exile flag",
    },
    Name {
        cel: "owner.tiles",
        aliases: &[],
        flat: "owner_tiles",
        scope: Scope::Candidate,
        ty: Type::Int,
        get: |v| v.owner_tiles(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the owner's owned-tile count",
    },
    Name {
        cel: "card.id",
        aliases: &[],
        flat: "card_id",
        scope: Scope::Candidate,
        ty: Type::Int,
        get: |v| v.card_id(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "candidate card id hash",
    },
    Name {
        cel: "card.placed",
        aliases: &[],
        flat: "card_placed",
        scope: Scope::Candidate,
        ty: Type::Bool,
        get: |v| v.card_placed() as i64,
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "is the running instance in play",
    },
    Name {
        cel: "card.tile",
        aliases: &[],
        flat: "card_tile",
        scope: Scope::Candidate,
        ty: Type::Int,
        get: |v| v.card_tile(),
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the instance's tile; -1 = with its owner, -2 = not placed",
    },
    // -- functions ----------------------------------------------------------
    Name {
        cel: "slot",
        aliases: &[],
        flat: "slot",
        scope: Scope::Func { arity: 1, cand: true },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::StrInt {
            var: "_slots",
            missing: 0,
            fill: |v| v.slot_table(),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "slot(name) -> the candidate's latch; missing = 0",
    },
    Name {
        cel: "tok",
        aliases: &[],
        flat: "tok",
        scope: Scope::Func { arity: 1, cand: true },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::StrInt {
            var: "_toks",
            missing: 0,
            fill: |v| v.held_named_table(),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "tok('name') -> the owner's token counter; missing = 0",
    },
    Name {
        cel: "move.tag",
        aliases: &[],
        flat: "move_tag",
        scope: Scope::Func { arity: 1, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::StrInt {
            var: "_move_tags",
            missing: 0,
            fill: |v| v.move_tag_table(),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "move.tag('name') -> the move's tag counter; missing = 0",
    },
    Name {
        cel: "resolving",
        aliases: &[],
        flat: "resolving",
        scope: Scope::Func { arity: 1, cand: false },
        ty: Type::Bool,
        get: NO_GET,
        get_str: NO_GET_STR,
        // A predicate, like `card_is`: the table is the resolving cards'
        // `id_of` hashes and the member answers membership.
        func: FuncKind::IntHas {
            var: "_resolving",
            fill: |v| {
                v.resolving_table()
                    .into_iter()
                    .map(|(c, _)| crate::id_of(&c))
                    .collect()
            },
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "resolving('card:id') -> that card's body is running",
    },
    Name {
        cel: "card_counter",
        aliases: &["card.counter"],
        flat: "card_counter",
        scope: Scope::Func { arity: 1, cand: true },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::StrInt {
            var: "_card_counters",
            missing: 0,
            fill: |v| v.card_counter_table(),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "card.counter('name') -> the candidate instance's named counter (host-mapped wire names + instance keys); missing = 0",
    },
    Name {
        cel: "counter_is",
        aliases: &[],
        flat: "counter_is",
        scope: Scope::Func { arity: 1, cand: false },
        ty: Type::Bool,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::IntHas {
            var: "_counter_name",
            fill: |v| {
                let h = v.counter_name();
                if h == 0 {
                    Vec::new()
                } else {
                    vec![h]
                }
            },
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "counter_is('name') -> this window's `Trigger.name` is that counter / message",
    },
    Name {
        cel: "card.is_skill",
        aliases: &[],
        flat: "card_is_skill",
        scope: Scope::Window,
        ty: Type::Bool,
        get: |v| v.trigger_card_is_skill() as i64,
        get_str: NO_GET_STR,
        func: NO_FUNC,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "the trigger's card is a skill -- narrows `cardFired` to skills",
    },
    Name {
        cel: "card_is",
        aliases: &[],
        flat: "card_is",
        scope: Scope::Func { arity: 1, cand: false },
        ty: Type::Bool,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::IntHas {
            var: "_trigger_card",
            fill: |v| {
                let h = v.trigger_card();
                if h == 0 {
                    Vec::new()
                } else {
                    vec![h]
                }
            },
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "card_is('id') -> this window's `Trigger.card` is that card id",
    },
    Name {
        cel: "tile_named",
        aliases: &[],
        flat: "tile_named",
        scope: Scope::Func { arity: 1, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::StrInt {
            var: "_tile_ids",
            missing: -1,
            fill: |v| v.tile_id_table(),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "tile_named(name) -> board id; -1 when unknown",
    },
    // -- ABI v56 generic tile queries ---------------------------------------
    Name {
        cel: "tile_is",
        aliases: &[],
        flat: "tile_is",
        scope: Scope::Func { arity: 2, cand: false },
        ty: Type::Bool,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::TileIs {
            var: "_tile_is",
            fill: |v| {
                // Unique kinds the board stamps (ruleset data, no engine list).
                let n = v.tile_count();
                let mut kinds: Vec<String> = v.tile_kind_names();
                kinds.sort();
                kinds.dedup();
                kinds
                    .into_iter()
                    .map(|k| {
                        let tiles = (0..n).filter(|&t| v.tile_is(t, &k)).collect();
                        (k, tiles)
                    })
                    .collect()
            },
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "tile_is(t, kind) -> data TileKind equals the wire spelling",
    },
    Name {
        cel: "tile_attr",
        aliases: &[],
        flat: "tile_attr",
        scope: Scope::Func { arity: 2, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::TileAttr {
            var: "_tile_attr",
            fill: |v| {
                let attrs = ["group", "tier", "price", "house", "area", "rent", "index"];
                let n = v.tile_count();
                let mut rows = Vec::new();
                for t in 0..n {
                    for a in attrs {
                        rows.push((t, a.to_string(), v.tile_attr(t, a)));
                    }
                }
                rows
            },
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "tile_attr(t, attr) -> i32 field (group/tier/price/house/area/rent/index)",
    },
    Name {
        cel: "tile_in",
        aliases: &[],
        flat: "tile_in",
        scope: Scope::Func { arity: 3, cand: false },
        ty: Type::Bool,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::TileIn {
            var: "_tile_in",
            fill: |v| v.tile_in_rows(),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "tile_in(p, t, class) -> ruleset class membership (buyable/shop/livehouse/color:<g>)",
    },
    Name {
        cel: "money",
        aliases: &[],
        flat: "money",
        scope: Scope::Func { arity: 1, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::SeatInt {
            var: "_money",
            field: |v, s| v.money(s),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "money(p) -> seat's money",
    },
    Name {
        cel: "hand",
        aliases: &[],
        flat: "hand",
        scope: Scope::Func { arity: 1, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::SeatInt {
            var: "_hand",
            field: |v, s| v.hand(s),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "hand(p) -> seat's hand size",
    },
    Name {
        cel: "pos",
        aliases: &[],
        flat: "pos",
        scope: Scope::Func { arity: 1, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::SeatInt {
            var: "_pos",
            field: |v, s| v.pos(s),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "pos(p) -> seat's board position",
    },
    Name {
        cel: "tiles",
        aliases: &[],
        flat: "tiles",
        scope: Scope::Func { arity: 1, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::SeatInt {
            var: "_tiles",
            field: |v, s| v.tiles(s),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "tiles(p) -> seat's owned-tile count",
    },
    Name {
        cel: "cand_has",
        aliases: &[],
        flat: "cand_has",
        scope: Scope::Func { arity: 2, cand: true },
        ty: Type::Bool,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::PairHas {
            var: "_cand_pairs",
            fill: fill_cand_pairs,
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "cand_has(key, member) -> membership in the host's named candidate set",
    },
    Name {
        cel: "neighbor",
        aliases: &[],
        flat: "neighbor",
        scope: Scope::Func { arity: 2, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::Neighbor,
        lower_as: crate::ext::LowerAs::Direct,
        doc: "neighbor(p, delta) -> seat id, wrapping",
    },
    Name {
        cel: "chain_has",
        aliases: &[],
        flat: "chain_has",
        scope: Scope::Func { arity: 1, cand: false },
        ty: Type::Bool,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::IntHas {
            var: "_chain_kinds",
            // Spellings -> `id_of` hashes (the IR `SetId::ChainKinds` keys).
            fill: |v| v.chain_kinds().iter().map(|s| crate::id_of(s)).collect(),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "effect.has(kind) / chain.has(kind)",
    },
    Name {
        cel: "chain_hits",
        aliases: &[],
        flat: "chain_hits",
        scope: Scope::Func { arity: 1, cand: false },
        ty: Type::Bool,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::IntHas {
            var: "_hit_seats",
            fill: |v| v.chain_hits(),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "effect.hits(seat) / chain.hits(seat)",
    },
    // -- turn counters ------------------------------------------------------
    Name {
        cel: "gains_this_turn",
        aliases: &[],
        flat: "gains_this_turn",
        scope: Scope::Func { arity: 1, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::SeatInt {
            var: "_gains",
            field: |v, s| v.gains_this_turn(s),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "gains_this_turn(p) -> money-ins for p this turn",
    },
    Name {
        cel: "targeted_count",
        aliases: &[],
        flat: "targeted_count",
        scope: Scope::Func { arity: 1, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::SeatInt {
            var: "_targeted",
            field: |v, s| v.targeted_count(s),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "targeted_count(p) -> other players' player/tile targetings of p since p's own turn start (between p's turns)",
    },
    // -- player-state lookup -------------------------------------------------
    Name {
        cel: "state",
        aliases: &[],
        flat: "state",
        scope: Scope::Func { arity: 2, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::SeatStrInt {
            var: "_state",
            fill: |v| v.state_table(),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "state(p, 'key') -> the seat's player-state value for that key ('stay' / 'stun' / 'stunStart' / 'exile' / 'unstoppable' / …); missing = 0",
    },
    // -- pure int predicate -------------------------------------------------
    Name {
        cel: "repeated_digits",
        aliases: &[],
        flat: "repeated_digits",
        scope: Scope::Func { arity: 1, cand: false },
        ty: Type::Bool,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::IntPred {
            calc: |n| {
                let mut x = n.unsigned_abs();
                let mut seen: u16 = 0;
                if x == 0 {
                    return false;
                }
                while x > 0 {
                    let d = (x % 10) as u16;
                    if seen & (1 << d) != 0 {
                        return true;
                    }
                    seen |= 1 << d;
                    x /= 10;
                }
                false
            },
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "repeated_digits(n) -> |n|'s decimal form repeats a digit",
    },
    // -- board geometry -----------------------------------------------------
    Name {
        cel: "dist",
        aliases: &[],
        flat: "dist",
        scope: Scope::Func { arity: 2, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::IntIntConst {
            var: "_tile_count",
            calc: |a, b, n| {
                if n <= 0 {
                    return 0;
                }
                let d = ((b - a) % n + n) % n;
                d.min(n - d)
            },
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "dist(a, b) -> undirected ring distance",
    },
    Name {
        cel: "players_on",
        aliases: &[],
        flat: "players_on",
        scope: Scope::Func { arity: 2, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::BinInt {
            var: "_on_tile",
            fill: |v| {
                let mut out = Vec::new();
                for t in 0..v.tile_count() {
                    for e in -1..v.seat_count() {
                        out.push((t, e, v.players_on(t, e)));
                    }
                }
                out
            },
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "players_on(tile, except) -> present players standing there",
    },
    Name {
        cel: "next_dist",
        aliases: &[],
        flat: "next_dist",
        scope: Scope::Func { arity: 2, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::BinInt {
            var: "_next_dist",
            fill: |v| {
                let mut out = Vec::new();
                for p in 0..v.seat_count() {
                    for d in [-1, 1] {
                        out.push((p, d, v.next_dist(p, d)));
                    }
                }
                out
            },
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "next_dist(p, dir) -> steps to the nearest rival ahead; -1 = none",
    },
    Name {
        cel: "others_within",
        aliases: &[],
        flat: "others_within",
        scope: Scope::Func { arity: 2, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::BinInt {
            var: "_others_within",
            fill: |v| {
                let mut out = Vec::new();
                for p in 0..v.seat_count() {
                    for r in 0..=v.tile_count() {
                        out.push((p, r, v.others_within(p, r)));
                    }
                }
                out
            },
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "others_within(p, r) -> rivals still in within r tiles of p",
    },
    Name {
        cel: "owned_within",
        aliases: &[],
        flat: "owned_within",
        scope: Scope::Func { arity: 2, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::BinInt {
            var: "_owned_within",
            fill: |v| {
                let mut out = Vec::new();
                for p in 0..v.seat_count() {
                    for r in 0..=v.tile_count() {
                        out.push((p, r, v.owned_within(p, r)));
                    }
                }
                out
            },
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "owned_within(p, r) -> p's deeds within r tiles of p",
    },
    Name {
        cel: "on_path",
        aliases: &[],
        flat: "on_path",
        scope: Scope::Func { arity: 2, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::BinInt {
            var: "_on_path",
            fill: |v| {
                let mut out = Vec::new();
                for a in 0..v.seat_count() {
                    for b in 0..v.seat_count() {
                        out.push((a, b, v.on_path(a, b)));
                    }
                }
                out
            },
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "on_path(me, them) -> my deeds on their move.roll path",
    },
    Name {
        cel: "between",
        aliases: &[],
        flat: "between",
        scope: Scope::Func { arity: 1, cand: false },
        ty: Type::Int,
        get: NO_GET,
        get_str: NO_GET_STR,
        func: FuncKind::SeatInt {
            var: "_between",
            field: |v, s| v.between(s),
        },
        lower_as: crate::ext::LowerAs::Direct,
        doc: "between(p) -> rivals standing in p's move span",
    },
];

/// Kernel ++ installed-extension names.
fn all_names() -> impl Iterator<Item = &'static Name> {
    VOCAB.iter().chain(crate::ext::ext().names.iter())
}

/// Eager `cand_has` table: every `(id_of(key), member)` pair the host
/// publishes, for each set key the extension declares via
/// `LowerAs::Call { fid: CandHas, bake }`.
fn fill_cand_pairs(view: &dyn CondView) -> Vec<(i64, i64)> {
    use rules_cond_ir::ctx::FnId;

    use crate::ext::LowerAs;

    let mut out = Vec::new();
    for n in crate::ext::ext().names {
        if let LowerAs::Call {
            fid: FnId::CandHas,
            bake,
        } = n.lower_as
        {
            for key in bake {
                for member in view.cand_set(key) {
                    out.push((crate::id_of(key), member));
                }
            }
        }
    }
    out
}

/// Look a name up by flat identifier (the post-rewrite spelling).
pub fn by_flat(flat: &str) -> Option<&'static Name> {
    all_names().find(|n| n.flat == flat)
}

/// Look a name up by CEL spelling or any of its aliases.
pub fn by_cel(cel: &str) -> Option<&'static Name> {
    all_names().find(|n| n.cel == cel || n.aliases.contains(&cel))
}

/// Flat identifiers the lint accepts (window + candidate scalars).
pub fn flat_idents() -> Vec<&'static str> {
    all_names()
        .filter(|n| !matches!(n.scope, Scope::Func { .. }))
        .map(|n| n.flat)
        .collect()
}

/// CEL function names the lint accepts (plus CEL operators/stdlib).
pub fn func_names() -> Vec<&'static str> {
    all_names()
        .filter(|n| matches!(n.scope, Scope::Func { .. }))
        .flat_map(|n| {
            // Both the CEL spelling (`move.tag`) and the flat id (`move_tag`)
            // are callable: the rewrite lowers dotted calls to the flat, and
            // a bare flat spelling is accepted as-is.
            if n.cel == n.flat {
                vec![n.cel]
            } else {
                vec![n.cel, n.flat]
            }
        })
        .collect()
}

/// Dotted `root -> [fields]` pairs for the lint's `root.field` rewrite.
/// Includes every CEL spelling and alias of a dotted name, so `chain.count`
/// and `effect.count` both land on the `effect_count` binding.
pub fn struct_roots() -> Vec<(&'static str, Vec<&'static str>)> {
    let mut roots: Vec<(&'static str, Vec<&'static str>)> = Vec::new();
    fn push(roots: &mut Vec<(&'static str, Vec<&'static str>)>, dotted: &'static str) {
        if let Some((root, field)) = dotted.split_once('.') {
            match roots.iter_mut().find(|(r, _)| *r == root) {
                Some((_, fields)) => {
                    if !fields.contains(&field) {
                        fields.push(field);
                    }
                }
                None => roots.push((root, vec![field])),
            }
        }
    }
    for n in all_names() {
        if matches!(n.scope, Scope::Func { .. }) {
            continue;
        }
        push(&mut roots, n.cel);
        for a in n.aliases {
            push(&mut roots, a);
        }
    }
    roots
}

/// The value shape a scalar binding produces.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i64),
    Bool(bool),
    /// A CEL string (kind spelling). The IR bakes this to `id_of`.
    Str(String),
    Null,
}

/// The eager function-table shape a [`FuncKind`] bakes from the view. The evaluator
/// turns this into the hidden CEL variable (`_<var>`) the closure reads.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Table {
    /// seat -> int (also the `int -> int` case, keyed by the fill list).
    IntMap(Vec<(i64, i64)>),
    /// string -> int (`slot` / `tile_named`).
    StrMap(Vec<(String, i64)>),
    /// membership list (`is_circle`, `blocked`, `chain_has`, …).
    IntList(Vec<i64>),
    /// `(key, member)` membership pairs (`cand_has`).
    PairList(Vec<(i64, i64)>),
    /// a single int (`neighbor`'s seat count, `dist`'s ring size).
    Seats(i64),
    /// `(a, b) -> v` (`players_on` / `next_dist` / … two-key lookups).
    BinMap(Vec<(i64, i64, i64)>),
    /// kind -> tile list (`tile_is`).
    StrIntList(Vec<(String, Vec<i64>)>),
    /// `(tile, attr) -> v` (`tile_attr`).
    IntStrMap(Vec<(i64, String, i64)>),
    /// true `(player, tile, class)` triples (`tile_in`).
    TripleSet(Vec<(i64, i64, String)>),
}

fn opt(v: i64) -> Value {
    if v < 0 {
        Value::Null
    } else {
        Value::Int(v)
    }
}

fn val_of(n: &Name, v: &dyn CondView) -> Value {
    match n.ty {
        Type::Int => Value::Int((n.get)(v)),
        Type::Bool => Value::Bool((n.get)(v) != 0),
        Type::OptInt => opt((n.get)(v)),
        Type::Str => Value::Str((n.get_str)(v).to_string()),
    }
}

/// Bind one name against a view into a `name -> Value` sink. Used by the
/// evaluator to fill the CEL context from a [`CondView`] (eagerly for the
/// window half, and for only the names `cond.used_vars()` reads on the
/// candidate half).
pub fn bind_one(emit: &mut dyn FnMut(&str, Value), flat: &str, view: &dyn CondView) {
    let Some(n) = by_flat(flat) else {
        return;
    };
    if matches!(n.scope, Scope::Func { .. }) {
        return;
    }
    emit(n.flat, val_of(n, view));
}

/// Fetch a scalar's value straight from the view (same mapping as [`bind_one`]).
pub fn fetch(flat: &str, view: &dyn CondView) -> Option<Value> {
    let n = by_flat(flat)?;
    fetch_name(n, view)
}

/// Fetch a known [`Name`]'s scalar value (no table lookup).
pub fn fetch_name(n: &Name, view: &dyn CondView) -> Option<Value> {
    if matches!(n.scope, Scope::Func { .. }) {
        return None;
    }
    Some(val_of(n, view))
}

/// Build the hidden table a function's eager closure reads, from the view.
/// The hidden variable name is the one in [`FuncKind`] (`_slots`, `_money`, …).
pub fn fn_table(n: &Name, view: &dyn CondView) -> Option<(&'static str, Table)> {
    match n.func {
        FuncKind::SeatInt { var, field } => {
            let rows = (0..view.seat_count())
                .map(|s| (s, field(view, s)))
                .collect();
            Some((var, Table::IntMap(rows)))
        }
        FuncKind::SeatIntIs { var, field } => {
            let rows = (0..view.seat_count())
                .map(|s| (s, field(view, s)))
                .collect();
            Some((var, Table::IntMap(rows)))
        }
        FuncKind::StrInt { var, fill, .. } => Some((var, Table::StrMap(fill(view)))),
        FuncKind::IntInt { var, fill } => Some((var, Table::IntMap(fill(view)))),
        FuncKind::IntHas { var, fill } => Some((var, Table::IntList(fill(view)))),
        FuncKind::PairHas { var, fill } => Some((var, Table::PairList(fill(view)))),
        FuncKind::Neighbor => Some(("_seats", Table::Seats(view.seat_count()))),
        FuncKind::IntIntConst { var, .. } => Some((var, Table::Seats(view.tile_count()))),
        FuncKind::BinInt { var, fill } => Some((var, Table::BinMap(fill(view)))),
        FuncKind::IntPred { .. } => None,
        FuncKind::TileIs { var, fill } => Some((var, Table::StrIntList(fill(view)))),
        FuncKind::TileAttr { var, fill } => Some((var, Table::IntStrMap(fill(view)))),
        FuncKind::TileIn { var, fill } => Some((var, Table::TripleSet(fill(view)))),
        FuncKind::SeatStrInt { var, fill } => Some((var, Table::IntStrMap(fill(view)))),
    }
}
