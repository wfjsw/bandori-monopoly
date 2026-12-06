//! `tile:property` -- [可购买格子] 的 [结算].
//!
//! 规则书（data/rules.txt, 「基础[结算]规则」, lines 100–106）:
//! > · 无主的[可购买格子]的[结算]是：可选择[消耗]购买格子地契和建造已有房子的资金总价，获得格子地契和拥有权。
//! > · 玩家拥有的[可购买格子]的[结算]是：
//! > 　· 如果格子地契未抵押则可选择[消耗]格子地契所标注的房屋建筑费进行升级建造，每块地有标注的等级上限（例：所有RiNG不可升级，购物中心最大等级为三栋房屋）。升级所[消耗]的资金不可通过[抵押]正在升级的格子地契获得。
//! > 　· 如果格子地契已抵押则无效果。
//! > · 其他玩家拥有的[可购买格子]的[结算]是：
//! > 　· 如果格子地契未抵押则[支付]拥有格子的玩家格子地契所标记的现等级地租。
//! > 　· 如果格子地契已抵押则可选择[支付]拥有格子的玩家购买格子地契和建造已有房子的资金总价的两倍，从该玩家处强行购买该格地契，获得的地契仍为抵押状态。此次购买的价格不受任何资金变动效果影响，收款方无论处于何种状态都可正常收款。
//!
//! and 「专有名词」:
//! > · [可购买格子]：非CiRCLE，CiRCLE 咖啡厅，江户川乐器店，流星堂，或[地产商]的格子。
//!
//! The four-way branch (unowned / own / other, each split on mortgaged) is the
//! body. Each step is an engine primitive -- `ctx::offer_buy` / `offer_build` /
//! `pay_rent` / `offer_force_buy` -- so the body is citations and calls.
//!
//! "Own" is `ctx::owns_tile`, not a primary-owner comparison: a co-held deed
//! (「视为同时拥有」, Poppin' Party's 星之鼓动山丘) belongs to every holder. A
//! co-held deed also mortgages **per holder** -- [`mortgage`] / [`redeem`]
//! read the player's own stake (`ctx::mortgaged_for`), while the tile-wide
//! `ctx::mortgaged_of` stays the any-stake aggregate.
//!
//! Two of the quoted clauses are enforced elsewhere; cite the live site rather
//! than restating them here:
//!
//! - 「每块地有标注的等级上限」 -- the cap is the tile's rent-table length
//!   (`rent.len() - 1`; `prop::BUILD_MAX` is the same figure under its prop
//!   name, `crates/game-core/src/state.rs`). The refusals live in the engine's
//!   build gate (`crates/game-core/src/engine/ops.rs` `cant_build_on`: no
//!   upgrade row, a stamped `BUILD_MAX = 0`, or `houses >= rent.len() - 1`).
//!   This body only offers; it does not re-check the cap. See [`crate::ring`]
//!   for the `buildMax = 0` RiNG case (「所有RiNG不可升级」).
//! - 「升级所[消耗]的资金不可通过[抵押]正在升级的格子地契获得」 -- enforced by
//!   the pay pipeline's optional-funding arm (`PlayCtx::offer_mortgage_funds`'s
//!   `exclude`, `crates/game-core/src/engine/play.rs`), not by a flag here and
//!   not by the `mortgage` body: the deed being built on is never offered in
//!   the raise-funds prompt. [`crate::deed`] restates it beside the rest of the
//!   deed-economics clauses (规则书 基础规则 5–6).

use bandori_std::ctx;
use card_sdk::abi::{prop, TriggerKind};
use card_sdk::{CardDef, Msg, On};

pub const PROPERTY: CardDef = CardDef::new(
    "tile:property",
    &[
        On::Settle("", None, settle),
        On::Buy("", None, buy),
        On::Build("", None, build),
        On::Mortgage("", None, mortgage),
        On::Redeem("", None, redeem),
    ],
)
.board_role("tile");

