//! `skill:Poppin' Party:星之鼓动`
//!
//! 规则书（band sheet, Poppin' Party）:
//! > [资源]：
//! > （1）[星星贴纸]：初始0。
//! > （2）[奇迹水晶]：初始0。
//! > [自动]：
//! > （1）自己[经过]1、16、31或46号格子时：获得1个[星星贴纸]。
//! > （2）自己无法获取[CiRCLE奖励]。
//! > （3）游戏开始时，所有Poppin' Party角色视为同时拥有“星之鼓动山丘”，并适用以下规则：
//! > - Poppin' Party角色可正常抵押“星之鼓动山丘”；
//! > - 非Poppin' Party角色对“星之鼓动山丘”的[结算]改为[分摊][支付]所有未抵押“星之鼓动山丘”的Poppin' Party角色；
//! > - “星之鼓动山丘”不可通过抵押后的双倍[支付]购买，只有全部Poppin' Party角色[破产]后才可被正常购买。
//! > （4）自己不能通过[主要移动]的[结算]盖房。
//! > [主动]：
//! > （1）自己[经过]1、16、31或46号格子，可依次进行以下操作：
//! > 1. 使用2个[星星贴纸]，为此卡添加1个[奇迹水晶]；
//! > 2. 使用此卡的2个[奇迹水晶]，选择自己[抽卡]1张或[获得]2000资金。此步骤每回合限1次。
//! > 上述两个步骤均可选择不执行。
//!
//! 「星星贴纸」 is a player counter; 「为此卡添加1个[奇迹水晶]」 is a band-card
//! crystal. [自动]（3） is the hill's ownership shared across the band.

use bandori_std::ctx::{self, state};
use card_sdk::{key, Action, CardDef, Filter, GateValue, Msg, On};

#[allow(dead_code)]
const ID: &str = "skill:Poppin' Party:星之鼓动";
/// 「星星贴纸」.
const STICKER: &str = "星星贴纸";
/// 「使用此卡[奇迹水晶]的效果为1回合1次」.
const USED: &str = "skill.poppin.used";
/// The raise id of the last hill split. Every copy of this band card hears the
/// same `settleBefore`, so the split reads this to run once (「分摊支付」 is one
/// division of the rent, not one per copy of the card).
const SPLIT_RAISE: &str = "poppin.splitRaise";

pub const POPPIN: CardDef = CardDef::new(
    "skill:Poppin' Party:星之鼓动",
    &[
        On::Action(Action::TurnStartBefore(
            card_sdk::condition::MINE,
            None,
            at_turn_start,
        ))
        .silent(),
        // [自动]（3）「游戏开始时所有Poppin' Party角色视为同时拥有"星之鼓动山丘"」.
        // A deed write is a visible outcome (`ctx::set_owner`), so the entry is
        // not `silent`.
        On::Action(Action::DeckAtGameStart("", None, grant_ownership)),
        // [自动]（1）'s 「[经过]第#1，#16，#31，#46号格子时」 is the hook's applicability,
        // not its effect. The four spots are fixed tile ids, so the OR is the
        // condition (docs/GUARDS.md §0); a body that ran and immediately
        // returned still flashed -- one per step of every walk.
        On::Action(Action::Pass(
            "actor == owner && (tile.id == 1 || tile.id == 16 || tile.id == 31 || tile.id == 46)",
            None,
            on_pass,
        )),
        // The settle hook splits two ways: the owner's own settle re-arms the
        // CiRCLE/build vetoes, anyone else's settle on 星之鼓动山丘 splits rent.
        // The guard admits exactly those two shapes (docs/GUARDS.md three-layer).
        On::Action(Action::SettleBefore(
            "",
            Some(before_settle_applies),
            before_settle,
        )),
        // One Play entry for both press effects (the engine dispatches only
        // the first). 规则书[主动]（1） chains two independent 「随后可使用…」 actions
        // (2 stickers -> 1 crystal, then 2 crystals -> draw 1 or +2000) rather
        // than one press with two modes, so each press activates one of them
        // and the player presses again for the other. The gate admits whenever
        // either is available; the body lists the available options and skips
        // the prompt when only one is. The 「或」 inside the crystal half is its
        // own sub-choice (draw 1 vs +2000).
        // 规则书（`PPP:Returns` [持续]（3））: 「使用因此卡获得的乐队技能卡的[主动]效果时需要使用1个[星星贴纸]」 -- an activation **cost** (ENG-COST): the borrowed copy
        // needs 1 sticker, the owner's own band card is free. The host refuses a
        // short player and charges the sticker before the body; the body no
        // longer pays it itself.
        On::Play("", Some(cant_play), press).cost(STICKER, crate::copy_sticker_cost),
        // [自动]（3）「星之鼓动山丘不可被抵押双倍支付购买，只有全部Poppin' Party角色
        // 破产后才可被正常购买」 -- a `BuyGate`, which the engine runs for **every**
        // [`BuyKind`] (Force included), so the lock covers 「抵押双倍支付购买」
        // too (`docs/PURCHASE.md`). The body-top tile check is the condition
        // (`tile.id == tile_named('星之鼓动山丘')` -- an unknown name reads -1 and so
        // never matches a real buy tile); 「只有全部…破产后」 is the residual
        // guard, a derived scan outside the CEL schema (docs/GUARDS.md §4.2c).
        // Gate payload so the denial reason rides `reason`.
        On::Filter(Filter::BuyGate(
            "tile.id == tile_named('星之鼓动山丘')",
            Some(lock_hill_applies),
            lock_hill,
        )),
    ],
)
.rule();

