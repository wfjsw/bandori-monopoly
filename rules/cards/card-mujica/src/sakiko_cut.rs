//! mortgage your best deed, discard a hand card, teleport with settle as main move.
//!
//! 规则书（docs/rulebook/cards.json, id `Mujica:（祥子）斩断留恋，忘却一切`）:
//! > （祥子）斩断留恋，忘却一切：
//! > 抵押1张你拥有且未抵押的最贵地契，并弃置1张手牌；若无手牌，改为弃掉下一张抽到的卡。然后依次进行以下操作：
//! > 1. 立刻[传送]至任意可购买或已拥有的格子。
//! > 2. 进行[结算]。
//! > 此次[传送]作为你的[主要移动]。
//! > 若此卡直接从抽卡区打出，你可不弃置手牌发动，或选择不发动此卡。
//!

use bandori_std::ctx::{self, CardPile};
use card_sdk::CardText;
use card_sdk::{key, para, sec, steps, CardDef, Msg, On};

pub const SAKIKO_CUT: CardDef = CardDef::new(
    "Mujica:（祥子）斩断留恋，忘却一切",
    &[On::Play("", Some(cant_play), sakiko_cut)],
).meta(&card_sdk::meta::CardMeta::new()
        .name(r#"斩断留恋，忘却一切"#)
        .raw_name(r#"[丰川祥子]斩断留恋，忘却一切"#)
        .tags(&[])
        .text(CardText::of(&[sec(r#""#, &[para(r#"抵押1张你拥有且未抵押的最贵地契，并弃置1张手牌；若无手牌，改为弃掉下一张抽到的卡。然后依次进行以下操作："#), steps(&[r#"立刻[传送]至任意可购买或已拥有的格子。"#, r#"进行[结算]。"#]), para(r#"此次[传送]作为你的[主要移动]。"#), para(r#"若此卡直接从抽卡区打出，你可不弃置手牌发动，或选择不发动此卡。"#)])]))
        // sheet cell J9
        .fields(&[("group", r#"Ave Mujica"#), ("owner", r#"丰川祥子"#)]));

fn mortgageable(player_id: i32) -> alloc::vec::Vec<i32> {
    // 规则书: 「抵押一张你拥有且未抵押的最贵地契」 -- owned ∧ buyable, a deed
    // that can be mortgaged (`NO_MORTGAGE` excludes any specifically barred
    // deed; C-Q15 leaves RiNG eligible) ∧ not already mortgaged.
    ctx::owned_tiles(player_id)
        .into_iter()
        .filter(|&t| {
            ctx::is_buyable(t)
                && ctx::tile_prop(t, card_sdk::abi::prop::NO_MORTGAGE) == 0
                && !ctx::mortgaged_of(t)
        })
        .collect()
}

fn cant_play(player_id: i32) -> Option<Msg> {
    if mortgageable(player_id).is_empty() {
        return Some(Msg::new(key!("x_no_mortgageable")));
    }
    rules_status::move_blocked(player_id)
}

fn sakiko_cut(player_id: i32) -> card_sdk::Asked {
    // 规则书: 「若直接从抽牌堆打出，可不弃置手牌发动，或选择不发动此卡」 --
    // `ctx::play_from_hand()` names the play's origin (`false` when the card
    // came off the draw pile, e.g. the 状态2 auto-play). A deck play gets the
    // explicit decline; a yes activates without a discard.
    let mut skip_discard = false;
    if !ctx::play_from_hand() {
        let yes = ctx::ask_yes(
            player_id,
            &Msg::new(key!("sakiko_cut_title")),
            &Msg::new(key!("sakiko_cut_deck_ask")),
        )?;
        if !yes {
            return Ok(());
        }
        skip_discard = true;
    }
    //
    // Replay note: `card_mortgage` is a host routine, so the body re-runs from
    // the top with the call's answer re-read from the log. The re-run has to
    // issue exactly one mortgage request again, or the answer stays in the log
    // and the next prompt (`ask_card` / `ask_tile`) reads it as its own pick.
    // With one deed the list is empty on the re-run, so it falls back to the
    // most expensive *owned* deed -- the one just mortgaged. The replayed call
    // is answered from the log (the engine would refuse that tile), so it is a
    // no-op that consumes the slot and keeps the prompts aligned. The deck
    // play's yes/no is a prompt slot too; it re-reads the same answer and keeps
    // the ordering.
    let mine = mortgageable(player_id);
    let best = mine.into_iter().reduce(|a, b| {
        if ctx::tile_price(b) > ctx::tile_price(a) {
            b
        } else {
            a
        }
    });
    // Re-derivable stand-in for the replayed pass (see the note above).
    let stand_in = ctx::owned_tiles(player_id)
        .into_iter()
        .filter(|&t| ctx::is_buyable(t) && ctx::tile_prop(t, card_sdk::abi::prop::NO_MORTGAGE) == 0)
        .reduce(|a, b| {
            if ctx::tile_price(b) > ctx::tile_price(a) {
                b
            } else {
                a
            }
        });
    let paid = match best.or(stand_in) {
        // The engine refuses (and logs its own reason) when the deed cannot be
        // mortgaged; a replayed call instead returns the logged answer.
        Some(t) => ctx::card_mortgage(player_id, t),
        None => false,
    };
    if !paid {
        // 规则书: 「抵押一张你拥有且未抵押的最贵地契」 -- the mortgage is a
        // mandatory cost, but only the hand-press gate (`cant_play`) checks it;
        // `ctx::play_card` (the draw-pile auto-play) runs this entry without the
        // gate. Re-check here: an unpayable play declines (「或选择不发动此卡」)
        // and the card is spent with no effect.
        return Ok(());
    }
    // 规则书: 「并弃置一张手牌（若无手牌则弃掉下一张抽到的牌）」
    //
    // The pick is taken now, but the discard itself is deferred past the
    // teleport's host call: a host routine re-runs this body from the top
    // against a fresh copy, so anything written to the copy before it is
    // dropped. Asking first (a prompt replays the same way) and discarding
    // after the last host call is what makes the discard stick.
    let mut discard_pick: Option<usize> = None;
    let mut discard_names: alloc::vec::Vec<card_sdk::ctx::NameId> = alloc::vec::Vec::new();
    if !skip_discard {
        if ctx::hand_size(player_id) > 0 {
            let hand = ctx::cards_in(player_id, CardPile::Hand);
            let pool: alloc::vec::Vec<&str> = hand.iter().map(|s| s.as_str()).collect();
            if !pool.is_empty() {
                let pick = ctx::ask_card(
                    player_id,
                    &Msg::new(key!("sakiko_cut_title")),
                    &Msg::new(key!("sakiko_cut_discard")),
                    &pool,
                )?;
                discard_pick = Some(pick);
                discard_names = hand;
            }
        } else {
            // 规则书: 「若无手牌则弃掉下一张抽到的牌」 -- arm the engine's
            // one-shot (`DiscardNextFx`); the next draw discards that card.
            ctx::log(
                player_id,
                &Msg::new(key!("sakiko_cut_no_hand")).player_id("who", player_id),
            );
            ctx::discard_next_fx(player_id)?;
        }
    }
    let mut pool = alloc::vec::Vec::new();
    for t in 0..ctx::tile_count() {
        if ctx::is_buyable(t) && (ctx::tile_owner(t) < 0 || ctx::tile_owner(t) == player_id) {
            pool.push(t);
        }
    }
    if pool.is_empty() {
        if let Some(i) = discard_pick {
            if let Some(card) = discard_names.get(i) {
                ctx::discard_from_hand(player_id, card.as_str());
            }
        }
        return Ok(());
    }
    let to = ctx::ask_tile(
        player_id,
        &Msg::new(key!("sakiko_cut_title")),
        &Msg::new(key!("sakiko_cut_ask")),
        &pool,
    )?;
    // `set_teleport_to` also flips the kind to `MoveKind::Teleport`.
    ctx::plan::set_kind(card_sdk::abi::MoveKind::Teleport);
    ctx::plan::set_teleport_to(to);
    ctx::plan::set_settles(true);
    ctx::run_planned_move(player_id);
    ctx::log(
        player_id,
        &Msg::new(key!("sakiko_cut_moved"))
            .player_id("who", player_id)
            .tile("tile", to),
    );
    // 规则书: 「弃置一张手牌」 -- deferred past `run_planned_move` so it commits with
    // this run (see the note above).
    // TODO(规则书)（并弃置一张手牌（若无手牌则弃掉下一张抽到的牌），立刻传送至任意可购买或已拥有的格子并触发结算）:
    //   书 discards before the teleport -- we discard after `run_planned_move`, so the card is
    //   still in hand through the destination settle, and the pick is re-applied by
    //   index to a hand that settle may have changed (`discard_from_hand`'s bool is
    //   dropped, so a vanished copy silently no-ops)
    if let Some(i) = discard_pick {
        if let Some(card) = discard_names.get(i) {
            ctx::discard_from_hand(player_id, card.as_str());
        }
    }
    // 规则书: 「并触发结算」 -- the settle half is `set_settles(true)` above (the teleport
    // runs `settleBefore` -> `settle` -> `land` -> `settleAfter` on the
    // destination).
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn sakiko_cut_kani(player_id: i32) -> card_sdk::Asked {
    sakiko_cut(player_id)
}
