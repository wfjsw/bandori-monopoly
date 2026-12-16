//! `skill:牛込里美:里美的决心`
//!
//! 规则书（skill sheet, 牛込里美）:
//! > [资源]：
//! > （1）[火罐]：初始1，上限3。
//! > [自动]：
//! > （1）自己在自己的回合中[经过]任意Live House颜色格子后，于该回合结束时获得1个[火罐]。
//! > [主动]：
//! > （1）自己的运营阶段：可使用3个[火罐]，依次进行以下操作：
//! > 1. 立刻进入移动阶段。
//! > 2. [传送]至任意与自己[绝对距离]最远的[地产商]，并进行[结算]。
//! > 3. 可选择盖房。
//!
//! [自动]（1） 「你的回合中[经过]…后在回合结束时」 -- the pass is remembered and the
//! pot pays at turn end, so the two halves are a latch and a payout. 「Live
//! House颜色格子」 is `is_live_house_for`, which sees a recolour too.
//!
//! [主动]（1） 「与你绝对距离最远的地产商」 is the 地产商 (`kind=agent`) tile at the
//! maximum absolute `dist` from where the player stands; 「并[结算]」 is the
//! teleport resolving, and 「可选择盖房」 is the build offer that follows.

use bandori_std::ctx::{self, plan, state};
use card_sdk::{key, Action, CardDef, Msg, On};

/// 「你的回合中[经过]」 -- latched on the pass, paid at turn end.
const PASSED: &str = "skill.rimiResolve.passed";

pub const RIMI: CardDef = CardDef::new(
    "skill:牛込里美:里美的决心",
    &[
        On::Play("", Some(can_use), use_skill),
        On::Action(Action::TurnStartBefore("card.placed", None, declare_cap)).silent(),
        On::Action(Action::DeckAtGameStart("card.placed", None, declare_cap)).silent(),
        // [自动]（1）「你的回合中[经过]任意Live House颜色格子」 -- `is_live_house_for`
        // is player-relative (sees a recolour too) and not in the condition
        // vocabulary, so it is the residual guard. `actor == owner` is the condition.
        On::Action(Action::Pass(
            "card.placed && (actor == owner)",
            Some(on_pass_live_house),
            on_pass,
        ))
        .silent(),
        On::Action(Action::TurnEnd(
            "card.placed && (actor == owner && slot('skill.rimiResolve.passed') != 0)",
            None,
            at_turn_end,
        )),
    ],
)
.rule()
// 「（初始1，上限3）」
.props(&[
    (bandori_std::fire::FIRE_INITIAL, 1),
    (bandori_std::fire::FIRE_CAP, 3),
]);

/// 「初始1，上限3」.
fn declare_cap(player_id: i32) -> card_sdk::Asked {
    crate::fire_pot(player_id);
    Ok(())
}

/// Residual guard for [自动]（1） 「任意Live House颜色格子」 -- `is_live_house_for`
/// stays here (not yet in the condition vocabulary; it is player-relative and
/// sees a recolour too).
fn on_pass_live_house(player_id: i32) -> bool {
    ctx::is_live_house_for(player_id, ctx::trigger::tile())
}

/// [自动]（1）「你的回合中[经过]任意Live House颜色格子」 -- latch only. The Live
/// House check is the residual guard; 「你的回合中」 is a conditional effect
/// (the latch is armed only on this player's own turn).
fn on_pass(player_id: i32) -> card_sdk::Asked {
    if ctx::turn_player() == player_id {
        state::set(player_id, PASSED, 1);
    }
    Ok(())
}

/// [自动]（1）「后在回合结束时获得1个[火罐]」.
fn at_turn_end(player_id: i32) -> card_sdk::Asked {
    state::set(player_id, PASSED, 0);
    bandori_std::fire::gain(player_id, 1, &Msg::new(key!("rimi_gain")))?;
    Ok(())
}

/// [主动]（1） 「可选择使用3个[火罐]」.
fn can_use(player_id: i32) -> Option<Msg> {
    if bandori_std::ctx::skill_blocked(player_id, "") {
        return Some(Msg::new(key!("skill_blocked")));
    }
    if bandori_std::fire::get(player_id) < 3 {
        return Some(Msg::new(key!("rimi_no_fire")));
    }
    None
}

/// `latch:` slot: `to + 1` of this use's pick.
///
/// The teleport runs *after* the ask, so a re-run of the body already stands
/// on the landing while the journal re-consumes the recorded pick. Deriving
/// the farthest set from the landing again picks a different tile, and the
/// pick index means nothing against it. The latch carries the first
/// computation through the re-runs; `landed` (the seat stands on the latched
/// tile) is the same rule `tsukushi_garden` uses for its landing marker.
const TARGET: &str = "latch:skill.rimiResolve.target";

/// [主动]（1）「[传送]至任意与你绝对距离最远的地产商并[结算]且可选择盖房」.
/// 「地产商」 is the agent tile class (`kind=agent`), not the buyable set --
/// 可购买格子 explicitly excludes 地产商 (rulebook 「[可购买格子]」).
/// TODO(ABI): the farthest-tie loop is hand-rolled over `ctx::dist`; `ctx::nearest`
/// is the nearest direction only.
fn use_skill(player_id: i32) -> card_sdk::Asked {
    let at = ctx::player_pos(player_id);
    let latched = ctx::slot(player_id, TARGET);
    let landed = latched > 0 && at == latched - 1;
    let mut best = 0;
    let mut far: alloc::vec::Vec<i32> = alloc::vec::Vec::new();
    for t in 0..ctx::tile_count() {
        if !ctx::is_agent(t) {
            continue;
        }
        let d = ctx::dist(at, t);
        if d > best {
            best = d;
            far.clear();
            far.push(t);
        } else if d == best {
            far.push(t);
        }
    }
    if far.is_empty() && !landed {
        return Ok(());
    }
    // Still issued when the latch answers: the journal consumes the slot by
    // cursor, and the prompt is what the player saw.
    let pick = ctx::ask_choice(
        player_id,
        &Msg::new(key!("rimi_title")),
        &Msg::new(key!("rimi_ask")),
        &far.iter()
            .map(|&t| Msg::new(key!("rimi_option")).tile("tile", t))
            .collect::<alloc::vec::Vec<_>>(),
    )?;
    let to = if landed {
        latched - 1
    } else {
        match far.get(pick) {
            Some(&t) => t,
            None => return Ok(()),
        }
    };
    ctx::set_slot(player_id, TARGET, to + 1);
    if !bandori_std::fire::spend_skill(player_id, 3, &Msg::new(key!("rimi_spend")))? {
        return Ok(());
    }
    // 「[传送]…并[结算]」 -- a teleport that settles.
    plan::set_kind(card_sdk::abi::MoveKind::Teleport);
    plan::set_teleport_to(to);
    plan::set_settles(true);
    ctx::run_planned_move(player_id);
    // 「且可选择盖房」.
    ctx::card_offer_build(player_id, &[to]);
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
pub fn at_turn_end_kani(player_id: i32) -> card_sdk::Asked {
    at_turn_end(player_id)
}
