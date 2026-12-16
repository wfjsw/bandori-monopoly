//! `skill:Pastel✽Palettes:与偶像一起`
//!
//! 规则书（band sheet, Pastel✽Palettes）:
//! > [资源]：
//! > （1）此卡的[奇迹水晶]：上限10。
//! > [自动]：
//! > （1）游戏开始时：所有非Pastel✽Palettes角色获得1个反面[P✽P粉丝]。场上有多张Pastel✽Palettes乐队卡时，此效果不重复发动。
//! > （2）自己因任意原因受到“将X个反面[P✽P粉丝]变正”的效果，且X大于自己拥有的反面[P✽P粉丝]数量时：为此卡添加等于溢出数量的[奇迹水晶]。
//! > （3）自己[经过]CiRCLE时不获得[CiRCLE奖励]。
//! > （4）自己的回合开始时：为此卡添加1个[奇迹水晶]。
//! > [主动]：
//! > （1）自己的回合开始时：可选择使用此卡的5个[奇迹水晶]，然后自己[抽卡]1张。
//!
//! Fan markers live in the per-player state dict ([`crate::fans`]), owned by
//! the standing `mark:pp_fans` host (MARKERS.md §7). Clause （2） is an
//! `On::Action` listener on [`bandori_std::kind::FansFlip`] (「…时」 state
//! clause = event handler), filtered to its own owner seat (「你…受到」).

use crate::fans;
use bandori_std::ctx;
use bandori_std::kind::Actions;
use card_sdk::{key, Action, CardDef, Msg, On};

const ID: &str = "skill:Pastel✽Palettes:与偶像一起";

pub const PASTEL: CardDef = CardDef::new(
    ID,
    &[
        On::Action(Action::DeckAtGameStart("card.placed", None, at_start)),
        On::Action(Action::TurnStartBefore(
            "card.placed && (actor == owner)",
            None,
            at_turn_start,
        )),
        // （2） overflow crystals. `FansFlip` is raised with the effect's X
        // before the dict writes, so `fans::down` is still the pre-flip count.
        // 「你」 is this card's owner (`actor == owner`).
        On::Action(Actions::FansFlip(
            "card.placed && (actor == owner)",
            None,
            on_fans_flip,
        )),
    ],
)
.rule();

/// （1）「游戏开始时非Pastel✽Palettes角色获得1个反面[P✽P粉丝]（如有场上有多张
/// Pastel✽Palettes乐队卡时此效果不重复发动）」 -- the band card's own game-start
/// clause; it hits every non-Pastel✽Palettes character on the board, not just
/// the card's owner.
///
/// The exclusion test 「非Pastel✽Palettes**角色**」 is the **character's** group
/// (where the face puts it). The 「多张…**乐队卡**时此效果不重复发动」 dedupe
/// lives on the `mark:pp_fans` host ([`fans::initial_grant_once`]) -- creation
/// is once-per-match, not once-per-instance (MARKERS.md §4.5 / §7).
fn at_start(_player_id: i32) -> card_sdk::Asked {
    let _ = fans::initial_grant_once("Pastel✽Palettes")?;
    Ok(())
}

/// （3）「[经过]CiRCLE时不获得[CiRCLE奖励]」 and （4）「回合开始时此卡添加1个
/// [奇迹水晶]…」. （3） is `prop::NO_REWARD` on this instance (`docs/TILES.md`)
/// -- the source owns the arming and the disarming, and the CiRCLE-reward step
/// reads it off the passing player's field. Set every turn start so the prop
/// tracks the card's presence.
fn at_turn_start(player_id: i32) -> card_sdk::Asked {
    ctx::set_prop(card_sdk::abi::prop::NO_REWARD, 1);
    ctx::add_crystals(1, i32::MAX)?;
    if crate::cover_crystals(player_id) < 5 {
        return Ok(());
    }
    if !ctx::ask_yes(
        player_id,
        &Msg::new(key!("pastel_title")),
        &Msg::new(key!("pastel_draw")),
    )? {
        return Ok(());
    }
    crate::spend_crystals(player_id, 5)?;
    ctx::draw(player_id, 1)?;
    Ok(())
}

/// [自动]（2）「自己因任意原因受到“将X个反面[P✽P粉丝]变正”的效果，且X大于自己拥有的
/// 反面[P✽P粉丝]数量时：为此卡添加等于溢出数量的[奇迹水晶]」 --
/// `trigger::value()` is the effect's intended X; `fans::down` is still the
/// pre-flip count (the raise happens before the dict writes).
///
/// 「最多10个」 caps this card's **TOTAL** crystals at 10 (user ruling
/// 2026-10-17), not the overflow amount: grant `X - down`, clamped by the
/// room left under 10. A pile already at/over 10 (clause （4）'s uncapped
/// tick can overshoot) gets nothing — never force-reduce.
fn on_fans_flip(player_id: i32) -> card_sdk::Asked {
    let x = ctx::trigger::value();
    let down = fans::down(player_id);
    if x <= down {
        return Ok(());
    }
    let before = ctx::crystals();
    if before >= 10 {
        return Ok(());
    }
    let after = ctx::add_crystals(x - down, 10)?;
    let added = after - before;
    if added <= 0 {
        return Ok(());
    }
    // Log the amount actually added (clamped by the total-10 cap), not the
    // requested overflow.
    ctx::log(
        player_id,
        &Msg::new(key!("pastel_over")).i("n", added as i64),
    );
    Ok(())
}

/// Roster band row for this band skill (ABI v63).
pub const BAND: bandori_std::roster::GroupDef =
bandori_std::roster::GroupDef::new(r#"Pastel✽Palettes"#)
    .short_name(r#"PP"#)
    .color(r#"#33DDAA"#)
    .skill(r#"与偶像一起"#)
    .text(r#"[资源]：
（1）此卡的[奇迹水晶]：上限10。
[自动]：
（1）游戏开始时：所有非Pastel✽Palettes角色获得1个反面[P✽P粉丝]。场上有多张Pastel✽Palettes乐队卡时，此效果不重复发动。
（2）自己因任意原因受到“将X个反面[P✽P粉丝]变正”的效果，且X大于自己拥有的反面[P✽P粉丝]数量时：为此卡添加等于溢出数量的[奇迹水晶]。
（3）自己[经过]CiRCLE时不获得[CiRCLE奖励]。
（4）自己的回合开始时：为此卡添加1个[奇迹水晶]。
[主动]：
（1）自己的回合开始时：可选择使用此卡的5个[奇迹水晶]，然后自己[抽卡]1张。"#)
    .logo(r#"004"#);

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
pub fn at_turn_start_kani(player_id: i32) -> card_sdk::Asked {
    at_turn_start(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_fans_flip_kani(player_id: i32) -> card_sdk::Asked {
    on_fans_flip(player_id)
}
