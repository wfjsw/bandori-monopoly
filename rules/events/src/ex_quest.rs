//! `event:EX任务挑战` -- 事件卡「EX任务挑战」（中立事件 A10）.
//!
//! 事件文本（`CardMeta` beside the rule body, id `EX任务挑战`）:
//! > 抽出此卡的玩家投掷1d4并记录结果和26相加为X，然后所有玩家各自投掷3d20，结果至少为X的玩家可选择更换角色皮肤（技能相同）。

use alloc::vec::Vec;

use bandori_std::ctx;
use card_sdk::CardText;
use card_sdk::{CardDef, Msg, On};

use crate::util::{all_players, roll};

pub const EX_QUEST: CardDef = CardDef::new("event:EX任务挑战", &[On::Play("", None, play)]).rule()
        .meta(&card_sdk::meta::CardMeta::new()
            .name(r#"EX任务挑战"#)
            .text(CardText::para(r#"抽出此卡的玩家投掷1d4并记录结果和26相加为X，然后所有玩家各自投掷3d20，结果至少为X的玩家可选择更换角色皮肤（技能相同）。"#))
            // sheet cell A10
            .derived(false));

/// 规则书: 「抽出此卡的玩家投掷1d4并记录结果和26相加为X」 -- X = 26 + 1d4
/// (27..=30), rolled by the drawer as a bare `ctx::roll` (no [反击] window).
fn play(player_id: i32) -> card_sdk::Asked {
    let x = 26 + roll(player_id, 1, 4)?;
    ctx::log(
        player_id,
        &Msg::new("log.event.ex_quest_x")
            .player_id("who", player_id)
            .i("n", x as i64),
    );

    // 规则书: 「然后所有玩家各自投掷3d20，结果至少为X的玩家可选择更换角色
    // 皮肤（技能相同）」 -- each player rolls 3d20; a face >= X is eligible.
    for &p in &all_players() {
        let face = roll(p, 3, 20)?;
        ctx::log(
            player_id,
            &Msg::new("log.event.dice")
                .player_id("who", p)
                .i("n", face as i64),
        );
        if face < x {
            continue;
        }
        // 「可选择更换角色皮肤（技能相同）」 -- a cosmetic swap only: the
        // personas sharing `p`'s base character (`ctx::persona_skins`), with
        // a 「不换」 first option. The swap writes the persona name and keeps
        // the bound skills (「技能相同」).
        let skins = ctx::persona_skins(p);
        if skins.is_empty() {
            continue;
        }
        let mut options: Vec<Msg> = Vec::with_capacity(skins.len() + 1);
        options.push(Msg::new("ask.skip"));
        for s in &skins {
            options.push(Msg::new("ask.skinOption").chara("name", s));
        }
        let pick = ctx::ask_choice(
            p,
            &Msg::new("log.event.ex_quest_skin_title").player_id("who", p),
            &Msg::new("log.event.ex_quest_skin_ask"),
            &options,
        )?;
        if pick == 0 {
            continue;
        }
        let skin = &skins[(pick - 1).min(skins.len() - 1)];
        ctx::set_persona(p, skin);
        ctx::log(
            player_id,
            &Msg::new("log.event.ex_quest_skin")
                .player_id("who", p)
                .chara("name", skin),
        );
    }
    Ok(())
}

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn play_kani(player_id: i32) -> card_sdk::Asked {
    play(player_id)
}