/// [自动]（3）「游戏开始时所有Poppin' Party角色视为同时拥有"星之鼓动山丘"」 -- the
/// hill gets a holder row at game start: this card's owner as the primary
/// (the deed needs one for display / the ordinary rent path) and every band
/// character as a co-holder, this one included. Deed eligibility reads
/// `ctx::owns_tile`, so each member may mortgage their own stake.
fn grant_ownership(player_id: i32) -> card_sdk::Asked {
    let hill = ctx::tile_named("星之鼓动山丘");
    if hill < 0 {
        return Ok(());
    }
    if ctx::tile_owner(hill) < 0 {
        ctx::set_owner(hill, player_id);
    }
    for p in 0..ctx::player_count() {
        if ctx::in_group(p, "Poppin' Party") {
            ctx::add_co_owner(hill, p);
        }
    }
    Ok(())
}

/// [自动]（3）'s purchase lock. The tile is the entry's condition; whether any
/// Poppin' Party character is still in the game is [`lock_hill_applies`].
/// Pure: deny via `allowed: Some(false)`; the reason rides `GateValue.reason`.
fn lock_hill(player_id: i32, mut g: GateValue) -> GateValue {
    // 「只有全部Poppin' Party角色破产后才可被正常购买」 -- someone is still
    // standing, so the lock holds.
    ctx::log(player_id, &Msg::new(key!("poppin_locked")));
    g.allowed = Some(false);
    g.reason = Some(key!("poppin_locked"));
    g
}

/// 「只有全部Poppin' Party角色破产后才可被正常购买」 -- the lock is in play
/// while any Poppin' Party character has not gone bankrupt. A derived scan
/// over every seat (there is no `out(seat)` in the CEL schema), so it is the
/// residual guard of [`lock_hill`] (docs/GUARDS.md §4.2c).
fn lock_hill_applies(_player_id: i32) -> bool {
    (0..ctx::player_count()).any(|p| ctx::in_group(p, "Poppin' Party") && !ctx::player_out(p))
}

/// `SettleBefore`'s applicability: the owner's own settle (the [自动]（2）/[自动]（4）
/// re-arm), or a non-band settler on 星之鼓动山丘 (the [自动]（3） rent split). Pure
/// reads only -- the same instant as the body (`run_hook` runs both on one
/// store), so nothing here is resolution-time.
fn before_settle_applies(player_id: i32) -> bool {
    let actor = ctx::trigger::player_id();
    if actor == player_id {
        // Own settle: only a CiRCLE pass (the [自动]（2） veto re-arm) or a main-move
        // settle (the [自动]（4） build veto). Anything else is a no-op body.
        return ctx::is_start(ctx::trigger::tile())
            || (ctx::trigger::move_is_main() && !returns_neutralises_skill4(player_id));
    }
    let hill = ctx::tile_named("星之鼓动山丘");
    if hill < 0 || ctx::trigger::tile() != hill {
        return false;
    }
    if ctx::in_group(actor, "Poppin' Party") {
        return false;
    }
    // The settle's rent is the base the split divides; `settleBefore` carries
    // no value of its own, so the tile's own figure is read (houses included,
    // no dice spend).
    if ctx::rent_of(hill) <= 0 {
        return false;
    }
    // At least one un-mortgaged, still-standing Poppin' Party payee.
    (0..ctx::player_count()).any(|p| {
        ctx::in_group(p, "Poppin' Party") && !ctx::player_out(p) && !ctx::mortgaged_for(hill, p)
    })
}

