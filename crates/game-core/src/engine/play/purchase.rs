//! The purchase surface: what can pay, how much, how ownership is assigned.
//!
//! `docs/PURCHASE.md`. The rules crate decides eligibility, price and the
//! deal; this file keeps the generic mechanics -- the quote formula's native
//! path, one ownership primitive, and the commit shape the hooks rewrite.
//!
//! * **Price stages** mirror 支付阶段 2 / 4 / 5: `BuyAdd` (fixed ±) →
//!   `BuyMul` (×) → `BuySet` (free / fixed), each floored at 0.
//! * **Seller** is the bank (`-1`) for land / agent / card / auction buys, and
//!   the owner for force-buy and 收购.
//! * **`direct`** (bypass the money pipeline) is set by the tile prop
//!   `FORCE_FIXED` (「不受任何资金变动效果影响…」).
//! * **Assignment** defaults come from tile props: a land buy clears the
//!   mortgage; `FORCE_STAYS_MORTGAGED` (「获得的地契仍为抵押状态」) keeps it.

use super::super::world::World;
use super::super::{Flow, PlayCtx};
use crate::data::GameData;
use crate::state::MatchState;

/// Which kind of purchase this is. Mirrors
/// `card_sdk::abi::BuyKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BuyKind {
    /// An ordinary land buy (the end step's offer, or `ctx::buy`).
    #[default]
    Land = 0,
    /// An agent offer's buy branch.
    Agent = 1,
    /// A card-driven buy (`ctx::buy` from a card body).
    Card = 2,
    /// 「强行购买」 -- a mortgaged deed bought out at 2×.
    Force = 3,
    /// 「收购」 -- a deed taken from its owner at the acquisition price.
    Acquire = 4,
    /// An auction win.
    Auction = 5,
}

impl BuyKind {
    pub const fn as_i32(self) -> i32 {
        self as i32
    }

    pub fn from_i32(v: i32) -> Option<Self> {
        Some(match v {
            0 => Self::Land,
            1 => Self::Agent,
            2 => Self::Card,
            3 => Self::Force,
            4 => Self::Acquire,
            5 => Self::Auction,
            _ => return None,
        })
    }

    /// The wire name (the `Trigger::buy_kind` string).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Land => "land",
            Self::Agent => "agent",
            Self::Card => "card",
            Self::Force => "force",
            Self::Acquire => "acquire",
            Self::Auction => "auction",
        }
    }
}

/// One quote request: `buy_quotes(player, kind, &[tile])`.
#[derive(Debug, Clone)]
pub struct BuyQuery {
    pub player: usize,
    pub kind: BuyKind,
    pub tiles: Vec<usize>,
    /// The payee (`-1` = the bank). Force-buy and 收购 name the owner.
    pub seller: i32,
}

/// What a quote answers for one tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quote {
    /// The price the buyer would actually be charged (post `BuyAdd` / `BuyMul`
    /// / `BuySet`), floored at 0. `-1` when the tile is not buyable at all.
    pub price: i32,
    /// May this player buy this tile right now? (`BUYABLE` + `BuyGate`.)
    pub eligible: bool,
}

/// The deed deal being committed. `BuyAssign` hooks rewrite the three
/// `*_after` fields before the ownership write; the defaults come from the
/// tile props and the buy kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deal {
    pub tile: usize,
    /// The buyer.
    pub player: usize,
    pub kind: BuyKind,
    /// The payee (`-1` = the bank).
    pub seller: i32,
    /// The price the pipeline (or the direct transfer) moves.
    pub price: i32,
    /// Bypass the money pipeline (the `FORCE_FIXED` prop).
    pub direct: bool,
    /// Ownership after the deal (default: the buyer).
    pub owner_after: i32,
    /// Houses after the deal (default: as standing, unless raze).
    pub houses_after: i32,
    /// Mortgage after the deal (default: cleared on an ordinary buy, kept on
    /// force-buy or acquisition, subject to the force-buy tile prop).
    pub mortgaged_after: bool,
}