/// 规则书: the whole of lines 100–106 -- who owns the deed, and whether it is
/// mortgaged, decide which of the five clauses fires.
/// `tile:ring` reuses this body (see `ring.rs`).
pub(crate) fn settle(player_id: i32) -> card_sdk::Asked {
    let at = ctx::self_tile().unwrap_or(-1);
    if at < 0 {
        return Ok(());
    }
    // 「视为…地产商格子」 (soyo 通透的颜色): the landing carries the per-player
    // `dealer` class, so the dealer body settles it instead of this one (the
    // skill calls `settle_tile_at` on the agent tile).
    if ctx::tile_in(player_id, at, "dealer") {
        return Ok(());
    }
    // The settle IS the optional buy / build (规则书 「无主的[可购买格子]的[结算]
    // 是：可选择[消耗]…获得格子地契和拥有权」) -- offered as part of the settle,
    // not deferred to the end phase. 基础[结算] item 8 (「购买与建造二选一，
    // 购买后不可立即在同一格建造」) is the engine's: the settle entry's one
    // operation slot is spent by the first offer, so this body's re-run after
    // the answer does not offer the other operation.
    let owner = ctx::tile_owner(at);
    // A co-holder (「视为同时拥有」) lands as an owner.
    if ctx::owns_tile(at, player_id) {
        // 「如果格子地契已抵押则无效果」 is the build gate's. 「每块地有标注的等级上限」 is checked in that same
        // gate (see the module doc); this body only offers.
        let _ = ctx::prop(prop::BUILD_MAX);
        ctx::offer_build(player_id, at)?;
    } else if co_held_stands_down(at) {
        // 「视为同时拥有」: a co-held deed's rent is the holders' split
        // (`skill:Poppin' Party:星之鼓动` (3), paid at `settleBefore`), so the
        // single primary-owner charge stands down. The split zeroes the
        // settle declaration (`trigger::set_pay_amount(0)`, carried onto this
        // body as its trigger value) and then pays each holder; with no live
        // un-mortgaged holder it pays nobody, which is the same result.
    } else if owner < 0 {
        ctx::offer_buy(player_id, at)?;
    } else if ctx::mortgaged_of(at) {
        // 「此次购买的价格不受任何 资金变动效果影响，收款方无论处于何种状态都可正常收款」 is that routine's (it moves money
        // directly, outside the pay pipeline).
        ctx::offer_force_buy(player_id, at)?;
    } else {
        ctx::pay_rent(player_id, at, false)?;
    }
    Ok(())
}

/// Does a 「视为同时拥有」 deed's ordinary charge stand down for this settle?
///
/// Yes when the `settleBefore` pre-stage zeroed the settle declaration (the
/// Poppin' Party rent split pays every holder itself and leaves `0` behind,
/// carried onto this body as its trigger value), and when no co-holder can be
/// paid at all (every stake mortgaged / out -- the split pays nobody too).
/// An untouched declaration (`-1`) on a deed whose holders are payable falls
/// through to the ordinary charge, which is what a table without the band
/// skill in play (stripped fixtures) expects.
fn co_held_stands_down(at: i32) -> bool {
    let mut held = false;
    let mut payee = false;
    for p in 0..ctx::player_count() {
        if ctx::is_co_owner(at, p) {
            held = true;
            if !ctx::player_out(p) && !ctx::mortgaged_for(at, p) {
                payee = true;
            }
        }
    }
    held && (ctx::trigger::value() == 0 || !payee)
}

