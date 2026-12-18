//! draw 1.
//!
//! 规则书（docs/rulebook/cards.json, id `PPP:Popipa`）:
//! > Popipa：
//! > [手]：
//! > 依次进行以下操作：
//! > 1. 获得1000资金，并将1张“Pipopa”加入抽卡区。
//! > 2. 抽1张卡。
//! > 3. [移除]此卡。
//!

use card_sdk::{ctx, key, CardDef, Msg, On};
use card_sdk::{para, sec, steps, CardText};

pub const POPIPA: CardDef = CardDef::new("PPP:Popipa", &[On::Play("", None, popipa)]).meta(
    &card_sdk::meta::CardMeta::new()
        .name(r#"Popipa"#)
        .raw_name(r#"Popipa"#)
        .tags(&[r#"手"#])
        .text(CardText::of(&[sec(
            r#"[手]："#,
            &[
                para(r#"依次进行以下操作："#),
                steps(&[
                    r#"获得1000资金，并将1张“Pipopa”加入抽卡区。"#,
                    r#"抽1张卡。"#,
                    r#"[移除]此卡。"#,
                ]),
            ],
        )]))
        // sheet cell B2
        .fields(&[("group", r#"Poppin' Party"#), ("owner", "")]),
);

fn popipa(player_id: i32) -> card_sdk::Asked {
    // 规则书: 「然后此卡[移除]」
    ctx::set_dest(ctx::Dest::Banished, card_sdk::abi::ZoneChangeCause::Effect);
    // 规则书: 「获得1000资金」
    ctx::gain(player_id, 1000, &Msg::new(key!("popipa_reason")))?;
    // 规则书: 「并将一张“Pipopa”加入抽牌堆」
    ctx::add_to_dest(player_id, "PPP:[衍生]Pipopa", ctx::Dest::DeckRandom, false);
    ctx::log(
        player_id,
        &Msg::new(key!("popipa_added")).player_id("who", player_id),
    );
    // 规则书: 「然后抽一张牌」
    ctx::draw(player_id, 1)?;
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn popipa_kani(player_id: i32) -> card_sdk::Asked {
    popipa(player_id)
}