/// The plain rulebook formula: land price plus the houses already standing on
/// the tile. This is what `CardRules::buy_quote`'s default returns, and what
/// the sim and `StubRules` run -- the price stages (`BuyAdd` → `BuyMul` →
/// `BuySet`) sit on top of it in the rules crate.
///
/// **Single source** for the land + standing-houses figure: `PlayCtx::buy_price`,
/// `World::buy_price` and the tile quotes all call this, so the caption can
/// never disagree with the charge.
pub fn quote_native(data: &GameData, st: &MatchState, t: usize) -> i32 {
    let Some(tile) = data.tiles.get(t) else {
        return -1;
    };
    tile.price + st.houses.get(t).copied().unwrap_or(0) * tile.house
}

/// The next-building cost (「建造费」). **Single source** for `PlayCtx::build_cost`
/// and `World::build_cost`.
pub fn build_cost(data: &GameData, t: usize) -> i32 {
    data.tiles.get(t).map(|tile| tile.house.max(0)).unwrap_or(0)
}

/// The mortgage payout: half the land price. Engine-side copy of the rulebook
/// figure (「抵押后[获得]地契购买价格50%的资金」), pinned equal to
/// `bandori_std::mortgage_value` by `game-rules`'s `deed_math` test.
pub fn mortgage_value(data: &GameData, t: usize) -> i32 {
    data.tiles.get(t).map(|tile| tile.price / 2).unwrap_or(0)
}

/// The deed's redeem price: 60% of the land price (`DoRedeem`'s charge).
/// Integer form of `round_ties_even(price * 0.6)` -- the product of an integer
/// price and 0.6 never lands on `.5`. Engine-side copy of the rulebook figure,
/// pinned equal to `bandori_std::redeem_cost` by `game-rules`'s `deed_math`
/// test.
pub fn redeem_cost(data: &GameData, t: usize) -> i32 {
    data.tiles
        .get(t)
        .map(|tile| (tile.price * 3 + 2) / 5)
        .unwrap_or(0)
}

/// 「向上取整10」 on a half charge: `ceil(full / 2 / 10) * 10`. Integer
/// ceil-div (toward +inf), matching `bandori_std::half_ceil10`; pinned equal
/// by `game-rules`'s `deed_math` test.
pub fn half_ceil10(full: i32) -> i32 {
    let q = full.div_euclid(20);
    let ceil = if full.rem_euclid(20) == 0 { q } else { q + 1 };
    ceil * 10
}

/// Standing mortgage (`StubRules` / empty tile-rule instance). Shared by
/// [`crate::engine::CardRules::deed_mortgage`]'s default and `WasmRules`'s
/// empty-instance path.
pub fn standalone_mortgage(cx: &mut PlayCtx, player: usize, tile: usize) -> Flow<bool> {
    cx.mortgage(player, tile, None)
}

/// Standing redeem (`StubRules` / empty tile-rule instance). Shared by
/// [`crate::engine::CardRules::deed_redeem`]'s default and `WasmRules`'s
/// empty-instance path.
pub fn standalone_redeem(cx: &mut PlayCtx, player: usize, tile: usize) -> Flow<bool> {
    if cx.guard_redeem(player, tile as i32, false).is_some() {
        return Ok(false);
    }
    cx.redeem(player, tile)?;
    Ok(true)
}

/// Standing buy (`StubRules` / empty tile-rule instance). Shared by
/// [`crate::engine::CardRules::deed_buy`]'s default and `WasmRules`'s
/// empty-instance path.
pub fn standalone_buy(cx: &mut PlayCtx, player: usize, tile: usize, kind: BuyKind) -> Flow<bool> {
    cx.buy(player, tile, kind)
}

/// Standing build (`StubRules` / empty tile-rule instance). Shared by
/// [`crate::engine::CardRules::deed_build`]'s default and `WasmRules`'s
/// empty-instance path.
pub fn standalone_build(cx: &mut PlayCtx, player: usize, tile: usize) -> Flow<bool> {
    cx.build(player, tile)
}

/// The property rent-table entry at the **counted** house count
/// ([`World::rent_houses`]; `pay_rent`'s lookup). Dice-rent tiles are not on
/// this table -- see [`dice_rent_unit`]. **Single source** for `pay_rent`,
/// `World::rent_of`'s table branch and the tile quotes.
pub fn table_rent(data: &GameData, w: &World, t: usize) -> i32 {
    let Some(tile) = data.tiles.get(t) else {
        return 0;
    };
    let h = w.rent_houses(t as i32);
    if tile.rent.is_empty() {
        0
    } else {
        tile.rent[(h as usize).min(tile.rent.len() - 1)]
    }
}