/// 规则书 「无主的[可购买格子]的[结算]是：可选择[消耗]购买格子地契和建造已有
/// 房子的资金总价，获得格子地契和拥有权」 -- the perform half of a buy.
///
/// The body owns eligibility, the quote and the order of steps. Each step is a
/// generic mechanism primitive: `ctx::raise` (filter fold for `BuyGate` /
/// `BuyAssign`, action chain for `buyBefore` / `bought` / `buyAfter`),
/// `ctx::pay_buy` (the money pipeline -- paySplitAdd/paySplitMul/payCombined, allow_mortgage
/// funding prompts), `ctx::assign_deed`, `ctx::log`.
///
/// `trigger::value()` is the reason (0 = settle offer, 1 = card-driven,
/// 2 = agent, 3 = acquire / auction); `trigger::buy_kind()` is the BuyKind.
/// Force-buy money stays a direct transfer outside effects (规则书 其他规则 6)
/// and does not enter this body.
pub(crate) fn buy(player_id: i32) -> card_sdk::Asked {
    let at = ctx::self_tile().unwrap_or(-1);
    if at < 0 {
        return Ok(());
    }
    // Re-run-safe eligibility: someone else owns it. (The engine dispatch
    // already refuses an already-owned tile once; this check survives the
    // replay model's body re-runs after `assign_deed` because we are then the
    // owner and the sequence continues on the answer log.)
    let owner = ctx::tile_owner(at);
    if owner >= 0 && owner != player_id {
        return Ok(());
    }
    let kind = card_sdk::ctx::trigger::buy_kind();
    let reason = card_sdk::ctx::trigger::value();
    let _ = reason;
    // `BuyGate` (FilterFlag): may this player buy this tile at all? The
    // quote below also runs it in pure preview; this is the real raise.
    let base = ctx::buy_price(at);
    if !ctx::raise(player_id, TriggerKind::BuyGate, base)? {
        return Ok(());
    }
    // `buyBefore` -- a real pre-hook (runs even on the no-op path).
    if !ctx::raise(player_id, TriggerKind::BuyBefore, base)? {
        return Ok(());
    }
    // The hook-aware quote (`BuyAdd` → `BuyMul` → `BuySet`), so quote ==
    // charge (`docs/PURCHASE.md`).
    let quotes = ctx::buy_quotes(player_id, kind, &[at]);
    let (price, eligible) = quotes.first().copied().unwrap_or((-1, false));
    if !eligible || price < 0 {
        return Ok(());
    }
    let price = price.max(0);
    // Pay through the money pipeline. Land / Agent arm the optional
    // mortgage-funding prompt; the pipeline can suspend (Halt) and resume.
    if price > 0 {
        let paid = ctx::pay_buy(player_id, at, price, kind)?;
        if paid < 0 {
            return Ok(());
        }
    }
    // `BuyAssign` (FilterValue): rewrite owner / houses / mortgaged before
    // the one ownership write (`docs/PURCHASE.md`).
    let houses = ctx::houses_of(at);
    card_sdk::ctx::trigger::set_deal_owner(player_id);
    card_sdk::ctx::trigger::set_deal_houses(houses);
    card_sdk::ctx::trigger::set_deal_mortgaged(false);
    if !ctx::raise(player_id, TriggerKind::BuyAssign, price)? {
        return Ok(());
    }
    let deal_owner = card_sdk::ctx::trigger::deal_owner();
    let deal_houses = card_sdk::ctx::trigger::deal_houses();
    let deal_mortgaged = card_sdk::ctx::trigger::deal_mortgaged();
    ctx::assign_deed(player_id, at, deal_owner, deal_houses, deal_mortgaged);
    let mut text = Msg::new("log.buy")
        .player_id("who", player_id)
        .tile("tile", at)
        .n("price", price as i64);
    if houses > 0 {
        text = text.msg(
            "extra",
            &Msg::new("log.part.incl_houses").i("h", houses as i64),
        );
    }
    ctx::log(player_id, &text);
    // `bought` (hook) -- the owner is set. `buyAfter` -- the deed has changed hands.
    ctx::raise(player_id, TriggerKind::Bought, price)?;
    ctx::raise(player_id, TriggerKind::BuyAfter, price)?;
    Ok(())
}

/// 规则书 「玩家拥有的[可购买格子]的[结算]是：…可选择[消耗]格子地契所标注的
/// 房屋建筑费进行升级建造」 -- the perform half of a build.
pub(crate) fn build(player_id: i32) -> card_sdk::Asked {
    let at = ctx::self_tile().unwrap_or(-1);
    if at < 0 {
        return Ok(());
    }
    // Re-run-safe: not ours, or our own stake already mortgaged
    // (「如果格子地契已抵押则无效果」).
    if !ctx::owns_tile(at, player_id) || ctx::mortgaged_for(at, player_id) {
        return Ok(());
    }
    // `buildBefore` -- a real pre-hook.
    if !ctx::raise(player_id, TriggerKind::BuildBefore, 0)? {
        return Ok(());
    }
    // The build cost (`buildMax` / `rent.len() - 1` is the level cap).
    // `pay_build` applies `build_cost_pct` / `build_discount` on the engine
    // side and answers the amount actually paid (-1 = refused).
    let cost = ctx::build_cost(at).max(0);
    let mut spent = 0i32;
    if cost > 0 {
        let paid = ctx::pay_build(player_id, at, cost)?;
        if paid < 0 {
            return Ok(());
        }
        spent = paid;
    }
    // One house. `ctx::add_house` writes the count (its commit also raises
    // `houseAdded` for guest-driven adds; we raise it here so the order is
    // log → houseAdded → buildAfter, matching the engine's `build`).
    let h = ctx::add_house(at, 1);
    if h <= 0 {
        return Ok(());
    }
    let text = Msg::new("log.build")
        .player_id("who", player_id)
        .tile("tile", at)
        .i("nth", h as i64)
        .n("cost", spent as i64);
    ctx::log(player_id, &text);
    // `houseAdded` (75) -- 「你拥有格子上的房屋总数增加时」.
    ctx::raise(player_id, card_sdk::abi::ActionKind::HouseAdded, h)?;
    // `buildAfter` -- only after the house actually commits.
    ctx::raise(player_id, TriggerKind::BuildAfter, 0)?;
    Ok(())
}

