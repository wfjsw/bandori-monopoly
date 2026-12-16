//! `skill:奥泽美咲:另一个我`
//!
//! 规则书（skill sheet, 奥泽美咲）:
//! > [资源]：
//! > （1）[火罐]：初始0，上限2。
//! > [自动]：
//! > （1）自己每次[经过]“弦卷集团”（#29）后：获得2个[火罐]。若自己[传送]时，CiRCLE位于自己正向移动的[移动起点]与[移动终点]之间，则在自己下次[经过]“弦卷集团”前，可将“弦卷集团”额外视为CiRCLE。
//! > [主动]：
//! > （1）自己的回合开始时：可使用1个[火罐]，使本次用于确定移动步数的[投掷]额外增加1d10，且此次移动改为[传送]到移动终点。
//! > （2）自己使用[火罐]进行用于确定移动步数的[投掷]后、[结算]前：可使用1个[火罐]，获得1层在自己的下回合开始前移除的[除外]。
//!
//! [自动]（1）'s second half is a *standing re-classification* of one tile: 「弦卷集团」
//! counts as CiRCLE for this player until it is next passed. That is a per-player
//! tile re-classification in spirit but the axis here is tile *kind*, not colour
//! -- and the vocabulary has a colour override, not a kind one. See the TODO below.
//!
//! [主动]（1） 「此次移动改为[传送]到移动终点」 is the plan's kind; 「额外增加1d10」
//! rides on the dice table.
//!
//! [主动]（2） 「获得1层在自己的下回合开始前移除的[除外]」 is `give_exile` with
//! `expires: TurnStart`.

use bandori_std::ctx::{self, plan, state};
use card_sdk::{key, Action, CardDef, Msg, On};

const GROUP: &str = "skill.misakiOther.group";

pub const MISAKI: CardDef = CardDef::new(
    "skill:奥泽美咲:另一个我",
    &[
        On::Play("", Some(can_use_exile), use_exile),
        On::Action(Action::TurnStartBefore("card.placed", None, declare_cap)).silent(),
        On::Action(Action::DeckAtGameStart("card.placed", None, declare_cap)).silent(),
        On::Action(Action::Pass(
            "card.placed && (actor == owner && tile.id == tile_named('弦卷集团'))",
            None,
            on_pass,
        )),
        On::Action(Action::TurnStartBefore(
            "card.placed && (actor == owner && charge(owner) >= 1)",
            None,
            at_turn_start,
        )),
    ],
)
.rule()
// 「（初始0，上限2）」
.props(&[
    (bandori_std::fire::FIRE_INITIAL, 0),
    (bandori_std::fire::FIRE_CAP, 2),
]);

/// 「初始0，上限2」.
fn declare_cap(player_id: i32) -> card_sdk::Asked {
    crate::fire_pot(player_id);
    Ok(())
}

/// [自动]（1）「自己每次[经过]“弦卷集团”（#29）后：获得2个[火罐]」.
fn on_pass(player_id: i32) -> card_sdk::Asked {
    bandori_std::fire::gain(player_id, 2, &Msg::new(key!("misaki_gain")))?;
    state::set(player_id, GROUP, 0);
    Ok(())
}

/// [主动]（1）「自己的回合开始时：可使用1个[火罐]，使本次用于确定移动步数的[投掷]额外增加1d10，
/// 且此次移动改为[传送]到移动终点」.
fn at_turn_start(player_id: i32) -> card_sdk::Asked {
    // `charge(owner) >= 1` is the condition (「可使用1个[火罐]」).
    if !ctx::ask_yes(
        player_id,
        &Msg::new(key!("misaki_title")),
        &Msg::new(key!("misaki_ask")),
    )? {
        return Ok(());
    }
    if !bandori_std::fire::spend_skill(player_id, 1, &Msg::new(key!("misaki_spend")))? {
        return Ok(());
    }
    plan::add_extra_dice(1, 10, "另一个我");
    plan::set_kind(card_sdk::abi::MoveKind::Teleport);
    ctx::log(player_id, &Msg::new(key!("misaki_dice")));
    Ok(())
}

/// [主动]（2）「可使用1个[火罐]」.
fn can_use_exile(player_id: i32) -> Option<Msg> {
    if bandori_std::ctx::skill_blocked(player_id, "") {
        return Some(Msg::new(key!("skill_blocked")));
    }
    if bandori_std::fire::get(player_id) < 1 {
        return Some(Msg::new(key!("misaki_no_fire")));
    }
    None
}

/// [主动]（2）「获得1层在自己的下回合开始前移除的[除外]」 -- the exile wears off at the
/// next turn start, which is what `expires: TurnStart` says.
fn use_exile(player_id: i32) -> card_sdk::Asked {
    if !bandori_std::fire::spend_skill(player_id, 1, &Msg::new(key!("misaki_spend")))? {
        return Ok(());
    }
    rules_status::exile::send(player_id, 1, -1);
    ctx::log(player_id, &Msg::new(key!("misaki_exile")));
    Ok(())
}

// `GROUP` is the latch for [自动]（1）'s 「下次经过"弦卷集团"前可将"弦卷集团"格子额外视为
// CiRCLE」. The vocabulary has a *colour* override but not a tile-*kind* one, so
// the re-classification cannot be expressed yet.
// TODO(规则书)[judgement]: [自动]（1）「在自己下次[经过]“弦卷集团”前，可将“弦卷集团”额外视为CiRCLE」 --
//   the clause under-specifies -- it needs a per-player tile-kind override (the
//   colour override is the wrong axis), and what 「额外视为CiRCLE」 pays on top
//   of the tile's own effect is not stated.
#[allow(dead_code)]
fn _group(player_id: i32) -> i32 {
    state::get(player_id, GROUP)
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn use_exile_kani(player_id: i32) -> card_sdk::Asked {
    use_exile(player_id)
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
pub fn at_turn_start_kani(player_id: i32) -> card_sdk::Asked {
    at_turn_start(player_id)
}