/// PPP:Returns 「无效[拥有者]Poppin' Party乐队卡的[自动]（4）效果」 (ruling 2026-10-06)
/// -- while Returns sits on the owner's field, skill (4) does nothing. The
/// probe is a direct field scan: a token would survive `Returns` leaving the
/// field and silently keep the veto lifted.
fn returns_neutralises_skill4(player_id: i32) -> bool {
    ctx::find_card(player_id, "PPP:Returns").is_some()
}

fn at_turn_start(player_id: i32) -> card_sdk::Asked {
    state::set(player_id, USED, 0);
    // [自动]（2）「无法获取[CiRCLE奖励]」 -- `prop::NO_REWARD` on this instance
    // (`docs/TILES.md`), consulted by the CiRCLE-reward step off the passing
    // player's field. Set every turn start so the prop tracks the card's
    // presence (gone with the card).
    ctx::set_prop(card_sdk::abi::prop::NO_REWARD, 1);
    // [自动]（4）「不能通过[主要移动]的[结算]盖房」 -- `prop::NO_BUILD` on this
    // instance (`docs/TILES.md`), read by `cant_build_on` off the owner's
    // field. Gone with the card. Neutralised by Returns' [持续]（1）.
    if !returns_neutralises_skill4(player_id) {
        ctx::set_prop(card_sdk::abi::prop::NO_BUILD, 1);
    } else {
        ctx::set_prop(card_sdk::abi::prop::NO_BUILD, 0);
    }
    Ok(())
}

/// [自动]（1）「[经过]第#1，#16，#31，#46号格子时获得一个星星贴纸」. The spots are
/// the condition (`tile.id == 1 || …`) -- the body only hands the sticker out.
fn on_pass(player_id: i32) -> card_sdk::Asked {
    ctx::add_held_by_name(player_id, STICKER, 1, i32::MAX)?;
    ctx::log(
        player_id,
        &Msg::new(key!("poppin_sticker")).tile("tile", ctx::trigger::tile()),
    );
    Ok(())
}

/// [自动]（2）「无法获取[CiRCLE奖励]」, and [自动]（3）'s rent split. Applicability is
/// [`before_settle_applies`]'s job: this side either re-arms the owner's
/// vetoes or splits the hill's rent, and both are effects.
fn before_settle(player_id: i32) -> card_sdk::Asked {
    if ctx::trigger::player_id() == player_id {
        // [自动]（2） -- this player's own pass earns nothing. The veto is already
        // armed on this instance at the turn start; re-arm so a pass that
        // arrives before the first turn start of the match is covered too.
        if ctx::is_start(ctx::trigger::tile()) {
            ctx::set_prop(card_sdk::abi::prop::NO_REWARD, 1);
        }
        // [自动]（4） -- the `NO_BUILD` placement on this instance is the effective
        // main-move settle veto. Neutralised by Returns' [持续]（1） at turn start.
        return Ok(());
    }
    // [自动]（3）「非Poppin' Party角色对"星之鼓动山丘"的[结算]改为分摊支付给所有
    // 未抵押"星之鼓动山丘"的Poppin' Party角色」
    // 「所有未抵押"星之鼓动山丘"的Poppin' Party角色」 -- the split is per
    // holder's own mortgage stake and skips seats that have gone out.
    let hill = ctx::tile_named("星之鼓动山丘");
    // One split per raise, not per copy: every Poppin' Party seat carries this
    // band card (and `PPP:Returns` borrows a second copy beside it), so the
    // engine dispatches this hook once per instance. 「分摊支付」 is the rent
    // divided once -- the raise id is the latch.
    let raise = ctx::trigger::uid();
    if raise != 0 && ctx::tile_prop(hill, SPLIT_RAISE) == raise {
        return Ok(());
    }
    if raise != 0 {
        ctx::set_tile_prop(hill, SPLIT_RAISE, raise);
    }
    let mut payees: alloc::vec::Vec<i32> = alloc::vec::Vec::new();
    for p in 0..ctx::player_count() {
        if ctx::in_group(p, "Poppin' Party") && !ctx::player_out(p) && !ctx::mortgaged_for(hill, p)
        {
            payees.push(p);
        }
    }
    // The settle's own rent. `settleBefore` carries no value, so the tile's
    // figure is read here (the same table the property body would charge).
    let amount = ctx::rent_of(hill);
    // `PIPELINE-AUDIT` Q2: the command-wide pre-split stage shapes the settled
    // amount before it divides among the payees (the 「分摊前」 figure).
    let reason = Msg::new(key!("poppin_share"));
    let from = ctx::trigger::player_id();
    let Some(shaped) = ctx::pay_total(from, payees[0], amount, &reason)? else {
        return Ok(());
    };
    let each = shaped / (payees.len() as i32).max(1);
    // The settle's own body would otherwise charge the tile's rent a second
    // time. Zeroing the declaration is the carrier: the engine moves the
    // `settleBefore` value onto the settle, and the tile body sees it as its
    // trigger value and stands down.
    ctx::trigger::set_pay_amount(0);
    for p in payees {
        ctx::pay_leg(from, p, each, &reason)?;
    }
    ctx::log(
        player_id,
        &Msg::new(key!("poppin_shared")).i("n", each as i64),
    );
    Ok(())
}

