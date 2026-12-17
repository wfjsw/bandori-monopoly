//! `skill:凑友希那:来练习吧`
//!
//! 规则书（skill sheet, 凑友希那）:
//! > [资源]：
//! > （1）[火罐]：初始0，上限1。
//! > [自动]：
//! > （1）自己初始获得“RiNG 4”格子，并从“RiNG 4”开始游戏。自己首次[经过]CiRCLE时，不获得[CiRCLE奖励]。
//! > （2）自己的[移动终点]为任意RiNG时：获得1个[火罐]。自己不位于RiNG时，失去所有[火罐]。
//! > [主动]：
//! > （1）自己移动中[经过]首个任意RiNG格子时：可选择使自己停止移动。
//! > （2）其他玩家移动[经过]自己时：可使用1个[火罐]，令那名玩家[强制停下]并[结算]。
//!
//! [自动]（1） is three grants at game start: a deed, a starting square, and a waived
//! first pass. The deed is `set_owner`; the start is a position write; the
//! waiver is a one-shot latch.
//!
//! [主动]（1） 「可以在[经过]的第一个RiNG停止移动」 is a stop the player opts into
//! while walking past, which is the `Pass` moment onto a RiNG tile.
//!
//! [自动]（2） covers a pot on ending on a RiNG and losing all pots off a RiNG.
//! [主动]（2） is the forced stop bought with a pot when someone passes you.

use bandori_std::ctx::{self, state};
use card_sdk::{key, Action, CardDef, Msg, On};

/// 「首次经过CiRCLE不获得经过奖励」.
const WAIVED: &str = "skill.kokoroPractice.waived";

/// A RiNG tile is any of the four the board names.
fn is_deed(t: i32) -> bool {
    t >= 0 && ctx::is_deed(t)
}

pub const YUKINA: CardDef = CardDef::new(
    "skill:凑友希那:来练习吧",
    &[
        // [自动]（1）'s starting square and deed: the before-match-start point decides
        // start positions.
        On::Action(Action::DeckBeforeGame("card.placed", None, at_start)),
        // The body has three branches, and their union is the pass hook's
        // applicability -- every other step would only announce
        // 「效果适用 …（无事发生）」:
        // * [自动]（1）'s waived first CiRCLE pass -- gated by the waiver latch
        //   (set on that pass, so it cannot re-fire);
        // * [主动]（1）'s RiNG stop offer -- only with movement left;
        // * [自动]（2）'s 「任何时刻当你不位于RiNG时，失去所有的火罐」 -- any
        //   non-RiNG step while a pot is held.
        // The union still hits nearly every step (the third arm), so the entry
        // is silent: the pot counter is the trace, the offer still asks.
        On::Action(Action::Pass(
            "card.placed && (actor == owner && ((tile_is(tile.id, \"circle\") && state(owner, 'skill.kokoroPractice.waived') == 0) || (tile_is(tile.id, \"ring\") && move.remaining > 0) || (!tile_is(tile.id, \"ring\") && charge(owner) > 0)))",
            None,
            on_pass,
        ))
        .quiet_when_empty(),
        // [主动]（2）「当其他玩家移动[经过]您时」 -- 行动阶段 12 [经过], per step
        // (`SETTLE-STAGES.md` §4 M4), not the end-tile [重叠]. The guard reads
        // the mover and the tile being entered, so it is `passed_by`, not `mine`.
        On::Action(Action::PassTile(
            "card.placed && (actor != owner && tile.id == owner.pos && charge(owner) >= 1 && move.remaining > 0)",
            None,
            on_passed,
        )),
        // [自动]（2）「移动终点为任意"RiNG"时，获得一个火罐」 -- 行动阶段 13
        // 「移动终点」 (`SETTLE-STAGES.md` §4 M1): after [重叠], before any
        // settle, for every completed move including a 「不触发结算」 one.
        On::Action(Action::MoveAfter(
            "card.placed && (actor == owner && tile_is(tile.id, \"ring\"))",
            None,
            on_move_end,
        )),
        // [自动]（2）「获得一个火罐（上限1）」 -- the cap has to hold from match start,
        // or `gain_charge` (cap 0 = no pots) drops the grant on the floor.
        On::Action(Action::TurnStartBefore("card.placed", None, declare_cap)).silent(),
        On::Action(Action::DeckAtGameStart("card.placed", None, declare_cap)).silent(),
    ],
)
.rule()
// 「（初始0，上限1）」
.props(&[
    (bandori_std::fire::FIRE_INITIAL, 0),
    (bandori_std::fire::FIRE_CAP, 1),
]);

/// [自动]（2）「获得一个火罐（上限1）」 -- no 「初始N」, so initial is 0 and the cap is 1.
fn declare_cap(player_id: i32) -> card_sdk::Asked {
    crate::fire_pot(player_id);
    Ok(())
}

