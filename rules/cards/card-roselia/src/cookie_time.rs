//! whole discard pile back into the deck and gain 500 per returned card.
//!
//! 规则书（docs/rulebook/cards.json, id `R:曲奇时间`）:
//! > 曲奇时间：
//! > 依次进行以下操作：
//! > 1. 将自己弃卡区的全部卡返回抽卡区，并洗切。
//! > 2. 获得500×X资金；X为上述操作返回的卡的总数。
//!

use bandori_std::ctx;
use card_sdk::CardText;
use card_sdk::{key, para, sec, steps, CardDef, Msg, On};

pub const COOKIE_TIME: CardDef = CardDef::new("R:曲奇时间", &[On::Play("", Some(cant_play), play)])
    .meta(
        &card_sdk::meta::CardMeta::new()
            .name(r#"曲奇时间"#)
            .raw_name(r#"曲奇时间"#)
            .tags(&[])
            .text(CardText::of(&[sec(
                r#""#,
                &[
                    para(r#"依次进行以下操作："#),
                    steps(&[
                        r#"将自己弃卡区的全部卡返回抽卡区，并洗切。"#,
                        r#"获得500×X资金；X为上述操作返回的卡的总数。"#,
                    ]),
                ],
            )]))
            // sheet cell E5
            .fields(&[("group", r#"Roselia"#), ("owner", "")]),
    );

fn cant_play(player_id: i32) -> Option<Msg> {
    // TODO(规则书)（将自己弃牌堆的卡全部返回抽牌堆并洗切）:
    if ctx::discard_size(player_id) == 0 {
        return Some(Msg::new(key!("cookie_time_no_discard")));
    }
    None
}

fn play(player_id: i32) -> card_sdk::Asked {
    let x = ctx::discard_size(player_id);
    // The played card is already out of the hand; the engine discards it only
    // after this effect resolves, so it is not part of this shuffle or payout.
    ctx::shuffle_into_deck(player_id, false, true);
    ctx::log(
        player_id,
        &Msg::new(key!("cookie_time_shuffle"))
            .player_id("who", player_id)
            .i("n", x as i64),
    );
    // 规则书: 「获得500*X资金，X为返回卡的总数」
    ctx::gain(player_id, 500 * x, &Msg::new(key!("cookie_time_reason")))?;
    // TODO(规则书)（并洗切）: 规则书: 「并洗切」 -- `shuffle_into_deck` does the shuffle and raises
    // `reshuffled` from the host on commit; listener cards declare
    // `On::Action(&[ActionKind::Reshuffled], "", Some(...))` and get the
    // notification without any card-side raise.
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn play_kani(player_id: i32) -> card_sdk::Asked {
    play(player_id)
}