/// Which press effects are available right now, in rulebook order: the
/// sticker->crystal exchange and the crystal->draw/cash spend.
///
/// `budget` is the stickers the option may spend: the gate passes
/// `held - tax` (the tax is charged later, by the host), the body passes the
/// already-charged `held`. The sticker option needs its own 「使用2个星星贴纸」
/// on top, or a borrowed copy with exactly 2 stickers passes the gate, burns
/// the tax, and then skips the effect.
fn available(player_id: i32, budget: i32) -> [bool; 2] {
    if bandori_std::ctx::skill_blocked(player_id, "") {
        return [false, false];
    }
    [
        budget >= 2,
        state::get(player_id, USED) == 0 && crate::cover_crystals(player_id) >= 2,
    ]
}

/// Combined gate: admit whenever either press effect is available.
fn cant_play(player_id: i32) -> Option<Msg> {
    if bandori_std::ctx::skill_blocked(player_id, "") {
        return Some(Msg::new(key!("skill_blocked")));
    }
    // 规则书（`PPP:Returns` [持续]（3））: 「使用因此卡获得的乐队技能卡的[主动]效果时需要使用1个[星星贴纸]」 -- the tax is the entry's declared cost, charged by the
    // host after this gate (a short player gets `err.cost_short` there). Budget
    // it out here too so the sticker option is not offered when the tax would
    // eat it.
    let tax = crate::copy_sticker_cost(player_id);
    let budget = ctx::held_count(player_id, STICKER) - tax;
    let avail = available(player_id, budget);
    if avail[0] || avail[1] {
        return None;
    }
    // Neither: name the closest reason.
    if budget < 2 && crate::cover_crystals(player_id) < 2 {
        return Some(Msg::new(key!("poppin_no_sticker")));
    }
    if state::get(player_id, USED) != 0 {
        return Some(Msg::new(key!("poppin_once")));
    }
    Some(Msg::new(key!("poppin_no_crystal")))
}

/// One press = one effect. 规则书[主动]（1） chains 「随后可使用…随后可使用…」 -- two
/// independent optional actions, not one press with two modes -- so when both
/// are available the player picks which this press activates; a single
/// available option is taken without prompting. The player can press again
/// for the other.
fn press(player_id: i32) -> card_sdk::Asked {
    // The cost was already charged before the body; the budget is what is left.
    let avail = available(player_id, ctx::held_count(player_id, STICKER));
    let crystal = avail[0];
    let cash_ok = avail[1];
    if !crystal && !cash_ok {
        return Ok(());
    }
    if crystal && !cash_ok {
        return to_crystal(player_id);
    }
    if cash_ok && !crystal {
        return cash(player_id);
    }
    let k = ctx::ask_choice(
        player_id,
        &Msg::new(key!("poppin_title")),
        &Msg::new(key!("poppin_press_which")),
        &[
            Msg::new(key!("poppin_press_crystal")),
            Msg::new(key!("poppin_press_cash")),
        ],
    )?;
    if k == 0 {
        to_crystal(player_id)
    } else {
        cash(player_id)
    }
}

/// [主动]（1）「随后可使用2个星星贴纸为此卡添加1个[奇迹水晶]」.
fn to_crystal(player_id: i32) -> card_sdk::Asked {
    if ctx::held_count(player_id, STICKER) < 2 {
        return Ok(());
    }
    ctx::add_held_by_name(player_id, STICKER, -2, i32::MAX)?;
    ctx::add_crystals(1, i32::MAX)?;
    ctx::log(player_id, &Msg::new(key!("poppin_crystal")));
    Ok(())
}

