//! `skill:纯田真奈:甜甜圈爱好者`（Sumimi）
//!
//! 规则书（skill sheet, 纯田真奈）:
//! > [资源]：
//! > （1）[火罐]：初始1，上限2。
//! > [自动]：
//! > （1）自己每次[经过]CiRCLE时：获得1个[火罐]。
//! > [主动]：
//! > （1）自己[经过]“购物中心”、“便利店”、“快餐店”、“羽泽咖啡厅”或“山吹面包房”时：可使用1个[火罐]，依次进行以下操作：
//! > 1. 向对应格子进行1次[支付]。可向已抵押的格子正常[支付]其原本收费；若为无主格子，改为[消耗]对应收费金额。
//! > 2. 获得一层[甜甜圈]状态。
//! > [甜甜圈]状态：自己的[消耗]与[支付]资金减半。在获得该状态后的下个回合结束时移除该状态。
//!
//! [主动]（1） 「向对应格子进行一次支付」 is a voluntary pay to the tile's owner (or
//! the bank, when it is unowned) *before* the settle -- a pre-emptive charge
//! that buys the half-price window.
//!
//! 「[甜甜圈]状态：自己的[消耗]与[支付]资金减半。在获得该状态后的下个回合结束时
//! 移除该状态」 -- the window runs through the end of the owner's **next** turn,
//! not the arming turn's. The keyed state carries two `TurnEnd` layers (one lost
//! at each of the owner's own turn-end wear-offs), so an arm on turn T dies at
//! the end of turn T+1. 「自己的[消耗]与[支付]」 scopes both arms to the owner:
//! the pay bend is `actor == owner`, the spend arm reads the same latch.

use bandori_std::ctx::{self, state};
use card_sdk::{key, Action, CardDef, Filter, Msg, On};

/// 「你的资金消耗减半」 -- two `TurnEnd` layers, so the window runs through
/// the end of the owner's **next** turn (the arming turn's end takes the first).
const HALF: &str = "skill.manaDonut.half";
/// One `Pass` entry serves both clauses -- `CardInfo::entry` answers only the
/// **first** entry per (kind, trigger), so the two bodies share one dispatch.
/// The condition is "the body will do something": either the CiRCLE gain, or
/// the shop offer (which needs a 火罐 to spend).
const PASS_PRE: &str = "actor == owner && (tile.id == tile_named('CiRCLE') || \
     (charge(owner) >= 1 && (tile.id == tile_named('购物中心') || \
       tile.id == tile_named('便利店') || tile.id == tile_named('快餐店') || \
       tile.id == tile_named('羽泽咖啡厅') || tile.id == tile_named('山吹面包房'))))";

pub const MANA: CardDef = CardDef::new(
    "skill:纯田真奈:甜甜圈爱好者",
    &[
        // 「初始1」 is created at game start; the cap is declared here and
        // re-declared (only when unset) at a turn start so a mid-game
        // placement still gets one. Both write only what they must.
        On::Action(Action::DeckAtGameStart("card.placed", None, declare_cap)).silent(),
        On::Action(Action::TurnStartBefore(
            "card.placed",
            Some(cap_unset),
            declare_cap,
        ))
        .silent(),
        // [自动]（1）+[主动]（1） one `Pass` entry (see [`PASS_PRE`]); the body picks the
        // branch. The choice / spend / pay stay in the body.
        On::Action(Action::Pass("card.placed && (actor == owner && (tile.id == tile_named('CiRCLE') ||      (charge(owner) >= 1 && (tile.id == tile_named('购物中心') ||        tile.id == tile_named('便利店') || tile.id == tile_named('快餐店') ||        tile.id == tile_named('羽泽咖啡厅') || tile.id == tile_named('山吹面包房')))))", None, on_pass)),
        // 「自己的[消耗]与[支付]资金减半」 -- only the owner's own pays, and
        // only while the window is armed. `value > 0` is the amount floor.
        //
        // ABI v74 Pattern A: pure integer transform `(value + 1) / 2` (the old
        // `set_pay_amount((amount + 1) / 2)`). No prompt, no side effects -- the
        // `pay(` hit in the catalog is `ctx::pay` in [`on_pass`], not here.
        On::Filter(Filter::PaySplitMul(
            "actor == owner && card.placed && slot('skill.manaDonut.half') > 0 && value > 0",
            None,
            on_pay,
        )),
        // 「自己的[消耗]…资金减半」 -- the same latch on the raw-消耗 window
        // (`spendBefore`, raised before a redeem / auction / `lose_raw` debit
        // at the full cost). The body shaves it with `set_pay_amount`.
        On::Action(Action::SpendBefore(
            "actor == owner && card.placed && slot('skill.manaDonut.half') > 0 && value > 0",
            None,
            on_spend,
        )),
        // No `TurnEnd` clear: the two `TurnEnd` layers tick off at the owner's
        // own wear-offs (before the `TurnEnd` hook fires).
    ],
)
.rule()
// 「（初始1，上限2）」
.props(&[
    (bandori_std::fire::FIRE_INITIAL, 1),
    (bandori_std::fire::FIRE_CAP, 2),
]);