/// Generic dice-rent unit: `count_owned_kind(owner, kind) × mult`. The
/// payment is `unit × 1d20` (`pay_rent`); quotes show `(unit, unit × 20)`.
/// `mult` is [`crate::state::prop::RENT_DICE_MULT`] on the tile rule
/// instance. C-Q15: the owned count has no minimum -- zero owned RiNGs gives
/// a zero unit; the multiplier's own floor is unchanged.
pub fn dice_rent_unit(data: &GameData, w: &World, owner: usize, kind: &str, mult: i32) -> i32 {
    count_owned_kind(data, w, owner, kind) * mult.max(1)
}

/// How many tiles of opaque `kind` `player` owns.
pub fn count_owned_kind(data: &GameData, w: &World, player: usize, kind: &str) -> i32 {
    (0..data.tiles.len())
        .filter(|&t| data.tiles[t].kind.as_str() == kind && w.owns(t as i32, player as i32))
        .count() as i32
}

/// The persistent tile half of `Play::scale_settle_payment`: `RENT_FACTOR` /
/// `PAY_FACTOR` milli-units on the tile's rule instance (`0` = no scale).
/// The plan's turn-scoped factors are *not* included -- those shape one
/// settle, not a standing tile quote. **Single source** for the money
/// pipeline's tile contribution and the tile quotes.
pub fn tile_money_scale(w: &World, t: usize, rent: bool) -> f64 {
    tile_money_milli(w, t, rent) as f64 / 1_000_000.0
}

/// The same tile half in millionths (1_000_000 = ×1), the unit the money
/// pipeline's mul phase folds in. A prop the tile does not carry reads `0`,
/// which means 「not written」 (×1) rather than ×0.
pub fn tile_money_milli(w: &World, t: usize, rent: bool) -> i64 {
    let mut milli = 1_000_000i64;
    if rent {
        let r = w.tile_prop(t as i32, crate::state::prop::RENT_FACTOR);
        if r > 0 {
            milli = milli.saturating_mul(i64::from(r) * 1000) / 1_000_000;
        }
    }
    let p = w.tile_prop(t as i32, crate::state::prop::PAY_FACTOR);
    if p > 0 {
        milli = milli.saturating_mul(i64::from(p) * 1000) / 1_000_000;
    }
    milli
}

/// The base a quote starts from, before the `BuyAdd` / `BuyMul` / `BuySet`
/// stages. `Force` is 「购买格子地契和建造已有房子的资金总价的两倍」; every other
/// kind is the plain land price plus standing houses.
pub fn base_quote(data: &GameData, st: &MatchState, t: usize, kind: BuyKind) -> i32 {
    match kind {
        BuyKind::Force => force_price_native(data, st, t),
        _ => quote_native(data, st, t),
    }
}

/// Ask the rules crate's `buy_quote` for `tiles` -- each `(tile, seller)`, the
/// seller `-1` for the bank -- on behalf of `player` at `kind`. One batched
/// call, so a hooking ruleset runs its hooks once for the whole list and the
/// callers all see the same figure (quote == charge).
pub fn quote_for(
    rules: &dyn crate::engine::rules::CardRules,
    w: &World,
    data: &GameData,
    player: usize,
    kind: BuyKind,
    tiles: &[(usize, i32)],
) -> Vec<Quote> {
    let q = BuyQuery {
        player,
        kind,
        tiles: tiles.iter().map(|&(t, _)| t).collect(),
        seller: tiles.first().map_or(-1, |&(_, s)| s),
    };
    rules.buy_quote(w, data, &q)
}

