//! `skill:丰川祥子（CRYCHIC）:你愿意和我组建乐队吗？`
//!
//! 规则书（skill sheet, 丰川祥子（CRYCHIC））:
//! > [资源]：
//! > （1）[火罐]：初始1，上限2。
//! > [自动]：
//! > （1）自己每次[经过]CiRCLE时：获得1个[火罐]。
//! > （2）其他玩家的[主要移动]结束时、[结算]前，且那名玩家位于自己前后5格内：那名玩家可选择[支付]自己300资金，
//! > 使其[移动终点]沿最短路径向自己靠近1格。
//! > （3）自己的乐队技能为“Ave Mujica”时：自己与其他玩家的距离在5格以内则处于[人偶模式]，
//! > 但只有洗牌时才能为自己的乐队技能卡添加[奇迹水晶]。
//! > [主动]：
//! > （1）自己的[主要移动]结束时、[结算]前，若自己前后5格内有其他玩家：可使用1个[火罐]，
//! > 选择其中1名玩家，使自己的[移动终点]沿最短路径向其靠近1格。
//!
//! [自动]（2） and [主动]（1） are the same shape in opposite directions: at the settle, if
//! someone is within five tiles, the landing may be nudged one tile toward
//! them. 「沿最短路径」 is whichever direction shortens `dist`. The move-end
//! moment is `settleBefore` -- the settle has not run yet.
//!
//! [自动]（3） is the Ave Mujica two-state axis: the same five-tile geometry sets
//! `skillState`, and 「但只有洗牌时才能为自己的乐队技能卡添加[奇迹水晶]」 moves the band skill's
//! crystal add to reshuffles (a shuffle-tagged write, with the band skill's
//! own third-turn add standing down).

use bandori_std::ctx::{self, state};
use bandori_std::state_key;
use card_sdk::{key, Action, CardDef, Msg, On};

pub const SAKIKO_CRYCHIC: CardDef = CardDef::new(
    "skill:丰川祥子（CRYCHIC）:你愿意和我组建乐队吗？",
    &[
        On::Action(Action::TurnStartBefore("card.placed", None, declare_cap)).silent(),
        On::Action(Action::DeckAtGameStart("card.placed", None, declare_cap)).silent(),
        On::Action(Action::Pass("card.placed && (actor == owner && tile_is(tile.id, \"circle\"))", None, on_pass)),
        // [自动]（2）/[主动]（1）「[主要移动]结束时、[结算]前」 -- the
        // move-main fact is the condition; the within-5 geometry is residual
        // (`dist` is not in the condition vocabulary).
        // [主动]（1） 「可使用1个[火罐]…」 -- the self-nudge offer needs a pot. Fire is
        // CEL; split from (2) so the other-mover arm is not gated on it.
        On::Action(Action::SettleBefore(
            "card.placed && (actor == owner && move.is_main_move && tile.id >= 0 && charge(owner) >= 1)",
            Some(within5),
            before_settle_self,
        )),
        // [自动]（2） 「那名玩家可选择[支付]自己300资金，使其[移动终点]沿最短路径向自己靠近1格」
        // -- the other-mover offer (the mover is prompted to pay).
        On::Action(Action::SettleBefore(
            "card.placed && (actor != owner && move.is_main_move && tile.id >= 0)",
            Some(within5),
            before_settle_other,
        )),
        // [自动]（3）「自己与其他玩家的距离在5格以内则处于[人偶模式]」 -- any resolve (either side
        // of the distance may have moved) plus the turn-start backstop; the
        // band check and the geometry are the residual.
        On::Action(Action::MoveResolved("card.placed", Some(mujica), sync_state)),
        // The state edge narrates `log.sakiko_crychic_state`, so not `silent`.
        On::Action(Action::TurnStartBefore("card.placed", Some(mujica), sync_state)),
        // 「但只有洗牌时可以为你的乐队技能卡上添加奇迹水晶」 -- the carve-out:
        // the add rides `Reshuffled` and writes through the shuffle-tagged
        // host op, so it is distinguishable from every other crystal gain.
        On::Action(Action::Reshuffled("card.placed", Some(mujica_in_two), add_crystal)),
    ],
)
.rule()
// 「（初始1，上限2）」
.props(&[
    (bandori_std::fire::FIRE_INITIAL, 1),
    (bandori_std::fire::FIRE_CAP, 2),
]);

/// Residual guard for 「若自己前后5格内有其他玩家」 -- `dist` stays here (not yet in
/// the condition vocabulary). `move.is_main_move && tile.id >= 0` is the condition.
fn within5(player_id: i32) -> bool {
    let landing = ctx::trigger::position();
    let at = ctx::player_pos(player_id);
    landing >= 0 && ctx::dist(landing, at) <= 5
}

/// 「初始1，上限2」.
fn declare_cap(player_id: i32) -> card_sdk::Asked {
    crate::fire_pot(player_id);
    Ok(())
}

/// [自动]（1）「自己每次[经过]CiRCLE时：获得1个[火罐]」.
fn on_pass(player_id: i32) -> card_sdk::Asked {
    bandori_std::fire::gain(player_id, 1, &Msg::new(key!("sakiko_crychic_gain")))?;
    Ok(())
}

