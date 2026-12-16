//! `skill:上原绯玛丽:大家一起迈出新的一步`
//!
//! 规则书（skill sheet, 上原绯玛丽）:
//! > [资源]：
//! > （1）[火罐]：初始1，上限1。
//! > [自动]：
//! > （1）自己每四回合没有使用Afterglow角色的[主动]（1）技能时：获得1个[火罐]。
//! > [主动]：
//! > （1）自己的移动阶段前：可使用1个[火罐]，选择此次移动仅在格子序号为单数的格子上进行，或仅在格子序号为双数的格子上进行。
//!
//! [自动]（1） is the shared Afterglow rest counter (see [`super::ran`]).
//!
//! [主动]（1） 「仅在格子序号为单数的格子上进行，或仅在格子序号为双数的格子上进行」
//! is the move plan's parity filter: the walk lands only on odd- or even-numbered
//! tiles. `plan::set_parity` is that field.

use bandori_std::ctx::{self, plan, state};
use card_sdk::{key, Action, CardDef, Msg, On};

use super::ran::REST_TURNS;

pub const HIMARI: CardDef = CardDef::new(
    "skill:上原绯玛丽:大家一起迈出新的一步",
    &[
        On::Play("", Some(can_use), use_skill).label("[主动]（1）"),
        On::Action(Action::TurnStartBefore("card.placed", None, declare_cap)).silent(),
        On::Action(Action::DeckAtGameStart("card.placed", None, declare_cap)).silent(),
        On::Action(Action::TurnEnd("card.placed", Some(afterglow), tick)),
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
    super::ran::rest_tick(player_id)
}

fn can_use(player_id: i32) -> Option<Msg> {
    if bandori_std::ctx::skill_blocked(player_id, "") {
        return Some(Msg::new(key!("skill_blocked")));
    }
    if bandori_std::fire::get(player_id) < 1 {
        return Some(Msg::new(key!("himari_no_fire")));
    }
    None
}

/// [主动]（1）「选择此次移动仅在格子序号为单数的格子上进行，或仅在格子序号为双数的格子上进行」.
fn use_skill(player_id: i32) -> card_sdk::Asked {
    let odd = ctx::ask_choice(
        player_id,
        &Msg::new(key!("himari_title")),
        &Msg::new(key!("himari_ask")),
        &[Msg::new(key!("himari_odd")), Msg::new(key!("himari_even"))],
    )?;
    if !bandori_std::fire::spend_skill(player_id, 1, &Msg::new(key!("himari_spend")))? {
        return Ok(());
    }
    state::set(player_id, REST_TURNS, 0);
    // 1 = odd, 2 = even (the plan's parity field).
    plan::set_parity(if odd == 1 { 1 } else { 2 });
    ctx::log(player_id, &Msg::new(key!("himari_set")));
    Ok(())
}

//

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