/// The price stages (`docs/PURCHASE.md`): `BuyAdd` (fixed ±) → `BuyMul` (×) →
/// `BuySet` (free / fixed), each floored at 0. Applied to `base` after the
/// native quote. The stages are the rules crate's hooks; for `StubRules` there
/// are none and `base` passes through unchanged.
pub fn apply_stages(mut base: i32, add: i32, mul_milli: i32, set: Option<i32>) -> i32 {
    // BuyAdd: fixed ±, floored at 0.
    base = (base + add).max(0);
    // BuyMul: ×, floored at 0. Milli-units (500 = ×0.5, 1000 = ×1).
    if mul_milli != 1000 && mul_milli > 0 {
        base = ((base as i64 * mul_milli as i64) / 1000) as i32;
        base = base.max(0);
    }
    // BuySet: free / fixed, floored at 0.
    if let Some(s) = set {
        base = s.max(0);
    }
    base
}

/// The force-buy base: 2×(land price + houses). 「购买格子地契和建造已有房子的
/// 资金总价的两倍」. Not scaled by any money-modifying effect
/// (「此次购买的价格不受任何资金变动效果影响」).
pub fn force_price_native(data: &GameData, st: &MatchState, t: usize) -> i32 {
    2 * quote_native(data, st, t).max(0)
}

/// One ownership primitive: write the deed's owner / houses / mortgage in one
/// place, so every buy path (land, agent, card, force, acquire, auction) ends
/// at the same write.
pub fn assign_deed(w: &mut World, t: usize, owner: i32, houses: i32, mortgaged: bool) {
    if t >= w.st.owners.len() {
        return;
    }
    // The owner goes through the one ownership write: it keeps the acquisition
    // ledger (`owned_seq`) and the 「最早获得」 mirror in step with the deed
    // (design G08 §7.7). The houses / mortgage below ride along unchanged.
    w.set_tile_owner(t as i32, owner);
    if t < w.st.houses.len() {
        w.st.houses[t] = houses.max(0);
    }
    if t < w.st.mortgaged.len() {
        w.st.mortgaged[t] = mortgaged;
    }
}

/// The default deal for a buy of `t` by `player` at `kind` / `price`.
///
/// * seller: the bank, except force-buy / 收购 which name the current owner;
/// * owner_after: the buyer;
/// * houses_after: as standing (a raze is a `BuyAssign` rewrite);
/// * mortgaged_after: cleared on an ordinary buy; a force-buy keeps whatever
///   the tile's `FORCE_STAYS_MORTGAGED` prop says (default true for Force --
///   「获得的地契仍为抵押状态」), and an acquisition keeps the deed's existing
///   mortgage (C-Q4 4c).
pub fn default_deal(
    _data: &GameData,
    st: &MatchState,
    t: usize,
    player: usize,
    kind: BuyKind,
    price: i32,
    force_keeps_mortgage: bool,
) -> Deal {
    let seller = match kind {
        BuyKind::Force | BuyKind::Acquire => st.owners.get(t).copied().unwrap_or(-1),
        _ => -1,
    };
    let houses = st.houses.get(t).copied().unwrap_or(0);
    let mortgaged_after = match kind {
        BuyKind::Force => force_keeps_mortgage,
        BuyKind::Acquire => st.mortgaged.get(t).copied().unwrap_or(false),
        _ => false,
    };
    Deal {
        tile: t,
        player,
        kind,
        seller,
        price: price.max(0),
        direct: false,
        owner_after: player as i32,
        houses_after: houses,
        mortgaged_after,
    }
}
// ============================================================ tile quotes

use crate::state::{MoneyFlow, TileQuote, TileQuoteKind};

