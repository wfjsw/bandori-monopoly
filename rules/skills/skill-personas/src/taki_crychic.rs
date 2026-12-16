//! `skill:椎名立希（CRYCHIC）:克服劣等感`
//!
//! 规则书（skill sheet, 椎名立希（CRYCHIC））:
//! > [主动]：
//! > （1）用于确定自己移动步数的[投掷]结果，严格小于其他玩家中上一次用于确定移动步数的[投掷]结果，
//! > 且那次结果不大于20、自己本回合未使用技能时，获得一层[劣等感]状态
//! > [劣等感]状态：在进行确定自己移动步数的[投掷]后可重新[投掷]1次，并使用第二次的结果，然后移除该状态。
//!
//! Three latches carry it:
//!
//! - 「其他玩家中上一次用于确定移动步数的[投掷]结果」 is the last move-roll anyone else
//!   made. The `rollAfter` hook sees every player's roll, so this player's state
//!   holds the last one that was not theirs.
//! - 「自己本回合未使用技能」 is a per-turn flag the `skillUsed` trigger sets.
//! - [主动]（1） arms the [劣等感] state for the next turn; the offer fires at this
//!   player's own `rollAfter`, which is before the walk runs, and the choice is
//!   `trigger::set_move_roll` between the two totals.

use bandori_std::ctx::{self, state};
use card_sdk::{key, Action, CardDef, Msg, On};

/// 「其他玩家中上一次用于确定移动步数的[投掷]结果」.
const LAST_OTHER: &str = "skill.takiCrychic.lastOther";
/// Set when the comparison lands; consumed at the next turn start.
const ARMED: &str = "skill.takiCrychic.armed";
/// 「自己本回合未使用技能」.
const USED: &str = "skill.takiCrychic.used";

pub const TAKI_CRYCHIC: CardDef = CardDef::new(
    "skill:椎名立希（CRYCHIC）:克服劣等感",
    &[
        On::Action(Action::TurnStartBefore(
            "card.placed && (actor == owner && slot('skill.takiCrychic.armed') == 0)",
            None,
            at_turn_start,
        ))
        .silent(),
        On::Action(Action::DiceRollAfter("card.placed", None, on_roll)),
        On::Action(Action::CardUsed(
            "card.placed && (actor == owner)",
            None,
            on_skill_used,
        ))
        .silent(),
    ],
)
.rule();

fn at_turn_start(player_id: i32) -> card_sdk::Asked {
    state::set(player_id, USED, 0);
    // [主动]（1）'s [劣等感] state -- the arm from last turn becomes this
    // turn's offer.
    if state::get(player_id, ARMED) != 0 {
        state::set(player_id, ARMED, 0);
        state::set(player_id, "skill.takiCrychic.reroll", 1);
    }
    Ok(())
}

fn on_skill_used(player_id: i32) -> card_sdk::Asked {
    state::set(player_id, USED, 1);
    Ok(())
}

fn on_roll(player_id: i32) -> card_sdk::Asked {
    let roller = ctx::trigger::player_id();
    let roll = ctx::trigger::move_roll().unwrap_or(0);
    if roller != player_id {
        // 「其他玩家中上一次用于确定移动步数的[投掷]结果」 -- just remember it.
        state::set(player_id, LAST_OTHER, roll);
        return Ok(());
    }
    // The offer for *this* turn's move, before the walk runs.
    if state::get(player_id, "skill.takiCrychic.reroll") != 0 {
        state::set(player_id, "skill.takiCrychic.reroll", 0);
        offer_reroll(player_id, roll)?;
        return Ok(());
    }
    // 「严格小于…且那次结果不大于20」
    let other = state::get(player_id, LAST_OTHER);
    if other <= 0 || other > 20 {
        return Ok(());
    }
    if roll >= other {
        return Ok(());
    }
    // 「自己本回合未使用技能」
    if state::get(player_id, USED) != 0 {
        return Ok(());
    }
    state::set(player_id, ARMED, 1);
    ctx::log(
        player_id,
        &Msg::new(key!("taki_crychic_armed")).i("n", other as i64),
    );
    Ok(())
}

/// 「[劣等感]状态：…可重新[投掷]1次，并使用第二次的结果，然后移除该状态」.
fn offer_reroll(player_id: i32, first: i32) -> card_sdk::Asked {
    if !ctx::ask_yes(
        player_id,
        &Msg::new(key!("taki_crychic_title")),
        &Msg::new(key!("taki_crychic_ask")).i("n", first as i64),
    )? {
        return Ok(());
    }
    // Re-roll the same shape the move rolled, and let the player pick.
    let second = ctx::do_move_roll(player_id)?;
    let keep = ctx::ask_yes(
        player_id,
        &Msg::new(key!("taki_crychic_title")),
        &Msg::new(key!("taki_crychic_pick"))
            .i("a", first as i64)
            .i("b", second as i64),
    )?;
    let chosen = if keep { first } else { second };
    ctx::trigger::set_move_roll(chosen);
    ctx::log(
        player_id,
        &Msg::new(key!("taki_crychic_kept")).i("n", chosen as i64),
    );
    Ok(())
}

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn at_turn_start_kani(player_id: i32) -> card_sdk::Asked {
    at_turn_start(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_roll_kani(player_id: i32) -> card_sdk::Asked {
    on_roll(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_skill_used_kani(player_id: i32) -> card_sdk::Asked {
    on_skill_used(player_id)
}
