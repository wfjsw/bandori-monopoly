//! `skill:今井莉莎:慈爱女神`
//!
//! 规则书（skill sheet, 今井莉莎）:
//! > [资源]：
//! > （1）[火罐]：初始2，上限2。
//! > [自动]：
//! > （1）自己每次[经过]CiRCLE时：获得1个[火罐]。
//! > （2）自己提供的每个临时[火罐]，在提供后自己的第二次回合开始前失去。其他玩家使用自己提供的临时[火罐]时，需[支付]自己600资金；被“冲榜”类效果被动消耗时无需[支付]。
//! > [主动]：
//! > （1）自己的移动阶段前：可使用1个[火罐]，将此次移动改为[传送]到与自己[正向距离]最近的其他角色所在格子并[结算]（包括同格的其他角色；并列最近时由自己选择。同格[传送]不触发[经过]）。
//! > 此次[传送]的[结算]前，自己可选择依次进行以下操作：
//! > - 额外使用1个[火罐]。
//! > - 使与自己位于同一格子的另一名角色获得1个可超过上限的临时[火罐]。
//! > 若如此做，此次[传送]不触发任何[结算]。
//!
//! [自动]（1） is `Pass` onto CiRCLE.
//!
//! [主动]（1） is a teleport to the nearest other character (including one on
//! the same tile). Before its settle, an optional ordered pair spends one more
//! pot and grants a temporary over-cap pot to a co-located character; doing
//! both suppresses that settle. Both halves are one press; the second is
//! offered while the move is still being planned.
//!
//! [自动]（2） is the temporary pot: a counter on another player that expires at
//! this seat's second own `TurnStartBefore` after the grant and whose *use* pays
//! this seat 600. The kernel carries the provenance with the counter
//! (`fire::temp`): each grant has its own batch and countdown, [`declare_cap`]
//! ages them, and `fire::spend` charges 600 per temp pot to the provider --
//! except on a passive spend (「被“冲榜”类效果被动消耗时无需支付」), which is
//! `fire::spend_passive`.

use bandori_std::ctx::{self, plan};
use card_sdk::{key, Action, CardDef, Msg, On};

pub const LISA: CardDef = CardDef::new(
    "skill:今井莉莎:慈爱女神",
    &[
        On::Play("", Some(can_use), use_skill),
        // The expiry narrates `log.fire_temp_expired`, so the turn-start entry
        // is a visible body; the game-start one has nothing to expire.
        On::Action(Action::TurnStartBefore("card.placed", None, declare_cap)),
        On::Action(Action::DeckAtGameStart("card.placed", None, declare_cap)).silent(),
        On::Action(Action::Pass(
            "card.placed && (actor == owner && tile_is(tile.id, \"circle\"))",
            None,
            on_pass,
        )),
    ],
)
.rule()
// 「（初始2，上限2）」
.props(&[
    (bandori_std::fire::FIRE_INITIAL, 2),
    (bandori_std::fire::FIRE_CAP, 2),
]);

/// 「初始2，上限2」, and [自动]（2）'s 「在提供后自己的第二次回合开始前失去」.
/// Only this provider's `TurnStartBefore` ages its grants.
fn declare_cap(player_id: i32) -> card_sdk::Asked {
    crate::fire_pot(player_id);
    bandori_std::fire::temp::expire_owned_by(player_id);
    Ok(())
}

/// [自动]（1）「每次[经过]CiRCLE时获得1个[火罐]」.
fn on_pass(player_id: i32) -> card_sdk::Asked {
    bandori_std::fire::gain(player_id, 1, &Msg::new(key!("lisa_gain")))?;
    Ok(())
}

/// [主动]（1） 「你可以消耗一个火罐」.
fn can_use(player_id: i32) -> Option<Msg> {
    if bandori_std::ctx::skill_blocked(player_id, "") {
        return Some(Msg::new(key!("skill_blocked")));
    }
    if bandori_std::fire::get(player_id) < 1 {
        return Some(Msg::new(key!("lisa_no_fire")));
    }
    None
}

/// [主动]（1）「将此次移动变为传送到距离你正向距离最近的角色所在的格子，触发结算」.
fn use_skill(player_id: i32) -> card_sdk::Asked {
    // 「距离你正向距离最近的角色所在的格子」 -- the nearest character ahead,
    // plus any seat a `R:必然的联系（莉莎）` copy grants the waiver on
    // (「无视【距离最近】」). The pick only appears when that makes the set
    // non-singleton, so the plain path is unchanged.
    let candidates = bandori_std::nearest::skill_candidates(player_id, ctx::DistanceKind::Forward);
    let to = match candidates.len() {
        0 => return Ok(()),
        1 => ctx::player_pos(candidates[0]),
        _ => ctx::player_pos(ctx::ask_player(
            player_id,
            &Msg::new(key!("lisa_pick_title")),
            &Msg::new(key!("lisa_pick_ask")),
            &candidates,
        )?),
    };
    if to < 0 {
        return Ok(());
    }
    if !bandori_std::fire::spend_skill(player_id, 1, &Msg::new(key!("lisa_spend")))? {
        return Ok(());
    }
    plan::set_kind(card_sdk::abi::MoveKind::Teleport);
    plan::set_teleport_to(to);
    plan::set_settles(true);
    ctx::log(player_id, &Msg::new(key!("lisa_moved")).tile("tile", to));
    // 「此次[传送]的[结算]前，自己可选择依次进行以下操作：额外使用1个[火罐]；
    // 使与自己位于同一格子的另一名角色获得1个可超过上限的临时[火罐]」 --
    // offered here, before the move runs.
    if bandori_std::fire::get(player_id) < 1 {
        return Ok(());
    }
    let here: alloc::vec::Vec<i32> = (0..ctx::player_count())
        .filter(|&p| p != player_id && !ctx::player_out(p) && ctx::player_pos(p) == to)
        .collect();
    if here.is_empty() {
        return Ok(());
    }
    if !ctx::ask_yes(
        player_id,
        &Msg::new(key!("lisa_cancel_title")),
        &Msg::new(key!("lisa_cancel_ask")),
    )? {
        return Ok(());
    }
    if !bandori_std::fire::spend_skill(player_id, 1, &Msg::new(key!("lisa_spend")))? {
        return Ok(());
    }
    // 「若你这样做，此次传送不触发任何结算」
    plan::set_settles(false);
    // 「使与你在同一个格子上的另一个角色获得一个可超过上限的临时火罐」
    // The temp pot is the kernel's second declared counter (`fire::temp`),
    // not a free key (MARKERS.md §7); `grant_from` stamps this seat as its
    // provider so [自动]（2）'s 600-on-use and second-own-turn-start loss apply.
    let who = here[0];
    let got = bandori_std::fire::temp::grant_from(player_id, who, 1);
    // 效果适用 narrates the outcome: a grant that landed on the floor must not
    // read as one that took.
    if got > 0 {
        ctx::log(
            player_id,
            &Msg::new(key!("lisa_temp")).player_id("who", who),
        );
    } else {
        ctx::log(
            player_id,
            &Msg::new(key!("lisa_temp_none")).player_id("who", who),
        );
    }
    Ok(())
}

//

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
