//! 800, reveal hand + deck, a rival discards one hand card, then keep two from the deck.
//!
//! 规则书（docs/rulebook/cards.json, id `HHW:因为我一直相信着你`）:
//! > 因为我一直相信着你：
//! > 至少还有1张其他手牌时：可[消耗]800资金，依次进行以下操作：
//! > 1. 公开你的卡组与手牌。
//! > 2. 选择1名玩家，由那名玩家从你的手牌中选择1张卡，放入弃卡区。
//! > 3. 由那名玩家从你的卡组中选择2张卡，加入你的手牌。
//! > 4. 重洗你的抽卡区。
//!

use alloc::vec::Vec;

use bandori_std::ctx::{self, CardPile};
use card_sdk::CardText;
use card_sdk::{key, para, sec, steps, CardDef, Msg, On};

const ID: &str = "HHW:因为我一直相信着你";

pub const BELIEVE_YOU: CardDef = CardDef::new(
    "HHW:因为我一直相信着你",
    &[On::Play("", Some(cant_play), play)],
)
.props(&[(card_sdk::abi::prop::EST_COST, 800)])
.meta(
    &card_sdk::meta::CardMeta::new()
        .name(r#"因为我一直相信着你"#)
        .raw_name(r#"因为我一直相信着你"#)
        .tags(&[])
        .text(CardText::of(&[sec(
            r#""#,
            &[
                para(r#"至少还有1张其他手牌时：可[消耗]800资金，依次进行以下操作："#),
                steps(&[
                    r#"公开你的卡组与手牌。"#,
                    r#"选择1名玩家，由那名玩家从你的手牌中选择1张卡，放入弃卡区。"#,
                    r#"由那名玩家从你的卡组中选择2张卡，加入你的手牌。"#,
                    r#"重洗你的抽卡区。"#,
                ]),
            ],
        )]))
        // sheet cell F2
        .fields(&[("group", r#"Hello, Happy World!"#), ("owner", "")]),
);

fn cant_play(player_id: i32) -> Option<Msg> {
    // NEGATION-AUDIT V2 (settled): the **money** half is gone -- the 「[消耗]800资金」 is
    // effect content, not an activation cost. 规则书: 「至少还有1张其他手牌时」 -- a real [限] on
    // hand count, kept. The played copy is still in hand here (it leaves only after
    // `cant_play`), so drop exactly that one copy -- not every copy, which would
    // miscount a second copy of this same card as no other hand card.
    let hand = ctx::cards_in(player_id, CardPile::Hand);
    let others_in_hand = hand.len() - usize::from(hand.iter().any(|c| c == ID));
    if others_in_hand < 1 {
        return Some(Msg::new(key!("believe_you_no_hand")));
    }
    if ctx::others(player_id).is_empty() {
        return Some(Msg::new(key!("x_no_rival")));
    }
    None
}

fn play(player_id: i32) -> card_sdk::Asked {
    let paid = ctx::pay(player_id, 800, &Msg::new(key!("believe_you_pay")))?;
    // TODO(规则书)（[消耗]800资金）: the book does not gate the rest on a full payment
    // -- a short/cancelled 800 drops the whole effect (C-Q5 / CH-07 wasted flag).
    if paid < 800 {
        return Ok(());
    }
    // 公开你的卡组与手牌: the hand is published once, the whole deck turns face
    // up in a public frame (每个 turned card is a public reveal of its own).
    ctx::reveal_pile(
        player_id,
        CardPile::Hand,
        &Msg::new(key!("believe_you_reveal_hand")),
    );
    let count = ctx::deck_count(player_id);
    ctx::inspection_begin(player_id, player_id, count, true)?;
    let who = ctx::ask_player(
        player_id,
        &Msg::new(key!("believe_you_title")),
        &Msg::new(key!("believe_you_ask_who")),
        // TODO(规则书)（选择1名玩家）: 「1名玩家」 does not say another player --
        //   whether the user may choose themself is open (OPEN-HHW-BELIEVE-CHOOSER).
        &ctx::others(player_id),
    )?;
    discard_one(player_id, who)?;
    keep_two(player_id)
}

/// 「选择1名玩家，由那名玩家从你的手牌中选择1张卡，放入弃卡区」 — the chosen rival
/// picks one of the user's remaining hand cards into the discard.
///
/// Split out of [`play`] for the same reason as [`keep_two`]: the discard
/// proof runs without the pay / reveal / chooser front.
fn discard_one(player_id: i32, who: i32) -> card_sdk::Asked {
    let hand = ctx::cards_in(player_id, CardPile::Hand);
    if !hand.is_empty() {
        let ids: Vec<&str> = hand.iter().map(|c| c.as_str()).collect();
        let pick = ctx::ask_card(
            who,
            &Msg::new(key!("believe_you_title")),
            &Msg::new(key!("believe_you_ask_discard")).player_id("who", player_id),
            &ids,
        )?;
        let id = ids[pick.min(ids.len() - 1)];
        ctx::discard_from_hand(player_id, id);
        ctx::log(
            player_id,
            &Msg::new(key!("believe_you_discarded"))
                .player_id("who", who)
                .card("card", id),
        );
    }
    Ok(())
}

/// 「由那名玩家从你的卡组中选择2张卡，加入你的手牌。重洗你的抽卡区」 — take two cards
/// out of the open inspection frame, then return the leftovers and reshuffle.
///
/// Split out of [`play`] so the Kani keep proof drives the loop alone: the
/// front half (pay / reveal / discard) is proven by its own harnesses, and the
/// whole-body proof was over 5400 s in symex.
fn keep_two(player_id: i32) -> card_sdk::Asked {
    for k in 0..2 {
        let deck = ctx::cards_in(player_id, CardPile::Inspection);
        if deck.is_empty() {
            break;
        }
        let ids: Vec<&str> = deck.iter().map(|c| c.as_str()).collect();
        let pick = ctx::ask_card(
            player_id,
            &Msg::new(key!("believe_you_title")),
            &Msg::new(key!("believe_you_ask_deck")).i("n", k as i64 + 1),
            &ids,
        )?;
        let id = ids[pick.min(ids.len() - 1)];
        if ctx::move_to_pile(player_id, id, CardPile::Inspection, ctx::Dest::Hand) {
            ctx::log(
                player_id,
                &Msg::new(key!("believe_you_kept")).card("card", id),
            );
        }
    }
    // The leftovers go back in their revealed order, then the whole pile is
    // reshuffled (重洗你的抽卡区).
    ctx::inspection_end(player_id, false);
    // `shuffle_into_deck` (both flags off) shuffles the pile in place and raises
    // `reshuffled` on commit; the old take/`DeckRandom` loop let an emptied deck
    // refill from the discard and raised no hook at all on an empty pile.
    ctx::shuffle_into_deck(player_id, false, false);
    if ctx::deck_count(player_id) > 0 {
        ctx::log(
            player_id,
            &Msg::new(key!("believe_you_shuffled")).player_id("who", player_id),
        );
    }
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

/// The keep-two half alone: the pay / reveal / discard front is outside, so
/// the loop can be proven without re-running the whole body.
#[cfg(kani)]
#[inline(always)]
pub fn keep_two_kani(player_id: i32) -> card_sdk::Asked {
    keep_two(player_id)
}

/// The discard half alone: the front is outside, and `who` is the chooser the
/// caller already picked.
#[cfg(kani)]
#[inline(always)]
pub fn discard_one_kani(player_id: i32, who: i32) -> card_sdk::Asked {
    discard_one(player_id, who)
}