/// The standing "what to expect" figure for every board tile, from the
/// **viewer's** seat. `viewer = None` (spectator / replay with no seat) is
/// the seat-independent reading: base price / base rent / force-buy.
///
/// Every tile reads relative to the player looking at it, so the tag stays
/// meaningful while other seats act:
/// * unowned → [`TileQuoteKind::Buy`] (what buying would cost the viewer);
/// * another player's → [`TileQuoteKind::Rent`] (the rent the viewer pays on
///   stepping onto it, `flow: MustPay`, captioned `-`);
/// * another player's, mortgaged → [`TileQuoteKind::ForceBuy`];
/// * the viewer's own, on the viewer's turn, next building available →
///   [`TileQuoteKind::Build`] (the next stage's construction cost);
/// * the viewer's own, off-turn or with no next building (build cap, the flat
///   deed 「unupgradeable」, `NO_BUILD`) → [`TileQuoteKind::OwnRent`] (income
///   the viewer generates, `flow: Receive`);
/// * the viewer's own, mortgaged → [`TileQuoteKind::Redeem`] (force-buy does
///   not apply to one's own deed; redeeming is the natural cost to clear the
///   mortgage).
///
/// Buy / force-buy go through [`quote_for`] so the rules crate's `BuyAdd` /
/// `BuyMul` / `BuySet` stages are included (quote == charge). Rent is the
/// pre-pipeline table figure with the counted-house override and the tile's
/// persistent `RENT_FACTOR` / `PAY_FACTOR` scalars -- the same halves
/// `Play::scale_settle_payment` reads. Card `paySplitAdd` / `paySplitMul` / `payCombined*`
/// hooks (「支付减半」 riding a card body, payee redirects, …) need the money
/// pipeline's `raise!` and are **not** included; the caption is the
/// pre-pipeline rent, a known approximation. The current turn's plan factors
/// are also excluded: they shape *this* turn's settles, not a hypothetical
/// later landing.
///
/// Only public state is read (ownership, houses, mortgage, field props), so
/// the quotes respect the hidden-hand rules. The turn seat is public too.
pub fn tile_quotes(
    data: &crate::data::GameData,
    w: &World,
    rules: &dyn crate::engine::rules::CardRules,
    viewer: Option<usize>,
) -> Vec<Option<TileQuote>> {
    let mut out = tile_quotes_base(data, w);
    if let Some(me) = viewer {
        tile_quotes_viewer(&mut out, data, w, rules, me);
    }
    out
}

/// The seat-independent reading (no viewer): list price on an unowned tile, the
/// force-buy sticker on a mortgaged one, base rent otherwise. A client frame is
/// this table plus [`tile_quotes_viewer`]'s overlay for its own seat -- the
/// base is shared by every seat of one `views()` call.
pub fn tile_quotes_base(data: &crate::data::GameData, w: &World) -> Vec<Option<TileQuote>> {
    let st = &w.st;
    let n = data.tiles.len().max(st.owners.len());
    let mut out: Vec<Option<TileQuote>> = vec![None; n];
    for (t, slot) in out.iter_mut().enumerate() {
        let Some(tile) = data.tiles.get(t) else {
            continue;
        };
        if !tile.is_buyable() {
            continue;
        }
        let owner = st.owners.get(t).copied().unwrap_or(-1);
        if owner < 0 {
            let price = quote_native(data, st, t);
            if price >= 0 {
                *slot = Some(TileQuote {
                    kind: TileQuoteKind::Buy,
                    flow: MoneyFlow::MayPay,
                    value: price,
                    max: None,
                });
            }
        } else if w.any_mortgaged(t as i32) {
            *slot = Some(TileQuote {
                kind: TileQuoteKind::ForceBuy,
                flow: MoneyFlow::MayPay,
                value: force_price_native(data, st, t),
                max: None,
            });
        } else {
            let (value, max) = rent_quote(data, w, t, None);
            *slot = Some(TileQuote {
                kind: TileQuoteKind::Rent,
                flow: MoneyFlow::MustPay,
                value,
                max,
            });
        }
    }
    out
}

