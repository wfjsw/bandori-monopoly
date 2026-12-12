//! `tile:edogawa` -- 江户川乐器店's [结算].
//!
//! 规则书（data/rules.txt, 「基础[结算]规则」, line 95）:
//! > · CiRCLE和江户川乐器店的[结算]是：抽取一张手卡。
//!
//! One draw, nothing else. C-Q16: CiRCLE and 江户川乐器店 are fully
//! independent, each using its own complete text. CiRCLE's extra 「[经过]」
//! reward (line 96) belongs only to `tile:circle`; it is not borrowed here.

use bandori_std::ctx;
use card_sdk::abi::text_slot;
use card_sdk::{CardDef, Msg, On};

pub const EDOGAWA: CardDef = CardDef::new(
    "tile:edogawa",
    &[On::Settle("", None, settle).texts(&[(text_slot::SETTLE, "", "deed.note.draw")])],
)
.board_role("tile");

/// 规则书: 「江户川乐器店的[结算]是：抽取一张手卡。」
fn settle(player_id: i32) -> card_sdk::Asked {
    let at = ctx::self_tile().unwrap_or(-1);
    ctx::log(
        player_id,
        &Msg::new("log.land_draw")
            .player_id("who", player_id)
            .tile("tile", at),
    );
    ctx::draw(player_id, 1)?;
    Ok(())
}

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn settle_kani(player_id: i32) -> card_sdk::Asked {
    settle(player_id)
}
