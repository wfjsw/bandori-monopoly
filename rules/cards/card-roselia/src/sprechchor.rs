//!
//! 规则书（docs/rulebook/cards.json, id `R:Sprechchor`）:
//! > Sprechchor：
//! > 在Live House格子开始回合时：可打出此卡，依次进行以下操作：
//! > 1. [投掷]1d20。
//! > 2. 获得1000+X×120资金；X为此次[投掷]结果。
//!
use bandori_std::ctx;
use card_sdk::abi::{roll_source, RollPurpose};
use card_sdk::CardText;
use card_sdk::{key, para, sec, steps, CardDef, Msg, On};

pub const SPRECHCHOR: CardDef =
    CardDef::new("R:Sprechchor", &[On::Play("", Some(cant_play), sprechchor)])
        .props(&[(card_sdk::abi::prop::SONG, 1)])
        .meta(
            &card_sdk::meta::CardMeta::new()
                .name(r#"Sprechchor"#)
                .raw_name(r#"Sprechchor"#)
                .tags(&[])
                .text(CardText::of(&[sec(
                    r#""#,
                    &[
                        para(r#"在Live House格子开始回合时：可打出此卡，依次进行以下操作："#),
                        steps(&[
                            r#"[投掷]1d20。"#,
                            r#"获得1000+X×120资金；X为此次[投掷]结果。"#,
                        ]),
                    ],
                )]))
                // sheet cell E14
                .fields(&[("group", r#"Roselia"#), ("owner", "")]),
        );

fn cant_play(player_id: i32) -> Option<Msg> {
    // 规则书: 「开始回合时」 / 「可打出此卡」 -- the turn-start window: the main move
    // must still be available (`rules_status::move_blocked`, as `sweet_escape`).
    if let Some(reason) = rules_status::move_blocked(player_id) {
        return Some(reason);
    }
    let t = ctx::turn_start_pos(player_id);
    if t >= 0 && ctx::is_live_house_for(player_id, t) {
        return None;
    }
    Some(Msg::new(key!("sprechchor_blocked")))
}

fn sprechchor(player_id: i32) -> card_sdk::Asked {
    // 规则书: 「并投掷1d20，获得1000+X*120的资金，X为本次掷骰出目」
    // `ctx::roll` also honours a forced extreme (AG:（鸫）微小的『能做到』的事
    // 「以理论最大值或最小值结算」).
    let n = ctx::roll(player_id, 1, 20, RollPurpose::Effect, roll_source::CARD)?;
    ctx::gain(
        player_id,
        1000 + n * 120,
        &Msg::new(key!("sprechchor_reason")),
    )?;
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn sprechchor_kani(player_id: i32) -> card_sdk::Asked {
    sprechchor(player_id)
}
