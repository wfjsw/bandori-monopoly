//! after a skill teleport: park this card on a same-tile character's field, and
//!
//! 规则书（docs/rulebook/cards.json, id `R:必然的联系（莉莎）`）:
//! > 必然的联系（莉莎）：
//! > [反击]你使用技能进行[传送]后：可打出此卡，[指定]1个与你位于同一格子的角色，并将此卡放在对方的游戏区。
//! > 你对那名角色使用技能时，可以无视按[正向距离]选择最近角色的限制。你发动该效果后，将此卡放入弃卡区。
//!
//! record the placer on the instance so their skills may ignore 「距离最近」
//! when targeting that holder (`bandori_std::nearest`).
//!
//! Raised on the unified `MoveAfter` (every movement case) and discriminated
//! by cond: `move.kind == Teleport && move.by_skill` selects 「使用技能进行传送」.
//! The condition reads the POST-move position (`players_on(owner.pos, …)`).

use alloc::vec::Vec;

use bandori_std::ctx;
use card_sdk::abi::ChainKind;
use card_sdk::CardText;
use card_sdk::{key, para, sec, CardDef, Msg, On};

pub const LISA_BOND: CardDef = CardDef::new(
    "R:必然的联系（莉莎）",
    // TODO(规则书): 「后」 names no stage number (closest is stage 13
    // 「传送后在终点触发重叠」). `MoveAfter` is 「移动后」 (行动阶段 13) --
    // the move-end point every movement case raises.
    &[On::Counteract(
        &[ChainKind::MoveAfter],
        // 规则书: 「【反击】当你使用技能进行传送后，你可以打出此卡」
        "actor == owner && move.kind == Teleport && move.by_skill && players_on(owner.pos, owner) > 0",
        None,
        counteract).counter_reason(key!("lisa_bond_when"))],
).meta(&card_sdk::meta::CardMeta::new()
        .name(r#"必然的联系"#)
        .raw_name(r#"[今井莉莎]必然的联系"#)
        .tags(&[r#"反击"#])
        .text(CardText::of(&[sec(r#""#, &[para(r#"[反击]你使用技能进行[传送]后：可打出此卡，[指定]1个与你位于同一格子的角色，并将此卡放在对方的游戏区。"#), para(r#"你对那名角色使用技能时，可以无视按[正向距离]选择最近角色的限制。你发动该效果后，将此卡放入弃卡区。"#)])]))
        // sheet cell E16
        .fields(&[("group", r#"Roselia"#), ("owner", r#"今井莉莎"#)]));

fn counteract(player_id: i32) -> card_sdk::Asked {
    // `actor == owner && players_on(owner.pos, owner) > 0` is the condition.
    let candidates: Vec<i32> = ctx::players_on(ctx::player_pos(player_id), player_id);
    let who = ctx::ask_player(
        player_id,
        &Msg::new(key!("lisa_bond_ask_title")),
        &Msg::new(key!("lisa_bond_ask_text")),
        &candidates,
    )?;
    // t.index : -1`: out / exile / `ImmuneAll` / `Untargetable` / the `target` [反击]
    // window all fail the designation, and a `redirect` hook may move the hit.
    let hit = ctx::target(who);
    // The played card itself keeps the default `Dest::Graveyard` --
    // 「当你发动该效果后，此卡进入弃牌堆」.
    if let Some(who) = hit {
        let uid = ctx::place_card_at(
            who,
            "R:必然的联系（莉莎）",
            &Msg::new(key!("lisa_bond_note")).player_id("who", player_id),
        );
        // 规则书: 「你对那名角色使用技能时，可以无视按[正向距离]选择最近角色的限制」 -- the
        // waiver rides the placed instance and dies with it. `-1` = the
        // placement failed, so there is nothing to grant on.
        if uid > 0 {
            bandori_std::nearest::grant(uid, player_id);
        }
        ctx::log(
            player_id,
            &Msg::new(key!("lisa_bond_placed"))
                .player_id("who", player_id)
                .player_id("them", who),
        );
    }
    // TODO(规则书)[反击]:
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn counteract_kani(player_id: i32) -> card_sdk::Asked {
    counteract(player_id)
}