/// The TurnStartBefore re-declare only does something when the cap is still
/// unset (a mid-game placement of the skill). `state::max` is not in the CEL
/// schema, so this is the residual.
fn cap_unset(player_id: i32) -> bool {
    bandori_std::fire::max(player_id) == 0
}

/// 「初始1，上限2」.
fn declare_cap(player_id: i32) -> card_sdk::Asked {
    crate::fire_pot(player_id);
    Ok(())
}

/// （1）「每次[经过]CiRCLE时获得1个[火罐]」 / [主动]（1） the shop offer. The
/// condition already picked "something happens"; this picks which.
fn on_pass(player_id: i32) -> card_sdk::Asked {
    let t = ctx::trigger::tile();
    // （1）「每次[经过]CiRCLE时获得1个[火罐]」
    if t == ctx::tile_named("CiRCLE") {
        bandori_std::fire::gain(player_id, 1, &Msg::new(key!("mana_gain")))?;
        return Ok(());
    }
    // [主动]（1）「经过"购物中心"，…时，在触发结算前可选择消耗一个火罐并向对应格子
    // 进行一次支付」. The fire check is the condition (`charge(owner) >= 1`);
    // everything after the offer is resolution-time content.
    let price = ctx::rent_of(t).max(ctx::buy_price(t));
    if !ctx::ask_yes(
        player_id,
        &Msg::new(key!("mana_title")),
        &Msg::new(key!("mana_ask"))
            .tile("tile", t)
            .i("n", price as i64),
    )? {
        return Ok(());
    }
    if !bandori_std::fire::spend_skill(player_id, 1, &Msg::new(key!("mana_spend")))? {
        return Ok(());
    }
    // 「可向抵押格子正常支付其原本收费，若为无主格子则为消耗对应收费资金」 --
    // the pay goes to the owner when there is one, and simply leaves otherwise.
    let owner = ctx::tile_owner(t);
    if owner >= 0 && owner != player_id {
        ctx::transfer(player_id, owner, price, &Msg::new(key!("mana_pay")))?;
    } else {
        ctx::pay(player_id, price, &Msg::new(key!("mana_pay")))?;
    }
    // 「之后，直到你的下个回合结束，你的资金消耗减半」 -- two `TurnEnd`
    // layers: one is lost at this turn's wear-off, the second at the owner's
    // next turn end. The window therefore covers the rest of this turn, the
    // other players' turns, and the owner's next turn through its end.
    state::set(player_id, HALF, 2);
    state::set_expires(player_id, HALF, bandori_std::ctx::state::TURN_END);
    ctx::log(player_id, &Msg::new(key!("mana_half")));
    Ok(())
}

/// 「自己的[支付]资金减半」. `value > 0` is the condition.
/// Pure Filter body (ABI v74 Pattern A): the ceil-half figure is the return.
fn on_pay(_player_id: i32, value: i32) -> i32 {
    (value + 1) / 2
}

/// 「自己的[消耗]资金减半」 -- the `spendBefore` arm. The same ceil-half figure,
/// written back over the pending debit.
fn on_spend(_player_id: i32) -> card_sdk::Asked {
    let v = ctx::trigger::value();
    if v > 0 {
        ctx::trigger::set_pay_amount((v + 1) / 2);
    }
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn declare_cap_kani(player_id: i32) -> card_sdk::Asked {
    declare_cap(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_pass_kani(player_id: i32) -> card_sdk::Asked {
    on_pass(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_pay_kani(player_id: i32, value: i32) -> i32 {
    on_pay(player_id, value)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_spend_kani(player_id: i32) -> card_sdk::Asked {
    on_spend(player_id)
}
