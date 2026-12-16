//! `skill:都筑诗船:尽力了吗`（CiRCLE）
//!
//! 规则书（skill sheet, 都筑诗船）:
//! > [资源]：
//! > （1）[火罐]：初始1，上限2。
//! > [自动]：
//! > （1）自己每次[经过]CiRCLE时：获得1个[火罐]。
//! > （2）游戏开始时：自己获得“Space”格子。
//! > [主动]：
//! > （1）自己的运营阶段：可使用1个[火罐]，使自己与1名其他玩家获得一层[尽力了吗]状态。
//! > [尽力了吗]状态：
//! > 1.下一次用于确定移动步数的[投掷]减少[投掷]1d6的结果。若该次确定移动步数的[投掷]结果不大于0，则视为在原地进行1次[结算]。进行确定移动步数的[投掷]后减少一层该状态并获得一层[尽力了]状态和1层[SPACE的考验]状态。
//! > [尽力了]状态：
//! > 1.下一次用于确定移动步数的[投掷]增加[投掷]1d6的结果。进行确定移动步数的[投掷]后减少一层该状态并获得1层[SPACE的考验]状态。
//! > [SPACE的考验]状态：
//! > 1. [结算]流程中，除购买地契外，[支付]或[消耗]的资金减半；
//! > 2. 若使用者以外的拥有该状态的玩家在进行确定移动步数的[投掷]后的[结算]中加盖房屋，使用者[获得]等于该层房屋原本造价的资金。
//! > 3. [结算后]减少1层。
//!
//! [主动]（1） pairs two players with two opposite dice -- the first roll gets
//! `-1d6`, the second `+1d6` -- and the whole spell carries a pay bend and a
//! build kickback. The pairing is a value (「自己与1名其他玩家」) and the two
//! rolls are a countdown, both of which the keyed state holds.

use bandori_std::ctx::{self, state};
use card_sdk::abi::Dice;
use card_sdk::{key, Action, CardDef, Filter, Msg, On, PlanValue};

/// The paired player, or -1.
const PARTNER: &str = "skill.tukushiTry.partner";
/// Rolls left on the pair (starts at 2).
const LEFT: &str = "skill.tukushiTry.left";
/// [SPACE的考验]「[结算]流程中…」 -- the pay bend / build kickback latch.
const SPELL: &str = "skill.tukushiTry.spell";
/// The roll whose charge was spent; the settled arm floors only that one.
const FLOOR: &str = "skill.tukushiTry.floor";

pub const SHIFUNE: CardDef = CardDef::new(
    "skill:都筑诗船:尽力了吗",
    &[
        On::Play("", Some(can_use), use_skill),
        On::Action(Action::TurnStartBefore("card.placed", None, at_start)),
        On::Action(Action::DeckAtGameStart("card.placed", None, at_start)),
        On::Action(Action::Pass("card.placed && (actor == owner && tile_is(tile.id, \"circle\"))", None, on_pass)),
        // [尽力了吗]/[尽力了]状态的-1d6/+1d6 -- the die is a term of the
        // movement roll itself (plan `extra`), not a rider applied after the
        // fact: a re-roll of that roll (`Mor:蝴蝶飞舞的星月夜`) throws it again.
        On::Filter(Filter::DiceRollPlan(
            "card.placed && (slot('skill.tukushiTry.left') > 0 && slot('skill.tukushiTry.spell') > 0 && (actor == owner || actor == slot('skill.tukushiTry.partner')))",
            None,
            on_plan,
        )),
        On::Action(Action::DiceRollAfter("card.placed", Some(paired), on_roll)),
        // The floor [尽力了吗]「若该次确定移动步数的[投掷]结果不大于0…」 must also cover a re-cast
        // (which never raises After) and must decide on the face the player
        // actually kept, so it runs at `diceRollSettled` -- once per
        // transaction, after the pick.
        On::Action(Action::DiceRollSettled("card.placed", Some(is_floored_roll), on_result)),
        On::Filter(Filter::PaySplitMul("card.placed", Some(paired), on_pay)),
        On::Action(Action::HouseAdded("card.placed", Some(partner), on_built)),
    ],
)
.rule()
// [资源]（1）「[火罐]：初始1，上限2」
.props(&[
    (bandori_std::fire::FIRE_INITIAL, 1),
    (bandori_std::fire::FIRE_CAP, 2),
]);

/// Either half of the pair is under the spell.
fn paired(player_id: i32) -> bool {
    let p = state::get(player_id, PARTNER);
    state::get(player_id, SPELL) > 0
        && (ctx::trigger::player_id() == player_id || ctx::trigger::player_id() == p)
}

/// [SPACE的考验]（2）「若使用者以外的拥有该状态的玩家…加盖房屋」 -- the *partner* built.
fn partner(player_id: i32) -> bool {
    state::get(player_id, SPELL) > 0 && ctx::trigger::player_id() == state::get(player_id, PARTNER)
}

/// [资源]（1）「初始1，上限2」 + [自动]（2）「游戏开始时：自己获得“Space”格子」.
fn at_start(player_id: i32) -> card_sdk::Asked {
    crate::fire_pot(player_id);
    let t = ctx::tile_named("Space");
    if t >= 0 && ctx::tile_owner(t) < 0 {
        ctx::set_owner(t, player_id);
        ctx::log(player_id, &Msg::new(key!("shifune_space")).tile("tile", t));
    }
    Ok(())
}

/// [自动]（1）「自己每次[经过]CiRCLE时：获得1个[火罐]」.
fn on_pass(player_id: i32) -> card_sdk::Asked {
    bandori_std::fire::gain(player_id, 1, &Msg::new(key!("shifune_gain")))?;
    Ok(())
}