/// 「当其他玩家移动[经过]您时」 -- another player's step onto **my** tile.
/// `actor != owner && tile.id == owner.pos && charge(owner) >= 1 &&
/// move.remaining > 0` is the condition.
/// [自动]（1）「初始获得"RiNG 4"格子，从"RiNG 4"格子开始游戏，首次经过CiRCLE不获得
/// 经过奖励」.
fn at_start(player_id: i32) -> card_sdk::Asked {
    let t = ctx::tile_named("RiNG 4");
    if t < 0 {
        return Ok(());
    }
    ctx::set_owner(t, player_id);
    ctx::teleport_to(player_id, t);
    // [自动]（1）「首次经过CiRCLE不获得经过奖励」 -- arm `prop::NO_REWARD` on this
    // instance (`docs/TILES.md`), and disarm it after the first pass (in
    // `on_pass`). Held as data on the source, never derived from prose.
    state::set(player_id, WAIVED, 0);
    ctx::set_prop(card_sdk::abi::prop::NO_REWARD, 1);
    ctx::log(player_id, &Msg::new(key!("yukina_start")).tile("tile", t));
    Ok(())
}

/// [主动]（1） 「如果移动时[经过]了RiNG，可以在[经过]的第一个RiNG停止移动」, plus
/// [自动]（1）'s waived first CiRCLE pass and [自动]（2）'s pot-on-RiNG / lose-off-RiNG.
fn on_pass(player_id: i32) -> card_sdk::Asked {
    let t = ctx::trigger::tile();
    // [自动]（1） 「首次经过CiRCLE不获得经过奖励」 -- the flag was armed at game start;
    // this is the pass it waives, so disarm it now (after `circle_reward` has
    // already consulted and honoured it). Subsequent passes earn normally.
    if ctx::is_start(t) && state::get(player_id, WAIVED) == 0 {
        state::set(player_id, WAIVED, 1);
        ctx::set_prop(card_sdk::abi::prop::NO_REWARD, 0);
        // The waiver itself is the observable outcome of this pass (the
        // suppressed reward is the tile's, not this card's line) -- but the
        // entry is silent, so it writes the flag only.
    }
    // [主动]（1） 「可以在[经过]的第一个RiNG停止移动」 -- offered on the first RiNG
    // the walk passes.
    if is_deed(t)
        && ctx::trigger::move_remaining() > 0
        && ctx::ask_yes(
            player_id,
            &Msg::new(key!("yukina_stop_title")),
            &Msg::new(key!("yukina_stop_ask")).tile("tile", t),
        )?
    {
        ctx::plan::set_stop_at(t);
    }
    // [自动]（2） 「任何时刻当你不位于RiNG时，失去所有的火罐」.
    if !is_deed(t) {
        let have = bandori_std::fire::get(player_id);
        if have > 0 {
            bandori_std::fire::spend_skill(player_id, have, &Msg::new(key!("yukina_lost")))?;
        }
    }
    Ok(())
}

/// [主动]（2）「当其他玩家移动[经过]您时，您可以选择使用一个[火罐]令该玩家强制停下
/// 并触发结算」.
///
/// `SETTLE-STAGES.md` §4 M4: this is a 经过 clause, so it rides the passer's
/// `passTile` step (`passed_by` names the shape). The `move_remaining() > 0`
/// guard keeps it to a **mid-route** pass -- 「强制停下」 is meaningless on the
/// destination tile, and E13's 「移动终点触发[经过]」 is the overlap half. It
/// used to sit on `passPlayer`, where `move_remaining()` is always 0 and the
/// force-stop could never fire (§4 M4's latent bug).
fn on_passed(player_id: i32) -> card_sdk::Asked {
    // `charge(owner) >= 1 && move.remaining > 0` is the condition.
    if !ctx::ask_yes(
        player_id,
        &Msg::new(key!("yukina_force_title")),
        &Msg::new(key!("yukina_force_ask")),
    )? {
        return Ok(());
    }
    if !bandori_std::fire::spend_skill(player_id, 1, &Msg::new(key!("yukina_spend")))? {
        return Ok(());
    }
    if !ctx::gate(ctx::trigger::player_id(), bandori_std::kind::abnormal::Stop) {
        return Ok(());
    }
    ctx::plan::set_stop_at(ctx::player_pos(player_id));
    ctx::log(player_id, &Msg::new(key!("yukina_forced")));
    Ok(())
}

/// [自动]（2）「移动终点为任意"RiNG"时，获得一个火罐（上限1）」 -- the move's end
/// tile, 行动阶段 13 (`SETTLE-STAGES.md` §4 M1). `moveAfter` runs after [重叠]
/// and before any settle, for every completed move -- a 「不触发结算」 move
/// grants the pot too. `actor == owner && is_deed(tile.id)` is the condition.
fn on_move_end(player_id: i32) -> card_sdk::Asked {
    bandori_std::fire::gain(player_id, 1, &Msg::new(key!("yukina_gain")))?;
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
pub fn on_pass_kani(player_id: i32) -> card_sdk::Asked {
    on_pass(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_passed_kani(player_id: i32) -> card_sdk::Asked {
    on_passed(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_move_end_kani(player_id: i32) -> card_sdk::Asked {
    on_move_end(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn declare_cap_kani(player_id: i32) -> card_sdk::Asked {
    declare_cap(player_id)
}
