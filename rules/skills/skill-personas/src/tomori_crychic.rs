//! `skill:高松灯（CRYCHIC）:跌跌撞撞...`
//!
//! 规则书（skill sheet, 高松灯（CRYCHIC））:
//! > [资源]：
//! > （1）[火罐]：初始1，上限1。
//! > [自动]：
//! > （1）自己每次[经过]CiRCLE时：获得1个[火罐]。
//! > （2）用于确定自己移动步数的[投掷]结果小于等于6时：立即获得1层[停留]，并在回合结束时[结算]。
//! > [主动]：
//! > （1）自己的回合内任意时刻：可使用1个[火罐]，移除自己1层[停留]。
//!
//! [主动]（1） 「自己的回合内任意时刻」 is the whole turn, not one phase -- so the press
//! is open whenever it is this player's turn, which is what the act gate already
//! checks.
//!
//! [自动]（2） has two halves on one condition: a [停留] now, and a settle at turn end.
//! The settle is the scheduled turn-end rule op.

use bandori_std::ctx::{self};
use bandori_std::state_key;
use card_sdk::{key, Action, CardDef, Msg, On};

pub const TOMORI_CRYCHIC: CardDef = CardDef::new(
    "skill:高松灯（CRYCHIC）:跌跌撞撞...",
    &[
        On::Play("", Some(can_use), use_skill),
        On::Action(Action::TurnStartBefore("card.placed", None, declare_cap)).silent(),
        On::Action(Action::DeckAtGameStart("card.placed", None, declare_cap)).silent(),
        On::Action(Action::Pass(
            "card.placed && (actor == owner && tile_is(tile.id, \"circle\"))",
            None,
            on_pass,
        )),
        On::Action(Action::DiceRollAfter(
            "card.placed && (actor == owner)",
            None,
            on_roll,
        )),
        // The body-top `player_pos < 0` early-out is the condition now: a
        // player not standing on a square has nothing to settle.
        On::Schedule("settle_now", "owner.pos >= 0", None, settle_now),
    ],
)
.rule()
// 「（初始1，上限1）」
.props(&[
    (bandori_std::fire::FIRE_INITIAL, 1),
    (bandori_std::fire::FIRE_CAP, 1),
]);

/// 「初始1，上限1」.
fn declare_cap(player_id: i32) -> card_sdk::Asked {
    crate::fire_pot(player_id);
    Ok(())
}

/// [自动]（1）「自己每次[经过]CiRCLE时：获得1个[火罐]」.
fn on_pass(player_id: i32) -> card_sdk::Asked {
    bandori_std::fire::gain(player_id, 1, &Msg::new(key!("tomori_crychic_gain")))?;
    Ok(())
}

/// [自动]（2）「用于确定自己移动步数的[投掷]结果小于等于6时：立即获得1层[停留]，并在回合结束时[结算]」.
fn on_roll(player_id: i32) -> card_sdk::Asked {
    let face = ctx::trigger::move_roll().unwrap_or(ctx::trigger::value());
    if face > 6 {
        return Ok(());
    }
    rules_status::stay::add(player_id, 1);
    // 「并在回合结束时[结算]」 -- a scheduled turn-end rule op
    // (`docs/TILES.md`), not an engine counter.
    ctx::before_turn_end(player_id, "settle_now");
    ctx::log(
        player_id,
        &Msg::new(key!("tomori_crychic_stay")).i("n", face as i64),
    );
    Ok(())
}

/// [主动]（1） 「可使用1个[火罐]，移除自己1层[停留]」.
fn can_use(player_id: i32) -> Option<Msg> {
    if bandori_std::ctx::skill_blocked(player_id, "") {
        return Some(Msg::new(key!("skill_blocked")));
    }
    if bandori_std::fire::get(player_id) < 1 {
        return Some(Msg::new(key!("tomori_crychic_no_fire")));
    }
    if ctx::state::get(player_id, state_key::STAY) < 1 {
        return Some(Msg::new(key!("tomori_crychic_no_stay")));
    }
    None
}

/// [主动]（1）「可使用1个[火罐]，移除自己1层[停留]」.
fn use_skill(player_id: i32) -> card_sdk::Asked {
    if !bandori_std::fire::spend_skill(player_id, 1, &Msg::new(key!("tomori_crychic_spend")))? {
        return Ok(());
    }
    ctx::state::add(player_id, state_key::STAY, -1);
    ctx::log(player_id, &Msg::new(key!("tomori_crychic_cleared")));
    Ok(())
}

/// Standing on a square is the entry's condition (`owner.pos >= 0`).
fn settle_now(player_id: i32) -> card_sdk::Asked {
    let at = ctx::player_pos(player_id);
    ctx::settle_tile_at(player_id, at, false);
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
pub fn on_pass_kani(player_id: i32) -> card_sdk::Asked {
    on_pass(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_roll_kani(player_id: i32) -> card_sdk::Asked {
    on_roll(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn settle_now_kani(player_id: i32) -> card_sdk::Asked {
    settle_now(player_id)
}
