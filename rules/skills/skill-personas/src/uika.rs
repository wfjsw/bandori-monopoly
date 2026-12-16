//! `skill:三角初华:Imprisoned XII`（Ave Mujica）
//!
//! 规则书（CharacterAndCardLibrary/AveMujica.md, 三角初华）:
//! > [资源]：（1）[火罐]：在[人偶模式]下上限3。
//! > [自动]：（1）自己未处于[人偶模式]时：移动步数改为10加上[投掷]1d10的结果。
//! > （2）自己处于[人偶模式]时：获得[不可阻挡]。自己进行[主要移动]并[经过]任意玩家时，
//! > 那名玩家[支付]自己200资金。
//! > [主动]：（1）自己未处于[人偶模式]，且自己[经过]CiRCLE的回合结束后，自上一次
//! > [经过]CiRCLE以来未在任何[回忆地块]（小豆岛、武道馆、旧古河庭园）[结算]时：
//! > 可在自己的下回合开始时进入[人偶模式]。
//! > （2）自己未处于[人偶模式]并满足此角色[主动]（1）的前述条件时：可在自己[经过]CiRCLE的回合结束后，立刻获得1个新的回合。
//! > （3）自己处于[人偶模式]，每次通过此角色[自动]（2）成功[收取]资金后：可选择在[结算]前
//! > 额外移动[投掷]1d6的结果所对应的步数。此效果每回合最多使用4次。
//!
//! 「状态1 / 状态2」 is the axis the Ave Mujica band skill owns
//! ([`skill_groups::ave_mujica`]); this skill writes it and reads it back.
//!
//! 状态1's 「移动改为10+1d10」 is the plan's dice table. 「未在任何[回忆地块]…触发结算」
//! is a latch a `Settle` onto one of the three named tiles sets, and the entry
//! into 状态2 is gated on it having stayed clear since the last CiRCLE pass.
//!
//! 状态2's 「获得[不可阻挡]」 is the `unstoppable` key the abnormal gate already
//! reads. 「主动移动经过任何玩家都将向其收取200资金」 is `PassPlayer`, and
//! 「额外移动1d6（最多4次）」 is a dice bonus capped at four.

use bandori_std::ctx::{self, state};
use bandori_std::state_key;
use card_sdk::abi::{roll_source, Dice, RollPurpose};
use card_sdk::{key, Action, CardDef, Filter, Msg, On, PlanValue};

/// 「回忆地块」 -- the three the clause names.
const MEMORY: [&str; 3] = ["小豆岛", "武道馆", "旧古河庭园"];
/// Settled on a memory tile since the last CiRCLE pass.
const DIRTY: &str = "skill.uikaImprisoned.dirty";
/// The same latch under a neutral name, so a *card* that asks the same question
/// (`Mujica:（初华）我，无畏悲伤`) can read it without knowing this skill.
pub const MEMO_DIRTY: &str = "memory.dirty";
/// 1d6 bonuses taken in 状态2 this move. Cap 4.
const BONUS: &str = "skill.uikaImprisoned.bonus";

pub const UIKA: CardDef = CardDef::new(
    "skill:三角初华:Imprisoned XII",
    &[
        // 状态1's 「未在任何[回忆地块]…触发结算则可在你的下回合开始时进入状态2」
        // -- the offer exists only while the memory latch stayed clear.
        // 状态2's cap write still has to run whenever state is 2, so the
        // residual is the disjunction. Dynamic latch, residual.
        On::Action(Action::TurnStartBefore("card.placed && (actor == owner)", Some(state2_or_clean), at_turn_start)),
        // 状态1 「移动改为10+1d10」 -- only while this player is in 状态1.
        On::Filter(Filter::DiceRollPlan("card.placed && (actor == owner && slot('skillState') != 2)", None, on_plan)),
        On::Action(Action::Pass("card.placed && (actor == owner && tile_is(tile.id, \"circle\"))", None, on_pass)).silent(),
        // 「若你自从上一次经过CiRCLE后未在任何[回忆地块]…触发结算」 -- the
        // settle that marks the latch is the owner's own settle onto one of the
        // three named tiles. Both facts are CEL (`actor == owner` and the three
        // `tile_named` ids), so a reject runs no body (and so posts no flash).
        On::Action(Action::Settle("card.placed && (actor == owner && (tile.id == tile_named('小豆岛') || tile.id == tile_named('武道馆') || tile.id == tile_named('旧古河庭园')))", None, on_settle)).silent(),
        // 状态2 「主动移动经过任何玩家」 -- 行动阶段 12 [经过]
        // (`SETTLE-STAGES.md` §4 M4): the step onto a tile a player stands on,
        // not the end-tile [重叠]. The other player is read off the tile.
        On::Action(Action::PassTile(
            "card.placed && (actor == owner && move.is_main_move && slot('skillState') == 2 && players_on(tile.id, owner) > 0)",
            None,
            on_pass_player,
        )),
        // 状态2 「每次成功收取后可选择在[触发结算]前额外移动1d6」.
        // 「每次成功收取后可选择在[触发结算]前额外移动1d6（最多4次）」 -- the
        // 4-shot cap is `slot('skill.uikaImprisoned.bonus') < 4`.
        On::Action(Action::SettleBefore("card.placed && (slot('skillState') == 2 && slot('skill.uikaImprisoned.bonus') < 4)", None, before_settle)),
    ],
).rule()
    // 「（火罐上限3）」
    .props(&[(bandori_std::fire::FIRE_INITIAL, 0), (bandori_std::fire::FIRE_CAP, 3)]);

