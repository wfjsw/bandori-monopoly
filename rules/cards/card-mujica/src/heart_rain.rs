//! A roll ≤3 grants 2 stay layers (not 1+2), 4-12 grants 1. The grant is
//!
//! 规则书（docs/rulebook/cards.json, id `Mujica:心の雨`）:
//! > 心の雨：
//! > 使你前方20格内的所有玩家各自[投掷]1d20，并根据各自的结果获得对应效果：
//! > - 结果小于等于3：获得2层[停留]。
//! > - 结果大于3且小于等于12：获得1层[停留]。
//! > 若未能使任何玩家获得[停留]，自己获得1层[眩晕]，并获得1000资金。
//!
//! `rules_status::stay::add`, which the abnormal [反击] window / guard /
//! untargetable / immune gate can refuse and write no layer, so "granted" and
//! "gained" do not coincide; the fallback keys off layers that actually landed.

use card_sdk::abi::{roll_source, RollPurpose};
use card_sdk::CardText;
use card_sdk::{ctx, key, para, sec, CardDef, Msg, On};

pub const HEART_RAIN: CardDef = CardDef::new("Mujica:心の雨", &[On::Play("", None, heart_rain)])
    .meta(
        &card_sdk::meta::CardMeta::new()
            .name(r#"心の雨"#)
            .raw_name(r#"心の雨"#)
            .tags(&[])
            .text(CardText::of(&[sec(
                r#""#,
                &[
                    para(
                        r#"使你前方20格内的所有玩家各自[投掷]1d20，并根据各自的结果获得对应效果："#,
                    ),
                    para(r#"- 结果小于等于3：获得2层[停留]。"#),
                    para(r#"- 结果大于3且小于等于12：获得1层[停留]。"#),
                    para(r#"若未能使任何玩家获得[停留]，自己获得1层[眩晕]，并获得1000资金。"#),
                ],
            )]))
            // sheet cell J10
            .fields(&[("group", r#"Ave Mujica"#), ("owner", "")]),
    );

fn heart_rain(player_id: i32) -> card_sdk::Asked {
    let me = ctx::player_pos(player_id);
    let mut any_stay = false;
    for p in ctx::others(player_id) {
        let ahead = ctx::tile_forward(me, ctx::player_pos(p));
        if !(1..=20).contains(&ahead) {
            continue;
        }
        // 规则书: 「各自骰1d20」
        let roll = ctx::roll(p, 1, 20, RollPurpose::Effect, roll_source::CARD)?;
        // 规则书: 「骰点小于等于12的玩家获得一层[停留]，小于等于3的玩家变为获得2层[停留]」
        let layers = if roll <= 3 {
            2
        } else if roll <= 12 {
            1
        } else {
            0
        };
        if layers > 0 {
            // 规则书: 「若未能使任何玩家获得[停留]」 -- a refused grant (cancelled
            // abnormal window / guard / untargetable / immune) writes no layer and
            // is not 「获得」; only a layer that actually landed counts.
            let before = rules_status::stay::get(p);
            rules_status::stay::add(p, layers);
            if rules_status::stay::get(p) > before {
                any_stay = true;
            }
        }
    }
    // 规则书: 「若未能使任何玩家获得[停留]，自身获得一层[晕眩]并获得1000资金」
    if !any_stay {
        ctx::log(
            player_id,
            &Msg::new(key!("heart_rain_fallback")).player_id("who", player_id),
        );
        rules_status::stun::add(player_id, 1);
        // 规则书 49: the fresh 晕眩 also bars 收款, so this body's own gain is
        // cancelled by 「无法收付款」 (it covers 获得 as well).
        if ctx::can_pay(player_id) {
            ctx::gain(player_id, 1000, &Msg::new(key!("heart_rain_reason")))?;
        }
    }
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn heart_rain_kani(player_id: i32) -> card_sdk::Asked {
    heart_rain(player_id)
}