/// [自动]（2） / [主动]（1） -- the landing is within five tiles of the other party.
///
/// `SETTLE-STAGES.md` §4 M1: the anchor is 「主要移动结束时」 (行动阶段 13) but
/// the window is 「[触发结算]前」 (行动阶段 14), so this stays on `settleBefore`
/// and reads "the move ended" as a **fact** -- `move.is_main_move` is the condition, not "a
/// settle is happening". It runs for any completed main move's settle window;
/// a 「不触发结算」 move has no such window and so never reaches here. The
/// within-5 geometry is the residual guard (`within5`).
/// [主动]（1） 「可使用1个[火罐]，选择其中1名玩家，使自己的[移动终点]沿最短路径向其靠近1格」.
/// Applicability is `charge(owner) >= 1` + `within5`.
fn before_settle_self(player_id: i32) -> card_sdk::Asked {
    let at = ctx::player_pos(player_id);
    if !ctx::ask_yes(
        player_id,
        &Msg::new(key!("sakiko_crychic_title")),
        &Msg::new(key!("sakiko_crychic_ask_self")),
    )? {
        return Ok(());
    }
    if !bandori_std::fire::spend_skill(player_id, 1, &Msg::new(key!("sakiko_crychic_spend")))? {
        return Ok(());
    }
    nudge(player_id, at);
    Ok(())
}

/// [自动]（2） 「那名玩家可选择[支付]自己300资金，使其[移动终点]沿最短路径向自己靠近1格」.
fn before_settle_other(player_id: i32) -> card_sdk::Asked {
    let mover = ctx::trigger::player_id();
    let at = ctx::player_pos(player_id);
    if !ctx::ask_yes(
        mover,
        &Msg::new(key!("sakiko_crychic_title")),
        &Msg::new(key!("sakiko_crychic_ask_other")).player_id("who", player_id),
    )? {
        return Ok(());
    }
    if ctx::transfer(mover, player_id, 300, &Msg::new(key!("sakiko_crychic_pay")))? <= 0 {
        return Ok(());
    }
    nudge(mover, at);
    Ok(())
}

/// 「使自己的移动终点沿最短路径向…靠近1格」 -- one step toward `goal`.
fn nudge(who: i32, goal: i32) {
    let landing = ctx::trigger::position();
    if landing < 0 {
        return;
    }
    let n = ctx::tile_count();
    if n <= 0 {
        return;
    }
    let fwd = (landing + 1) % n;
    let back = (landing - 1).rem_euclid(n);
    let toward = if ctx::dist(fwd, goal) <= ctx::dist(back, goal) {
        fwd
    } else {
        back
    };
    ctx::plan::set_teleport_to(toward);
    ctx::plan::set_kind(card_sdk::abi::MoveKind::Teleport);
    ctx::log(
        who,
        &Msg::new(key!("sakiko_crychic_nudged")).tile("tile", ctx::tile_at(toward)),
    );
}

/// The band skill that owns the 状态1 / 状态2 axis ([自动]（3）'s gate).
const MUJICA: &str = "skill:Ave Mujica:假面之下的真实";

/// 「自己的乐队技能为“Ave Mujica”时」 -- an id check, outside the CEL vocabulary.
fn mujica(player_id: i32) -> bool {
    bandori_std::group_skill(player_id).as_deref() == Some(MUJICA)
}

/// `mujica` + 状态2, for the shuffle carve-out.
fn mujica_in_two(player_id: i32) -> bool {
    mujica(player_id) && state::get(player_id, state_key::SKILL_STATE) == 2
}

/// [自动]（3）「你距离其他玩家5格以内时处于状态2」.
///
/// [自动]（3） states no 「否则进入状态1」 arm, but 「时」 is a standing condition and
/// the state has to end somewhere, so the same geometry that grants 状态2
/// takes it away once nobody is within five. The axis is the band skill's
/// (`skillState`); outside an Ave Mujica band it is untouched.
fn sync_state(player_id: i32) -> card_sdk::Asked {
    if !mujica(player_id) {
        return Ok(());
    }
    let at = ctx::player_pos(player_id);
    let near = at >= 0
        && (0..ctx::player_count()).any(|p| {
            p != player_id && !ctx::player_out(p) && ctx::dist(at, ctx::player_pos(p)) <= 5
        });
    let want = if near { 2 } else { 1 };
    if state::get(player_id, state_key::SKILL_STATE) != want {
        state::set(player_id, state_key::SKILL_STATE, want);
        ctx::log(
            player_id,
            &Msg::new(key!("sakiko_crychic_state")).i("n", want as i64),
        );
    }
    Ok(())
}

/// 「只有洗牌时才能为自己的乐队技能卡添加[奇迹水晶]」 -- one per reshuffle, on
/// the band-skill instance (the same pool `group_crystals` reads).
fn add_crystal(player_id: i32) -> card_sdk::Asked {
    bandori_std::add_group_crystals_shuffled(player_id, 1, i32::MAX);
    Ok(())
}

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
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
pub fn before_settle_self_kani(player_id: i32) -> card_sdk::Asked {
    before_settle_self(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn before_settle_other_kani(player_id: i32) -> card_sdk::Asked {
    before_settle_other(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn sync_state_kani(player_id: i32) -> card_sdk::Asked {
    sync_state(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn add_crystal_kani(player_id: i32) -> card_sdk::Asked {
    add_crystal(player_id)
}