/// [主动]（1）「自己的运营阶段：可使用1个[火罐]」.
fn can_use(player_id: i32) -> Option<Msg> {
    if bandori_std::ctx::skill_blocked(player_id, "") {
        return Some(Msg::new(key!("skill_blocked")));
    }
    if bandori_std::fire::get(player_id) < 1 {
        return Some(Msg::new(key!("shifune_no_fire")));
    }
    None
}

/// [主动]（1）「使自己与1名其他玩家获得一层[尽力了吗]状态」.
fn use_skill(player_id: i32) -> card_sdk::Asked {
    let others: alloc::vec::Vec<i32> = (0..ctx::player_count())
        .filter(|&p| p != player_id && !ctx::player_out(p))
        .collect();
    if others.is_empty() {
        return Ok(());
    }
    let pick = ctx::ask_choice(
        player_id,
        &Msg::new(key!("shifune_title")),
        &Msg::new(key!("shifune_ask")),
        &others
            .iter()
            .map(|&p| Msg::new(key!("shifune_option")).player_id("who", p))
            .collect::<alloc::vec::Vec<_>>(),
    )?;
    let Some(&who) = others.get(pick) else {
        return Ok(());
    };
    if !bandori_std::fire::spend_skill(player_id, 1, &Msg::new(key!("shifune_spend")))? {
        return Ok(());
    }
    state::set(player_id, PARTNER, who);
    state::set(player_id, LEFT, 2);
    state::set(player_id, SPELL, 1);
    state::set_expires(player_id, SPELL, bandori_std::ctx::state::TURN_END);
    ctx::log(
        player_id,
        &Msg::new(key!("shifune_paired")).player_id("who", who),
    );
    Ok(())
}

/// [尽力了吗]/[尽力了]状态的-1d6/+1d6 -- the first of the pair cuts, the second boosts. The die
/// joins the plan so it is part of the roll, and of any re-roll of that roll.
fn on_plan(player_id: i32, mut v: PlanValue) -> PlanValue {
    let d = if state::get(player_id, LEFT) == 2 {
        -1
    } else {
        1
    };
    v.extra = Some(Dice { count: d, sides: 6 });
    v
}

/// [主动]（1）及[尽力了吗]/[尽力了]状态 -- the face already carries the
/// plan's d6; this arm only spends the charge and pins the floor to this roll.
fn on_roll(player_id: i32) -> card_sdk::Asked {
    let left = state::get(player_id, LEFT);
    if left <= 0 {
        return Ok(());
    }
    state::set(player_id, LEFT, left - 1);
    state::set(player_id, FLOOR, ctx::trigger::roll_id());
    Ok(())
}

/// Is this the roll whose charge was spent (set by [`on_roll`])?
fn is_floored_roll(player_id: i32) -> bool {
    let id = ctx::trigger::roll_id();
    id >= 0 && id == state::get(player_id, FLOOR)
}

/// [尽力了吗]「若该次确定移动步数的[投掷]结果不大于0，则视为在原地进行1次[结算]」 -- on the face that
/// settles.
fn on_result(player_id: i32) -> card_sdk::Asked {
    let after = ctx::trigger::move_roll().unwrap_or(ctx::trigger::value());
    if after <= 0 {
        // [尽力了吗]「若该次确定移动步数的[投掷]结果不大于0，则视为在原地进行1次[结算]」
        ctx::trigger::set_move_roll(0);
        let at = ctx::player_pos(ctx::trigger::player_id());
        if at >= 0 {
            ctx::settle_tile_at(ctx::trigger::player_id(), at, true);
        }
        ctx::log(player_id, &Msg::new(key!("shifune_zero")));
    }
    Ok(())
}

/// [SPACE的考验]（1）「[结算]流程中，除购买地契外，[支付]或[消耗]的资金减半」.
fn on_pay(player_id: i32, value: i32) -> i32 {
    if value <= 0 {
        return value;
    }
    // 「除购买地契外」 -- a buy is not bent.
    if ctx::slot(player_id, "skill.tukushiTry.isBuy") != 0 {
        return value;
    }
    (value + 1) / 2
}

/// [SPACE的考验]（2）「若使用者以外的拥有该状态的玩家在进行确定移动步数的[投掷]后的[结算]中加盖房屋，
/// 使用者[获得]等于该层房屋原本造价的资金」.
fn on_built(player_id: i32) -> card_sdk::Asked {
    let tile = ctx::trigger::tile();
    let cost = ctx::build_cost(tile);
    if cost > 0 {
        ctx::gain(
            player_id,
            cost,
            &Msg::new(key!("shifune_kickback")).i("n", cost as i64),
        )?;
    }
    Ok(())
}

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn use_skill_kani(player_id: i32) -> card_sdk::Asked {
    use_skill(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn at_start_kani(player_id: i32) -> card_sdk::Asked {
    at_start(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_pass_kani(player_id: i32) -> card_sdk::Asked {
    on_pass(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_plan_kani(player_id: i32, v: card_sdk::PlanValue) -> card_sdk::PlanValue {
    on_plan(player_id, v)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_roll_kani(player_id: i32) -> card_sdk::Asked {
    on_roll(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_result_kani(player_id: i32) -> card_sdk::Asked {
    on_result(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_pay_kani(player_id: i32, value: i32) -> i32 {
    on_pay(player_id, value)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_built_kani(player_id: i32) -> card_sdk::Asked {
    on_built(player_id)
}
