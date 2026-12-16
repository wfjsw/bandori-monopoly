//! `skill:羽泽鸫:伟大的平凡`
//!
//! 规则书（skill sheet, 羽泽鸫）:
//! > [资源]：
//! > （1）[火罐]：初始1，上限1。
//! > [自动]：
//! > （1）自己每四回合没有使用Afterglow角色的[主动]（1）技能时：获得1个[火罐]。
//! > [主动]：
//! > （1）自己进行[主要移动]时：可使用1个[火罐]，使本次移动反向。若如此做，在自己的下回合开始时进行1次双倍[投掷]的移动。
//! > 因该技能的效果反向移动[经过]CiRCLE时，不获得[CiRCLE奖励]。
//!
//! [自动]（1） is the shared Afterglow rest counter (see [`super::ran`]).
//!
//! [主动]（1） has a present half and a deferred half. The present half is the reverse;
//! the deferred half -- 「在自己的下回合开始时进行1次双倍[投掷]的移动」 -- is a
//! *queued* move that runs at the next turn start. A deferred movement is a value
//! the keyed state can hold (「one extra move at turn start」) and the engine reads;
//! see the TODO below for the piece that is not expressible yet. The separate
//! CiRCLE sentence suppresses the reward only when moving backward by this skill.

use bandori_std::ctx::{self, plan, state};
use card_sdk::abi::Dice;
use card_sdk::{key, Action, CardDef, Filter, Msg, On, PlanValue};

use super::ran::REST_TURNS;

/// 「在自己的下回合开始时进行1次双倍[投掷]的移动」 is armed here.
const OWED: &str = "skill.tsugumiPlain.owed";

pub const TSUGUMI: CardDef = CardDef::new(
    "skill:羽泽鸫:伟大的平凡",
    &[
        On::Play("", Some(can_use), use_skill).label("[主动]（1）"),
        On::Action(Action::TurnStartBefore("card.placed", None, declare_cap)).silent(),
        On::Action(Action::DeckAtGameStart("card.placed", None, declare_cap)).silent(),
        On::Action(Action::TurnEnd("card.placed", Some(afterglow), tick)),
        // Pure plan reshape; the one-shot latch / CiRCLE-veto arming ride
        // DiceRollAfter (the next event after the plan, before the walk).
        On::Filter(Filter::DiceRollPlan(
            "card.placed && (actor == owner && slot('skill.tsugumiPlain.owed') != 0)",
            None,
            on_plan,
        )),
        On::Action(Action::DiceRollAfter(
            "card.placed && (actor == owner && slot('skill.tsugumiPlain.owed') != 0)",
            None,
            on_plan_after,
        )),
    ],
)
.rule()
// 「（初始1，上限1）」
.props(&[
    (bandori_std::fire::FIRE_INITIAL, 1),
    (bandori_std::fire::FIRE_CAP, 1),
]);

fn afterglow(player_id: i32) -> bool {
    ctx::trigger::player_id() == player_id && ctx::in_group(player_id, "Afterglow")
}

/// 「初始1，上限1」.
fn declare_cap(player_id: i32) -> card_sdk::Asked {
    crate::fire_pot(player_id);
    Ok(())
}

/// [自动]（1）「自己每四回合没有使用Afterglow角色的[主动]（1）技能时：获得1个[火罐]」.
fn tick(player_id: i32) -> card_sdk::Asked {
    // The owed move's 「不获得CiRCLE奖励」 clause ends with the turn (the
    // reward step consumes the prop if the move did pass CiRCLE).
    ctx::set_prop(card_sdk::abi::prop::NO_REWARD, 0);
    super::ran::rest_tick(player_id)
}

/// 「当你进行主要移动时」 -- the (2) press is offered while the move is being
/// planned. Pure: the dice/plan reshape only.
fn on_plan(_player_id: i32, mut v: PlanValue) -> PlanValue {
    // 「在自己的下回合开始时进行1次双倍[投掷]的移动。因该技能的效果反向移动[经过]CiRCLE时，不获得[CiRCLE奖励]」 --
    // the owed move's own shape.
    v.base = Some(Dice {
        count: 2,
        sides: 20,
    });
    v.reverse = Some(true);
    v
}

/// One-shot consume + CiRCLE-veto arming, on the roll the plan just built
/// (before the walk passes CiRCLE). `tick` disarms the veto at the turn end.
fn on_plan_after(player_id: i32) -> card_sdk::Asked {
    state::set(player_id, OWED, 0);
    ctx::set_prop(card_sdk::abi::prop::NO_REWARD, 1);
    // TODO(规则书): the historical `ctx::at_turn_end` here was a silent no-op
    // (this card declares no `On::Schedule` entry). Deleted rather than given
    // an entry -- behaviour is identical. The real disarm is `tick`.
    ctx::log(player_id, &Msg::new(key!("tsugumi_owed")));
    Ok(())
}

fn can_use(player_id: i32) -> Option<Msg> {
    if bandori_std::ctx::skill_blocked(player_id, "") {
        return Some(Msg::new(key!("skill_blocked")));
    }
    if bandori_std::fire::get(player_id) < 1 {
        return Some(Msg::new(key!("tsugumi_no_fire")));
    }
    None
}

/// [主动]（1）「使本次移动反向」 + arm the deferred half.
fn use_skill(player_id: i32) -> card_sdk::Asked {
    if !bandori_std::fire::spend_skill(player_id, 1, &Msg::new(key!("tsugumi_spend")))? {
        return Ok(());
    }
    state::set(player_id, REST_TURNS, 0);
    plan::set_reverse(true);
    // 「自己的下回合开始时进行1次双倍[投掷]的移动」 -- armed for the next
    // `DiceRollPlan` of this player's own turn.
    state::set(player_id, OWED, 1);
    ctx::log(player_id, &Msg::new(key!("tsugumi_reverse")));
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
pub fn declare_cap_kani(player_id: i32) -> card_sdk::Asked {
    declare_cap(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn tick_kani(player_id: i32) -> card_sdk::Asked {
    tick(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_plan_kani(player_id: i32, v: card_sdk::PlanValue) -> card_sdk::PlanValue {
    on_plan(player_id, v)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_plan_after_kani(player_id: i32) -> card_sdk::Asked {
    on_plan_after(player_id)
}
