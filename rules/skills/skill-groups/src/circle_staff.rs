//! `skill:CiRCLE:后勤人员的努力`
//!
//! 规则书（band sheet, CiRCLE）:
//! > [自动]：
//! > （1）自己的卡组只能加入“通用”卡。
//! > [主动]：
//! > （1）自己打出的“通用”卡生效时：可额外弃1张卡，使打出的那张卡的[手]效果中1个数字变为原本的2倍。将卡加入卡组的效果不适用。
//!
//! [主动]（1） is the press: it rides the play of a 「通用」 card, so it is offered as
//! that card's effect runs. 「[手]效果中1个数字」 is `ctx::n(k, value)` -- the
//! play's own numbers are already tagged for a doubling to target.

use bandori_std::ctx::{self, CardPile};
use card_sdk::{key, Action, CardDef, Msg, On};

pub const CIRCLE_STAFF: CardDef = CardDef::new(
    "skill:CiRCLE:后勤人员的努力",
    // 「自己打出的“通用”卡生效时」 -- the pre-effect `card` hook, not the
    // post-effect `cardPlayed`: `set_play_doubled` has to land before the
    // card's body reads `ctx::n`.
    // 「自己打出的“通用”卡生效时：可额外弃1张卡」 -- the offer exists only
    // for a 通用 card and with something to discard. Prefix is a residual
    // (string match on the played id); hand size is CEL.
    &[On::Action(Action::Card(
        "card.placed && (actor == owner && hand(owner) >= 1)",
        Some(is_general_card),
        on_played,
    ))],
)
.rule();

/// Residual guard for [`on_played`]: the played card is a 通用 one (a card's
/// band is the prefix of its id). String match, outside the CEL schema.
fn is_general_card(_player_id: i32) -> bool {
    ctx::trigger::cards()
        .into_iter()
        .next()
        .is_some_and(|id| id.as_str().starts_with("G:") || id.as_str().starts_with("通用"))
}

/// [主动]（1）「自己打出的“通用”卡生效时：可额外弃1张卡，使打出的那张卡的[手]效果中
/// 1个数字变为原本的2倍」.
/// Applicability is `hand(owner) >= 1` + `is_general_card`.
fn on_played(player_id: i32) -> card_sdk::Asked {
    let Some(id) = ctx::trigger::cards().into_iter().next() else {
        return Ok(());
    };
    if !ctx::ask_yes(
        player_id,
        &Msg::new(key!("circle_staff_title")),
        &Msg::new(key!("circle_staff_ask")).card("card", id.as_str()),
    )? {
        return Ok(());
    }
    // 「可额外弃1张卡」
    let hand = ctx::cards_in(player_id, CardPile::Hand);
    let Some(dump) = hand.into_iter().next() else {
        return Ok(());
    };
    ctx::discard_from_hand(player_id, dump.as_str());
    // 「使打出的那张卡的[手]效果中1个数字变为原本的2倍」 -- `ctx::n(k, value)` reads
    // the doubling from the play context; `k` is the number's index in the card's
    // own text, so the player names which one.
    let k = ctx::ask_number(
        player_id,
        &Msg::new(key!("circle_staff_title")),
        &Msg::new(key!("circle_staff_which")),
        1,
        9,
    )?;
    ctx::set_play_doubled(k);
    ctx::log(
        player_id,
        &Msg::new(key!("circle_staff_doubled"))
            .card("card", id.as_str())
            .card("dump", dump.as_str()),
    );
    Ok(())
}

// [自动]（1）「自己的卡组只能加入“通用”卡」 is the roster band trait `generalOnly`
// (this row, below) read by `game_core::deck::cant_play`: a deck may hold only
// `通用`-group cards, the character's own exclusives included.
//
// [主动]（1）'s 「将卡加入卡组的效果不适用」 -- a deck-insert number is still a
// legal answer to the doubling offer but stays undoubled. The card's own insert
// site tags it with `ctx::n_deck` (see `通用:GREAT`), which consumes the armed
// slot without doubling.

/// Roster band row for this band skill (ABI v63).
pub const BAND: bandori_std::roster::GroupDef =
bandori_std::roster::GroupDef::new(r#"CiRCLE"#)
    // [自动]（1）「自己的卡组只能加入“通用”卡」
    .general_only(true)
    .short_name(r#"CiRCLE"#)
    .color(r#"#E6004E"#)
    .skill(r#"后勤人员的努力"#)
    .text(r#"[自动]：
（1）自己的卡组只能加入“通用”卡。
[主动]：
（1）自己打出的“通用”卡生效时：可额外弃1张卡，使打出的那张卡的[手]效果中1个数字变为原本的2倍。将卡加入卡组的效果不适用。"#)
    .logo("");

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn on_played_kani(player_id: i32) -> card_sdk::Asked {
    on_played(player_id)
}