/// Rewrite a [`tile_quotes_base`] table into `viewer`'s reading: an own tile
/// becomes redeem / build / own-income, another seat's tile the rent the viewer
/// would pay (or the force-buy price while it is mortgaged), and an unowned
/// tile the price the viewer would pay (`BuyGate` / `Buy*` stages included).
/// Every buyable tile is rewritten, so no base figure leaks through.
pub fn tile_quotes_viewer(
    out: &mut [Option<TileQuote>],
    data: &crate::data::GameData,
    w: &World,
    rules: &dyn crate::engine::rules::CardRules,
    me: usize,
) {
    let st = &w.st;
    // `st.turn` is `-1` outside a turn; never a seat then.
    let turn = usize::try_from(st.turn)
        .ok()
        .filter(|s| *s < st.players.len());
    // Batch the bank-sold Land quotes (seller is always the bank). Force
    // quotes name a per-tile seller, so they remain one-by-one.
    let mut land: Vec<usize> = Vec::new();
    for (t, slot) in out.iter_mut().enumerate() {
        let Some(tile) = data.tiles.get(t) else {
            continue;
        };
        if !tile.is_buyable() {
            continue;
        }
        let owner = st.owners.get(t).copied().unwrap_or(-1);
        *slot = None;
        if w.owns(t as i32, me as i32) {
            if w.stake_mortgaged(t as i32, me as i32) {
                // Mortgaged-mine: redeem (see the doc comment above).
                *slot = Some(TileQuote {
                    kind: TileQuoteKind::Redeem,
                    flow: MoneyFlow::MayPay,
                    value: redeem_cost(data, t),
                    max: None,
                });
            } else if turn == Some(me)
                && w.cant_build_on(data, me as i32, t as i32).is_none()
                && w.gate_open(rules, crate::engine::Gate::Pay, me)
                && !st.players.get(me).is_some_and(|p| p.out())
            {
                *slot = Some(TileQuote {
                    kind: TileQuoteKind::Build,
                    flow: MoneyFlow::MayPay,
                    value: build_cost(data, t),
                    max: None,
                });
            } else {
                // Off-turn, build cap, the flat deed / `NO_BUILD`: the income
                // the viewer's tile generates.
                let (value, max) = rent_quote(data, w, t, Some(me));
                *slot = Some(TileQuote {
                    kind: TileQuoteKind::OwnRent,
                    flow: MoneyFlow::Receive,
                    value,
                    max,
                });
            }
        } else if owner >= 0 {
            if w.any_mortgaged(t as i32) {
                // Force-buy names the owner as payee -- one quote per tile.
                let q = quote_for(rules, w, data, me, BuyKind::Force, &[(t, owner)]);
                let q = q.into_iter().next().unwrap_or(Quote {
                    price: -1,
                    eligible: false,
                });
                if q.price >= 0 {
                    *slot = Some(TileQuote {
                        kind: TileQuoteKind::ForceBuy,
                        flow: MoneyFlow::MayPay,
                        value: q.price,
                        max: None,
                    });
                }
            } else {
                // Someone else's land: the rent the viewer pays on a landing,
                // `-`-captioned.
                let (value, max) = rent_quote(data, w, t, Some(me));
                *slot = Some(TileQuote {
                    kind: TileQuoteKind::Rent,
                    flow: MoneyFlow::MustPay,
                    value,
                    max,
                });
            }
        } else {
            land.push(t);
        }
    }
    if !land.is_empty() {
        let qs: Vec<(usize, i32)> = land.iter().map(|&t| (t, -1)).collect();
        let quoted = quote_for(rules, w, data, me, BuyKind::Land, &qs);
        for (t, q) in land.into_iter().zip(quoted) {
            if q.price >= 0 {
                out[t] = Some(TileQuote {
                    kind: TileQuoteKind::Buy,
                    flow: MoneyFlow::MayPay,
                    value: q.price,
                    max: None,
                });
            }
        }
    }
}

/// The rent a landing on `t` would move, as a `(min, max)` pair. `max` is
/// `Some` only for dice rent (`unit × 1d20`).
///
/// Dice rent always counts the **owner's** tiles of the same kind (`pay_rent`),
/// which is public state -- so Rent, OwnRent and the seat-independent quote
/// share one figure. `_viewer` is reserved for future payer-scoped scalars.
fn rent_quote(
    data: &crate::data::GameData,
    w: &World,
    t: usize,
    _viewer: Option<usize>,
) -> (i32, Option<i32>) {
    let Some(tile) = data.tiles.get(t) else {
        return (0, None);
    };
    if w.tile_prop(t as i32, crate::state::prop::RENT_DICE_MULT) > 0 {
        // Rolled at payment time; show the honest dice range. The unit is the
        // live `rentUnitMult` rule param, as the charge path reads it.
        let mult = w.rent_unit_mult();
        let owner = w.st.owners.get(t).copied().unwrap_or(-1);
        let unit = dice_rent_unit(data, w, owner.max(0) as usize, tile.kind.as_str(), mult);
        (unit, Some(unit * 20))
    } else {
        let rent = table_rent(data, w, t);
        // The persistent tile scalars of `scale_settle_payment` (「支付减半」 /
        // 「地租」 as tile props). The turn plan's factors are not included:
        // they shape one settle, not a standing quote.
        (((rent as f64 * tile_money_scale(w, t, true)) as i32), None)
    }
}
