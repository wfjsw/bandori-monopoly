//! `skill:宇田川巴:豚骨酱油拉面大姐`
//!
//! 规则书（skill sheet, 宇田川巴）:
//! > [资源]：
//! > （1）[火罐]：初始1，上限1。
//! > [自动]：
//! > （1）自己每四回合没有使用Afterglow角色的[主动]（1）技能时：获得1个[火罐]。
//! > [主动]：
//! > （1）自己的移动阶段开始前，若自己不位于“银河拉面馆”：可使用1个[火罐]，依次进行以下操作：
//! > 1. 使此次移动的起点向[绝对距离]“银河拉面馆”更近的方向移动10格。
//! > 2. 若上述操作使起点向前移动并超过“银河拉面馆”，自己补充1个[火罐]。
//! > （2）自己位于“银河拉面馆”时：可选择[停留]1回合，并获得一个[巴]状态。
//! > [巴]状态：无法使用[主动]（2）效果，经过CiRCLE时移除。
//!
//! [自动]（1） is the shared Afterglow rest counter (see [`super::ran`]).
//!
//! [主动]（1） 「使此次移动的起点…移动10格」 is `plan::set_start`, and 「向[绝对距离]
//! “银河拉面馆”更近的方向」 is whichever of the two directions shortens the
//! absolute distance to the named tile. 「超过」 is the start stepping past it
//! -- which the direction check makes impossible on the approach side, so the
//! pot refund fires on the wrap-around overshoot.

use bandori_std::ctx::{self, plan, state};
use card_sdk::{key, Action, CardDef, Msg, On};

use super::ran::REST_TURNS;

/// [巴]状态 -- latched per lap, cleared when the player passes CiRCLE.
const USED: &str = "skill.tomoeRamen.used";

fn shop() -> i32 {
    ctx::tile_named("银河拉面馆")
}

pub const TOMOE: CardDef = CardDef::new(
    "skill:宇田川巴:豚骨酱油拉面大姐",
    &[
        On::Play("", Some(can_use), use_skill).label("[主动]（1）"),
        On::Action(Action::TurnStartBefore("card.placed", None, declare_cap)).silent(),
        On::Action(Action::DeckAtGameStart("card.placed", None, declare_cap)).silent(),
        On::Action(Action::TurnEnd("card.placed", Some(afterglow), tick)),
        // [巴]状态 -- 「经过CiRCLE时移除」 the latch: a lap (the
        // owner's pass over the start square) re-arms the press.
        On::Action(Action::Pass(
            "card.placed && (actor == owner && tile_is(tile.id, \"circle\"))",
            None,
            clear_used,
        ))
        .silent(),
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

/// [巴]状态 -- 「经过CiRCLE时移除」 clears the latch.
pub fn clear_used(player_id: i32) -> card_sdk::Asked {
    state::set(player_id, USED, 0);
    Ok(())
}

/// [自动]（1）「自己每四回合没有使用Afterglow角色的[主动]（1）技能时：获得1个[火罐]」.
fn tick(player_id: i32) -> card_sdk::Asked {
    super::ran::rest_tick(player_id)
}

/// [主动]（1） 「可使用1个[火罐]」 + [主动]（2） 「可选择[停留]1回合，并获得一个[巴]状态」
/// + [巴]状态 「无法使用[主动]（2）效果，经过CiRCLE时移除」.
fn can_use(player_id: i32) -> Option<Msg> {
    if bandori_std::ctx::skill_blocked(player_id, "") {
        return Some(Msg::new(key!("skill_blocked")));
    }
    if ctx::tile_at(ctx::player_pos(player_id)) == shop() {
        return Some(Msg::new(key!("tomoe_at_shop")));
    }
    if state::get(player_id, USED) != 0 {
        return Some(Msg::new(key!("tomoe_used_lap")));
    }
    if bandori_std::fire::get(player_id) < 1 {
        return Some(Msg::new(key!("tomoe_no_fire")));
    }
    None
}

/// [主动]（1）「使此次移动的起点向[绝对距离]“银河拉面馆”更近的方向移动10格」.
fn use_skill(player_id: i32) -> card_sdk::Asked {
    let shop = shop();
    if shop < 0 {
        return Ok(());
    }
    let shop_position = ctx::position_of_tile(shop);
    let here = ctx::player_pos(player_id);
    if ctx::tile_at(here) == shop {
        return Ok(());
    }
    // 「向绝对距离…更近的方向」 -- whichever way shortens `dist`.
    let fwd = ctx::tile_steps_ahead(player_id, 10);
    let back = ctx::tile_steps_ahead(player_id, -10);
    let toward = if ctx::dist(fwd, shop_position) <= ctx::dist(back, shop_position) {
        fwd
    } else {
        back
    };
    if !bandori_std::fire::spend_skill(player_id, 1, &Msg::new(key!("tomoe_spend")))? {
        return Ok(());
    }
    // [巴]状态 -- armed until the owner's next CiRCLE pass.
    state::set(player_id, USED, 1);
    state::set(player_id, REST_TURNS, 0);
    plan::set_start(toward, "豚骨酱油拉面大姐");
    // 「若你因此效果导致起点向前移动并超过了"银河拉面馆"，你补充一个火罐」 --
    // the overshoot is the start landing strictly past the shop on the approach
    // side, which the direction pick makes a wrap. Refund when it wrapped past.
    let before = ctx::dist(here, shop_position);
    let after = ctx::dist(toward, shop_position);
    if after > before {
        bandori_std::fire::gain(player_id, 1, &Msg::new(key!("tomoe_refund")))?;
    }
    ctx::log(
        player_id,
        &Msg::new(key!("tomoe_moved")).tile("tile", ctx::tile_at(toward)),
    );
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
