//! `skill:白金燐子:即使1cm也要前进`
//!
//! 规则书（skill sheet, 白金燐子）:
//! > [资源]：
//! > （1）[火罐]：初始3，上限3。
//! > [自动]：
//! > （1）自己每次[经过]CiRCLE时：获得3个[火罐]。
//! > [主动]：
//! > （1）使用X个[火罐]，获得一层[霸体]状态，并立刻进入移动阶段，进行固定为X×6格的移动。此技能在正常状态或[眩晕]状态下均可使用。
//! > [霸体]状态：不受[异常移动效果]影响，回合结束时移除该状态。
//!
//! [自动]（1） is `Pass` onto CiRCLE, three pots at a time.
//!
//! [主动]（1） has three parts and they are all one press: spend X, pin the face at
//! `X*6`, and arm the move against abnormal movement. 「固定」 is the fixed roll
//! the move plan already carries; 「不受异常移动效果影响」 is `unstoppable`,
//! which the abnormal gate already reads.
//!
//! 「此技能可以正常使用或在[晕眩]状态下使用」 is a *play waiver*: a stunned
//! player may press this. The engine's generic stun gate (`Gate::Act` /
//! `cannot_play`) refuses every action while stunned; `prop::PLAYABLE_STUNNED`
//! is the documented exception (the same waiver 壱雫空 carries).

use bandori_std::ctx::{self, plan, state};
use bandori_std::state_key;
use card_sdk::abi::roll_source;
use card_sdk::{key, Action, CardDef, Msg, On};

/// This turn's `turn_key` once the press has run its move. A pause inside the
/// walk replays this body; the stored key keeps the replay from walking again.
const MOVED_THIS_TURN: &str = "skill.rinkoGeo.movedThisTurn";

pub const RINKO: CardDef = CardDef::new(
    "skill:白金燐子:即使1cm也要前进",
    &[
        On::Play("", Some(can_use), use_skill),
        On::Action(Action::TurnStartBefore("card.placed", None, declare_cap)).silent(),
        On::Action(Action::DeckAtGameStart("card.placed", None, declare_cap)).silent(),
        On::Action(Action::Pass(
            "card.placed && (actor == owner && tile_is(tile.id, \"circle\"))",
            None,
            on_pass,
        )),
    ],
)
.rule()
// 规则书: 「此技能可以正常使用或在[晕眩]状态下使用」 -- skip the stun gate
// (`bandori_std::prop::PLAYABLE_STUNNED`, the same waiver 壱雫空 carries).
// 「（初始3，上限3）」
.props(&[
    (bandori_std::fire::FIRE_INITIAL, 3),
    (bandori_std::fire::FIRE_CAP, 3),
    (bandori_std::prop::PLAYABLE_STUNNED, 1),
]);

/// 「初始3，上限3」.
fn declare_cap(player_id: i32) -> card_sdk::Asked {
    crate::fire_pot(player_id);
    Ok(())
}

/// [自动]（1）「每次[经过]CiRCLE时获得三个[火罐]」.
fn on_pass(player_id: i32) -> card_sdk::Asked {
    bandori_std::fire::gain(player_id, 3, &Msg::new(key!("rinko_gain")))?;
    Ok(())
}

/// [主动]（1） 「你可以在移动掷骰前消耗X个[火罐]」 -- X is what the player holds.
fn can_use(player_id: i32) -> Option<Msg> {
    if bandori_std::ctx::skill_blocked(player_id, "") {
        return Some(Msg::new(key!("skill_blocked")));
    }
    if bandori_std::fire::get(player_id) < 1 {
        return Some(Msg::new(key!("rinko_no_fire")));
    }
    // 「可在[晕眩]状态下使用」 is `prop::PLAYABLE_STUNNED` on this CardDef;
    // the engine's stun gate reads it before this body runs.
    None
}

/// [主动]（1）「使这回合移动掷骰的结果固定为X*6。本次移动不受异常移动效果影响」.
fn use_skill(player_id: i32) -> card_sdk::Asked {
    let have = bandori_std::fire::get(player_id);
    if have < 1 {
        return Ok(());
    }
    let x = ctx::ask_number(
        player_id,
        &Msg::new(key!("rinko_title")),
        &Msg::new(key!("rinko_ask")),
        1,
        have,
    )?;
    if x < 1 || !bandori_std::fire::spend_skill(player_id, x, &Msg::new(key!("rinko_spend")))? {
        return Ok(());
    }
    // 「固定为X*6」 -- `set_settles(true)` so the landing settles whichever arm
    // below walks the pinned face. The plan's dice terms stay: another
    // effect's die (都筑诗船's −1d6) folds onto the pinned face.
    plan::set_settles(true);
    // 「获得一层[霸体]状态」 -- [霸体] is the `UNSTOPPABLE` alias: 「不受[异常
    // 移动效果]影响，回合结束时移除该状态」. The companion layer closes the
    // stay half of the move gate, and the generic walk-exempt flag cancels the
    // immobile clamp for this walk.
    state::add(player_id, state_key::UNSTOPPABLE, 1);
    bandori_std::status::declare_companion(player_id, state_key::UNSTOPPABLE);
    state::set_expires(player_id, state_key::UNSTOPPABLE, ctx::state::TURN_END);
    state::set(player_id, "moveExempt", 1);
    state::set_expires(player_id, "moveExempt", ctx::state::TURN_END);
    ctx::log(
        player_id,
        &Msg::new(key!("rinko_fixed")).i("n", (x * 6) as i64),
    );
    // 「并立刻进入移动阶段，进行固定为X×6格的移动」 -- the face is pinned and
    // normally the press runs the move (`run_planned_move` marks `MainMoved`,
    // so no later main move). The pin is a *face*, not a step count, so a
    // dice term another effect adds (都筑诗船's −1d6) still lands on it.
    // While the seat cannot move (stun / exile) the move gate is read against
    // the committed world, which the pause discards the fresh [霸体] write
    // from; there the ordinary roll walks the pinned face instead.
    ctx::set_fixed_roll(x * 6, roll_source::SKILL);
    let cannot_move = ctx::state::get(player_id, state_key::STUN) > 0
        || ctx::state::get(player_id, state_key::EXILE) > 0;
    // A pause inside the walk replays this body; the per-turn latch keeps the
    // replay from starting a second move (`plan::claim` does not survive the
    // plan copy).
    if !cannot_move && ctx::slot(player_id, MOVED_THIS_TURN) != ctx::turn_key() {
        ctx::set_slot(player_id, MOVED_THIS_TURN, ctx::turn_key());
        ctx::run_planned_move(player_id);
    }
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
