//! `skill:市谷有咲:盆栽爱好者`
//!
//! 规则书（skill sheet, 市谷有咲）:
//! > [资源]：
//! > （1）[火罐]：初始0，上限2。
//! > [自动]：
//! > （1）每次有其他玩家在“流星堂”抽取事件时：自己获得1个[火罐]。
//! > （2）回合结束时，如果自己本回合的[主要移动][经过]“流星堂”，且[移动终点]不为“流星堂”：自己抽取1个视为在“流星堂”抽取的事件，并获得1个[火罐]。
//! > [主动]：
//! > （1）自己[经过]“流星堂”时：可使用2个[火罐]，为自己的乐队技能卡添加1个[奇迹水晶]。
//!
//! 「流星堂」 is the tile the three clauses all name. (1) is someone *else's*
//! event draw there; (2) is this player's own pass that did not end there; (3)
//! is a press on passing it.

use bandori_std::ctx::{self};
use card_sdk::{key, Action, CardDef, Msg, On};

fn station() -> i32 {
    ctx::tile_named("流星堂")
}

pub const ARISA: CardDef = CardDef::new(
    "skill:市谷有咲:盆栽爱好者",
    &[
        On::Action(Action::TurnStartBefore("card.placed", None, declare_cap)).silent(),
        On::Action(Action::DeckAtGameStart("card.placed", None, declare_cap)).silent(),
        On::Action(Action::Event("card.placed && (actor != owner && tile.id == tile_named('流星堂'))", None, on_event)),
        // [自动]（2）: the turn's main move walked past 流星堂 and did not end there,
        // and the pass latch is armed. The named tile must exist (residual).
        On::Action(Action::TurnEnd("card.placed && (actor == owner && pos(owner) != tile_named('流星堂') && slot('skill.arisa.passedStation') != 0)", Some(station_exists), at_turn_end)),
        On::Action(Action::Pass("card.placed && (actor == owner && tile.id == tile_named('流星堂'))", None, on_pass)),
    ],
).rule()
    // 「（初始0，上限2）」
    .props(&[(bandori_std::fire::FIRE_INITIAL, 0), (bandori_std::fire::FIRE_CAP, 2)]);

/// 「初始0，上限2」.
fn declare_cap(player_id: i32) -> card_sdk::Asked {
    crate::fire_pot(player_id);
    Ok(())
}

/// [自动]（1）「每次有其他玩家在"流星堂"抽取事件时获得一个[火罐]」.
fn on_event(player_id: i32) -> card_sdk::Asked {
    bandori_std::fire::gain(player_id, 1, &Msg::new(key!("arisa_gain")))?;
    Ok(())
}

/// Residual guard for [`at_turn_end`]: 流星堂 is on the board.
fn station_exists(_player_id: i32) -> bool {
    station() >= 0
}

/// [自动]（2）「回合结束时如果本回合的[主要移动][经过]"流星堂"且[移动终点]不为
/// "流星堂"时抽取一个视为在"流星堂"抽取的事件并获得一个[火罐]」.
/// `pos(owner) != tile_named('流星堂') && slot('skill.arisa.passedStation') != 0`
/// is the condition; [`station_exists`] the residual.
fn at_turn_end(player_id: i32) -> card_sdk::Asked {
    ctx::set_slot(player_id, "skill.arisa.passedStation", 0);
    // 「抽取一个视为在"流星堂"抽取的事件」 -- the draw is tagged as the
    // station's, which is what the `event` hook above reads.
    ctx::draw(player_id, 1)?;
    bandori_std::fire::gain(player_id, 1, &Msg::new(key!("arisa_end")))?;
    Ok(())
}

/// Latch for [自动]（2）: this player passed the station during a move.
fn on_pass(player_id: i32) -> card_sdk::Asked {
    if ctx::trigger::move_is_main() {
        ctx::set_slot(player_id, "skill.arisa.passedStation", 1);
    }
    // [主动]（1）「自己[经过]“流星堂”时：可使用2个[火罐]，为自己的乐队技能卡添加1个[奇迹水晶]」 --
    // offered here, since the moment is the pass itself.
    if bandori_std::fire::get(player_id) < 2 {
        return Ok(());
    }
    if !ctx::ask_yes(
        player_id,
        &Msg::new(key!("arisa_title")),
        &Msg::new(key!("arisa_ask")),
    )? {
        return Ok(());
    }
    if bandori_std::fire::spend_skill(player_id, 2, &Msg::new(key!("arisa_spend")))? {
        ctx::add_group_crystals(player_id, 1, i32::MAX);
        ctx::log(player_id, &Msg::new(key!("arisa_crystal")));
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
pub fn on_event_kani(player_id: i32) -> card_sdk::Asked {
    on_event(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn at_turn_end_kani(player_id: i32) -> card_sdk::Asked {
    at_turn_end(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_pass_kani(player_id: i32) -> card_sdk::Asked {
    on_pass(player_id)
}
