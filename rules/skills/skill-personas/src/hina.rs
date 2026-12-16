//! `skill:冰川日菜:日菜抽中的大奖`
//!
//! 规则书（skill sheet, 冰川日菜）:
//! > [自动]：
//! > （1）游戏开始后，自己获得5个正面[P✽P粉丝]，所有非Pastel✽Palettes玩家获得冰川日菜的[自动]（2）技能。
//! > （2）每回合开始时：自己必须[投掷]1d4，根据最终[投掷]结果获得以下对应角色的[主动]（1）技能，持续至下回合开始前：
//! > - 结果为1：丸山彩；
//! > - 结果为2：白鹭千圣；
//! > - 结果为3：若宫伊芙；
//! > - 结果为4：大和麻弥。
//!
//! [自动]（1）'s grant is the skill rule placed on the grantee's field (see
//! [`super::aya`]).
//!
//! [自动]（2） is a *rotating* grant: the 1d4 picks whose [主动]（1） the roller holds until
//! the next turn start. Placing that character's skill rule for the duration
//! and unplacing it at the next turn start is the same shape as （1）, with an
//! expiry -- which is what the keyed state's `expires` is for.

use bandori_std::ctx::{self, state};
use card_sdk::abi::{roll_source, RollPurpose};
use card_sdk::{key, Action, CardDef, Msg, On};
use skill_groups::fans;

/// Which character's (2) this player is currently holding, or `""`.
const BORROWED: &str = "skill.hinaLottery.borrowed";

/// The four the clause names, in the order the 1d4 picks them.
const POOL: [&str; 4] = [
    "skill:丸山彩:With~",
    "skill:白鹭千圣:保持坦率的你",
    "skill:若宫伊芙:天下统一",
    "skill:大和麻弥:朝阳照耀的片刻",
];

pub const HINA: CardDef = CardDef::new(
    "skill:冰川日菜:日菜抽中的大奖",
    &[
        On::Action(Action::DeckAtGameStart(
            "card.placed && (group_is(owner, 'Pastel✽Palettes'))",
            None,
            at_start,
        )),
        On::Action(Action::TurnStartBefore(
            "card.placed && (actor == owner)",
            None,
            roll,
        )),
    ],
)
.rule();

/// [自动]（1）「游戏开始后，自己获得5个正面[P✽P粉丝]，所有非Pastel✽Palettes玩家获得冰川日菜
/// 的[自动]（2）技能」.
fn at_start(player_id: i32) -> card_sdk::Asked {
    // （1） belongs to the skill's own Pastel✽Palettes character, not to
    // the grantees of the (2) below -- the `group_is(owner, …)` condition owns that.
    let _ = fans::grant(player_id, 5, 0)?;
    for p in 0..ctx::player_count() {
        if p == player_id || ctx::player_out(p) || ctx::in_group(p, "Pastel✽Palettes") {
            continue;
        }
        ctx::place_card(
            p,
            "skill:冰川日菜:日菜抽中的大奖",
            &Msg::new(key!("hina_granted")),
        );
    }
    Ok(())
}

/// [自动]（2）「每回合开始时：自己必须[投掷]1d4，根据最终[投掷]结果获得以下对应角色的
/// [主动]（1）技能，持续至下回合开始前」.
fn roll(player_id: i32) -> card_sdk::Asked {
    // 「在下回合开始前」 -- last round's borrow comes off first (whether or not
    // this start rolls -- the lock below does not extend a borrow).
    expire(player_id)?;
    // 规则书: 「[拥有者]不可使用…冰川日菜的[自动]（2）技能。」 -- 「初次演出事故」
    // seals this (2) entry by its own clause tag; a blocked holder neither rolls
    // nor borrows. The (1) grant above stays open.
    if ctx::skill_blocked(player_id, "skill:冰川日菜:日菜抽中的大奖:2") {
        return Ok(());
    }
    let n = ctx::roll(player_id, 1, 4, RollPurpose::Effect, roll_source::SKILL)?;
    let Some(id) = POOL.get((n - 1).max(0) as usize) else {
        return Ok(());
    };
    ctx::place_card(player_id, id, &Msg::new(key!("hina_note")));
    state::set(player_id, BORROWED, (n - 1) as i32);
    ctx::log(player_id, &Msg::new(key!("hina_rolled")).i("n", n as i64));
    Ok(())
}

/// 「在下回合开始前」 -- the borrow wears off. Runs at the start of `roll`
/// (`TurnStartBefore`), i.e. before the next turn begins; it must not hang off
/// `TurnStart`, which fires in the same turn as the roll and would drop the
/// fresh borrow at once.
fn expire(player_id: i32) -> card_sdk::Asked {
    let k = state::get(player_id, BORROWED);
    if let Some(id) = POOL.get(k as usize) {
        if let Some(uid) = ctx::find_card(player_id, id) {
            ctx::unplace_at(
                uid,
                ctx::Dest::Graveyard,
                card_sdk::abi::ZoneChangeCause::Effect,
            );
        }
    }
    state::set(player_id, BORROWED, -1);
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn at_start_kani(player_id: i32) -> card_sdk::Asked {
    at_start(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn roll_kani(player_id: i32) -> card_sdk::Asked {
    roll(player_id)
}