/// 规则书 基础规则 5: 「运营阶段及需[支付]或[消耗]资金且资金不足时可以选择
/// 抵押拥有的地契，抵押后[获得]地契购买价格50%的资金」.
///
/// The body owns eligibility and the payout; `ctx::commit_mortgage` is the
/// mechanism (flag write + direct money move -- 「不受任何效果影响」).
/// `trigger.value` is the reason: 0 = player act (needs 运营阶段), 1 =
/// raise-funds (mid-payment, short of funds), 2 = optional funding prompt
/// (mid-payment, the payer asked).
pub(crate) fn mortgage(player_id: i32) -> card_sdk::Asked {
    let at = ctx::self_tile().unwrap_or(-1);
    if at < 0 {
        return Ok(());
    }
    // Ownership / standing. A co-held deed mortgages per holder: only this
    // holder's own stake must be unmortgaged.
    if !ctx::owns_tile(at, player_id) || ctx::mortgaged_for(at, player_id) {
        return Ok(());
    }
    // 「不可被抵押」 tile prop (e.g. RiNG) -- tile-wide, so `tile_prop`.
    if ctx::tile_prop(at, prop::NO_MORTGAGE) > 0 {
        return Ok(());
    }
    if !ctx::can_pay(player_id) {
        return Ok(());
    }
    // The phase/turn gate. Reason 0 (player act) needs 运营阶段 (step 2);
    // raise-funds / optional funding (reason 1 / 2) run mid-payment and skip
    // the phase half -- 「需[支付]或[消耗]资金且资金不足时」 is that window.
    let reason = card_sdk::ctx::trigger::value();
    if reason == 0 && card_sdk::ctx::trigger::step() != 2 {
        return Ok(());
    }
    let amount = crate::deed::mortgage_value(ctx::tile_price(at));
    if amount <= 0 {
        return Ok(());
    }
    ctx::commit_mortgage(player_id, at, amount);
    Ok(())
}

/// 规则书 基础规则 6: 「运营阶段可赎回拥有的地契，赎回后[消耗]地契购买价格
/// 60%的资金」. Money is 「不受任何效果影响」 -- `ctx::commit_redeem` moves it
/// directly.
pub(crate) fn redeem(player_id: i32) -> card_sdk::Asked {
    let at = ctx::self_tile().unwrap_or(-1);
    if at < 0 {
        return Ok(());
    }
    if !ctx::owns_tile(at, player_id) || !ctx::mortgaged_for(at, player_id) {
        return Ok(());
    }
    // 「运营阶段」 only.
    if card_sdk::ctx::trigger::step() != 2 {
        return Ok(());
    }
    let cost = crate::deed::redeem_cost(ctx::tile_price(at));
    if ctx::money_of(player_id) < cost {
        return Ok(());
    }
    ctx::commit_redeem(player_id, at, cost)?;
    Ok(())
}

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn settle_kani(player_id: i32) -> card_sdk::Asked {
    settle(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn buy_kani(player_id: i32) -> card_sdk::Asked {
    buy(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn build_kani(player_id: i32) -> card_sdk::Asked {
    build(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn mortgage_kani(player_id: i32) -> card_sdk::Asked {
    mortgage(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn redeem_kani(player_id: i32) -> card_sdk::Asked {
    redeem(player_id)
}