/// Residual guard for [`at_turn_start`]: 状态2 (the cap write must run) or
/// the memory latch is clear (the 状态2 offer). Dynamic key.
fn state2_or_clean(player_id: i32) -> bool {
    state::get(player_id, state_key::SKILL_STATE) == 2 || state::get(player_id, DIRTY) == 0
}

/// 状态1's entry offer, and 状态2's cap.
fn at_turn_start(player_id: i32) -> card_sdk::Asked {
    if state::get(player_id, state_key::SKILL_STATE) == 2 {
        // 「（火罐上限3）」 -- the 状态2 cap comes from this face's own `CardDef`
        // (`skill:三角初华:Imprisoned XII` `.props(&[(bandori_std::fire::FIRE_INITIAL, 0), (bandori_std::fire::FIRE_CAP, 3)])`).
        crate::fire_pot(player_id);
        // 「获得[不可阻挡]」
        state::set(player_id, state_key::UNSTOPPABLE, 1);
        bandori_std::status::declare_companion(player_id, state_key::UNSTOPPABLE);
        return Ok(());
    }
    // 「可在你的下回合开始时进入状态2」 -- `state2_or_clean` already promised
    // the memory latch is clear.
    if !ctx::ask_yes(
        player_id,
        &Msg::new(key!("uika_title")),
        &Msg::new(key!("uika_enter")),
    )? {
        return Ok(());
    }
    state::set(player_id, state_key::SKILL_STATE, 2);
    ctx::log(player_id, &Msg::new(key!("uika_two")));
    Ok(())
}

/// 状态1: 「移动改为10+1d10」.
fn on_plan(_player_id: i32, mut v: PlanValue) -> PlanValue {
    // 规则书: 「移动改为10+1d10」 -- the d20 becomes a d10 and a flat 10 rides
    // along; the summed roll is the walk's length (`set_steps` would pin the
    // walk to 10 and drop the die).
    v.base = Some(Dice {
        count: 1,
        sides: 10,
    });
    v.extra = Some(Dice {
        count: 10,
        sides: 0,
    });
    v
}

/// 「每当你经过CiRCLE的回合结束后…」 -- the pass clears the memory latch (both
/// the skill's own key and the neutral mirror a card reads).
fn on_pass(player_id: i32) -> card_sdk::Asked {
    state::set(player_id, DIRTY, 0);
    state::set(player_id, MEMO_DIRTY, 0);
    Ok(())
}

/// 「若你自从上一次经过CiRCLE后未在任何[回忆地块]…触发结算」 -- settling on one
/// sets the latch. `actor == owner` and the three named tiles are the condition.
fn on_settle(player_id: i32) -> card_sdk::Asked {
    debug_assert!(ctx::trigger::player_id() == player_id);
    debug_assert!(MEMORY
        .iter()
        .any(|&n| ctx::trigger::tile() == ctx::tile_named(n)));
    state::set(player_id, DIRTY, 1);
    state::set(player_id, MEMO_DIRTY, 1);
    Ok(())
}

/// 状态2: 「主动移动经过任何玩家都将向其收取200资金」.
///
/// `SETTLE-STAGES.md` §4 M4: 「主动移动经过任何玩家」 is the mover's step onto
/// a tile a player stands on (行动阶段 12 [经过]). The other player is read off
/// the tile -- a `passTile` payload has no `target`. (It used to sit on
/// `passPlayer` and read `trigger::player_id()` as "the other", which is the
/// mover -- the guard already pinned that to `player_id`, so the body bailed
/// and the charge never fired.)
fn on_pass_player(player_id: i32) -> card_sdk::Asked {
    let at = ctx::trigger::tile();
    for other in ctx::players_on(at, player_id) {
        ctx::transfer(other, player_id, 200, &Msg::new(key!("uika_fee")))?;
        ctx::log(
            player_id,
            &Msg::new(key!("uika_charged")).player_id("who", other),
        );
    }
    Ok(())
}

/// 状态2: 「每次成功收取后可选择在[触发结算]前额外移动1d6（最多4次）」.
fn before_settle(player_id: i32) -> card_sdk::Asked {
    // `slot('skill.uikaImprisoned.bonus') < 4` is the condition.
    debug_assert!(state::get(player_id, BONUS) < 4);
    if !ctx::ask_yes(
        player_id,
        &Msg::new(key!("uika_title")),
        &Msg::new(key!("uika_extra")),
    )? {
        return Ok(());
    }
    let d = ctx::roll(player_id, 1, 6, RollPurpose::Effect, roll_source::SKILL)?.max(0);
    state::set(player_id, BONUS, state::get(player_id, BONUS) + 1);
    ctx::plan::set_extra_steps(d);
    ctx::log(player_id, &Msg::new(key!("uika_moved")).i("n", d as i64));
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
pub fn on_plan_kani(player_id: i32, v: card_sdk::PlanValue) -> card_sdk::PlanValue {
    on_plan(player_id, v)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_pass_kani(player_id: i32) -> card_sdk::Asked {
    on_pass(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_settle_kani(player_id: i32) -> card_sdk::Asked {
    on_settle(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_pass_player_kani(player_id: i32) -> card_sdk::Asked {
    on_pass_player(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn before_settle_kani(player_id: i32) -> card_sdk::Asked {
    before_settle(player_id)
}
