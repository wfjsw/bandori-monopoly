//!
//!
//! 规则书（docs/rulebook/cards.json, id `AG:Y.O.L.O`）:
//! > Y.O.L.O：
//! > 你的任意[投掷]结果结算前：打出此卡，并[投掷]1d4，使原[投掷]结果增加此次1d4的结果。
//!
//! Sheet 2026-10-06 新卡组卡 C3: 「你的**任意**掷骰结算前」 (was 「你的掷骰
//! 结算前」) -- any of the user's rolls, not only the main move roll.

use bandori_std::ctx::{self, trigger};
use card_sdk::abi::{roll_source, ChainKind, RollPurpose};
use card_sdk::CardText;
use card_sdk::{key, CardDef, Msg, On};

pub const YOLO: CardDef = CardDef::new(
    "AG:Y.O.L.O",
    // G4: the two trigger kinds below are the category; `mine` + the
    // settled-roll clause are the condition. Residual guard deleted.
    // 规则书: 「你的任意[投掷]结果结算前：打出此卡」
    &[On::Counteract(
        &[ChainKind::DiceRollBefore, ChainKind::DiceRollResult],
        "actor == owner && (move.roll != null || value >= 0)",
        None,
        counteract,
    )],
)
.props(&[
    (card_sdk::abi::prop::SONG, 1),
    (card_sdk::abi::prop::RANGE_CARD, 1),
])
.meta(
    &card_sdk::meta::CardMeta::new()
        .name(r#"Y.O.L.O"#)
        .raw_name(r#"Y.O.L.O"#)
        .tags(&[])
        .text(CardText::para(
            r#"你的任意[投掷]结果结算前：打出此卡，并[投掷]1d4，使原[投掷]结果增加此次1d4的结果。"#,
        ))
        // sheet cell C3
        .fields(&[("group", r#"Afterglow"#), ("owner", "")]),
);

fn counteract(player_id: i32) -> card_sdk::Asked {
    // The 1d4 is the amount this effect *adds*, not a fresh game roll to
    // answer -- windowless (`roll_direct`), matching the old `ctx::roll`.
    // Opening 「掷骰结算前」 here nests this same counteract (and Eve's) on the
    // boost and double-applies them (cross_move `m03_eve_then_yolo`).
    // Still honours a forced extreme (「以理论最大值或最小值结算」).
    // 规则书: 「使原[投掷]结果增加此次1d4的结果」
    // TODO(规则书)（使原[投掷]结果增加此次1d4的结果）: the cell does not say whether a face
    // another effect already fixed still takes the +1d4 -- we add anyway (the
    // 「固定」 vs additive ruling is open, BACKLOG MOVE-02); `starry_night` /
    // `eve` refuse over a fixed face.
    let before = trigger::move_roll().unwrap_or_else(|| trigger::value().max(0));
    let n = ctx::roll_direct(player_id, 1, 4, RollPurpose::Effect, roll_source::CARD)?;
    trigger::set_move_roll(before + n);
    ctx::log(
        player_id,
        &Msg::new(key!("yolo_boost"))
            .player_id("who", trigger::player_id())
            .i("n", n as i64)
            .i("total", (before + n) as i64),
    );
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