/// [主动]（1）「随后可使用此卡的2个[奇迹水晶]抽1张卡或[获得]2000资金（…为1回合1次）」.
fn cash(player_id: i32) -> card_sdk::Asked {
    if state::get(player_id, USED) != 0 {
        return Ok(());
    }
    // 规则书: 「每当乐队技能需要移除[奇迹水晶]时，可移除此卡上的一个[奇迹水晶]代替」
    // -- 「此卡」 is the placed `Sumimi:#L11`, drained first.
    crate::spend_crystals(player_id, 2)?;
    state::set(player_id, USED, 1);
    if ctx::ask_yes(
        player_id,
        &Msg::new(key!("poppin_title")),
        &Msg::new(key!("poppin_which")),
    )? {
        ctx::draw(player_id, 1)?;
    } else {
        ctx::gain(player_id, 2000, &Msg::new(key!("poppin_cash")))?;
    }
    Ok(())
}

// [自动]（3）「所有Poppin' Party角色视为同时拥有"星之鼓动山丘"，可正常抵押"星之鼓动
// 山丘"」 and 「"星之鼓动山丘"不可被抵押双倍支付购买，只有全部Poppin' Party角色
// 破产后才可被正常购买」 -- shared ownership of one tile across every band member,
// with a mortgage each and a purchase lock.
//
// The co-ownership is engine state (`st.co_owners` / `st.co_mortgaged`, the
// `ctx::add_co_owner` / `ctx::owns_tile` / `ctx::mortgaged_for` verbs): the
// deed keeps a primary row for display and the ordinary rent path, and every
// holder reads as an owner for settle / build / mortgage eligibility. The
// tile body (`rules/tiles/src/property.rs`) makes those reads; this file
// grants the row at game start, splits the rent to the un-mortgaged holders
// and holds the buy lock.
// [自动]（3）「"星之鼓动山丘"不可被抵押双倍支付购买，只有全部Poppin' Party角色破产后
// 才可被正常购买」 -- a `buyBefore` lock: while any band member is still in the
// game the hill cannot change hands at all, which covers both the double-pay path
// and an ordinary buy.

/// Roster band row for this band skill (ABI v63).
pub const BAND: bandori_std::roster::GroupDef =
bandori_std::roster::GroupDef::new(r#"Poppin' Party"#)
    .short_name(r#"PPP"#)
    .color(r#"#FF3377"#)
    .skill(r#"星之鼓动"#)
    .text(r#"[资源]：
（1）[星星贴纸]：初始0。
（2）[奇迹水晶]：初始0。
[自动]：
（1）自己[经过]1、16、31或46号格子时：获得1个[星星贴纸]。
（2）自己无法获取[CiRCLE奖励]。
（3）游戏开始时，所有Poppin' Party角色视为同时拥有“星之鼓动山丘”，并适用以下规则：
- Poppin' Party角色可正常抵押“星之鼓动山丘”；
- 非Poppin' Party角色对“星之鼓动山丘”的[结算]改为[分摊][支付]所有未抵押“星之鼓动山丘”的Poppin' Party角色；
- “星之鼓动山丘”不可通过抵押后的双倍[支付]购买，只有全部Poppin' Party角色[破产]后才可被正常购买。
（4）自己不能通过[主要移动]的[结算]盖房。
[主动]：
（1）自己[经过]1、16、31或46号格子，可依次进行以下操作：
1. 使用2个[星星贴纸]，为此卡添加1个[奇迹水晶]；
2. 使用此卡的2个[奇迹水晶]，选择自己[抽卡]1张或[获得]2000资金。此步骤每回合限1次。
上述两个步骤均可选择不执行。"#)
    .logo(r#"001"#);

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn at_turn_start_kani(player_id: i32) -> card_sdk::Asked {
    at_turn_start(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_pass_kani(player_id: i32) -> card_sdk::Asked {
    on_pass(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn before_settle_kani(player_id: i32) -> card_sdk::Asked {
    before_settle(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn press_kani(player_id: i32) -> card_sdk::Asked {
    press(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn lock_hill_kani(player_id: i32, v: card_sdk::GateValue) -> card_sdk::GateValue {
    lock_hill(player_id, v)
}

#[cfg(kani)]
#[inline(always)]
pub fn grant_ownership_kani(player_id: i32) -> card_sdk::Asked {
    grant_ownership(player_id)
}
