//! `skill:宇田川亚子:对帅气的憧憬`
//!
//! 规则书（skill sheet, 宇田川亚子）:
//! > [自动]：
//! > （1）自己[经过]CiRCLE领取[CiRCLE奖励]时，如果自己的场上存在背面朝上的卡：此次领取奖励改为将自己场上背面朝上的卡加入自己手牌。
//! > （2）自己场上背面朝上的卡为[反击]卡时，可在符合条件时直接打出该卡。
//! > [主动]：
//! > （1）自己[经过]CiRCLE并选择[抽卡]奖励时：可依次进行以下操作：
//! > 1. 观看抽卡区顶部至多2张卡。
//! > 2. 选择其中1张，加入自己手牌。
//! > 3. 将剩余的卡放入弃卡区，或花费500资金，将其背面朝上放置在自己的场上。
//!
//! 「背面朝上放置在自己场上」 is a face-down field card, which is what
//! `card_face_down` reads and `set_dest(ctx::Dest::Field)` + `place_card` writes.
//! [自动]（1） and [自动]（2） are both keyed on that flag.
//!
//! [主动]（1） 「若选择抽卡」 is the CiRCLE reward being the card, which is the
//! `passRewardAffected` moment -- the reward has been chosen, and this skill
//! rewrites the draw it implies.
//!
//! [自动]（2） is not a body: a face-down card produces no effect of its own, so the
//! skill only grants the seat that ability (`COUNTERACT_FACE_DOWN`); the
//! engine offers the seat's face-down cards in a window their own condition
//! opens, and reveals the one declared.

use bandori_std::ctx;
use bandori_std::kind::Actions;
use card_sdk::abi::{CardPile, REWARD_CARD};
use card_sdk::ctx::NameId;
use card_sdk::{key, CardDef, Msg, On};

pub const AKO: CardDef = CardDef::new(
    "skill:宇田川亚子:对帅气的憧憬",
    &[On::Action(Actions::PassRewardAffected(
        "card.placed && (actor == owner)",
        None,
        on_circle,
    ))],
)
.rule()
.props(&[
    (card_sdk::abi::prop::EST_COST, 500),
    // [自动]（2）「可在符合条件时将其直接打出」 -- the seat may play a face-down
    // field card in its own counteraction window.
    (card_sdk::abi::prop::COUNTERACT_FACE_DOWN, 1),
]);

/// Face-down cards this player has on the field.
///
/// The ones **(1) itself placed in this run are skipped**: the body is
/// re-executed for every answer and once more for the commit pass, whose
/// starting world already carries the card the previous pass placed; counted,
/// the replacement would fire on the skill's own card and never let the peek
/// land.
fn face_down(player_id: i32) -> alloc::vec::Vec<(i32, NameId)> {
    ctx::field_instances(player_id)
        .into_iter()
        .filter(|(uid, _)| ctx::is_face_down_at(*uid) && !ctx::is_own_placement(*uid))
        .collect()
}

/// [主动]（1） and [自动]（1） -- the CiRCLE reward.
fn on_circle(player_id: i32) -> card_sdk::Asked {
    // [自动]（1）「若自己场上存在背面朝上的卡，则本次领取奖励被替换为将自己场上
    // 背面朝上的卡拿取至手中」 -- the replacement takes priority: it is what the
    // reward *is* once there is a face-down card to take, whichever half was
    // picked.
    let down = face_down(player_id);
    if !down.is_empty() {
        for (uid, c) in down {
            ctx::unplace_at(
                uid,
                ctx::Dest::Graveyard,
                card_sdk::abi::ZoneChangeCause::Effect,
            );
            ctx::add_to_dest(player_id, c.as_str(), ctx::Dest::Hand, false);
            ctx::log(
                player_id,
                &Msg::new(key!("ako_taken")).card("card", c.as_str()),
            );
        }
        // 「本次领取奖励被替换为」 -- the tile must not also pay the reward.
        ctx::trigger::set_cancelled();
        return Ok(());
    }
    // [主动]（1）「若选择抽卡，则可以看抽牌堆顶至多两张卡」 -- the money half is not
    // the draw and is left alone.
    if ctx::trigger::value() != REWARD_CARD {
        return Ok(());
    }
    let deck = ctx::cards_in(player_id, CardPile::Deck);
    if deck.is_empty() {
        return Ok(());
    }
    // 「至多两张」 -- the player chooses how many of the top to look at; with a
    // single card there is nothing to choose.
    let cap = deck.len().min(2);
    let n = if cap > 1 {
        let pick = ctx::ask_choice(
            player_id,
            &Msg::new(key!("ako_count_title")),
            &Msg::new(key!("ako_count_ask")),
            &[Msg::new(key!("ako_count_1")), Msg::new(key!("ako_count_2"))],
        )?;
        if pick == 0 {
            1
        } else {
            2
        }
    } else {
        cap
    };
    // The peek holds the looked cards out of the deck, so taking one cannot
    // trip the refill and the surplus below is released from the frame.
    ctx::inspection_begin(player_id, player_id, n as i32, false)?;
    let look: alloc::vec::Vec<NameId> = ctx::cards_in(player_id, CardPile::Inspection);
    let pick = ctx::ask_choice(
        player_id,
        &Msg::new(key!("ako_title")),
        &Msg::new(key!("ako_ask")),
        &look
            .iter()
            .map(|c| Msg::new(key!("ako_option")).card("card", c.as_str()))
            .collect::<alloc::vec::Vec<_>>(),
    )?;
    let Some(&keep) = look.get(pick) else {
        ctx::inspection_end(player_id, false);
        return Ok(());
    };
    if !ctx::take_card(player_id, keep.as_str(), CardPile::Inspection) {
        ctx::inspection_end(player_id, false);
        return Ok(());
    }
    ctx::add_to_dest(player_id, keep.as_str(), ctx::Dest::Hand, false);
    // 「选择其中1张加入手牌」 *is* the reward now -- cancel the tile's own draw
    // so the peek replaces it instead of stacking on it.
    ctx::trigger::set_cancelled();
    // 「剩余的卡放入弃牌堆或花费500资金将其背面朝上放置在自己场上」
    for c in look.iter().filter(|c| **c != keep) {
        // Take the card out of the frame first: `place_card` only creates a
        // field instance and `add_to_dest` only creates a copy, so without this
        // the card would stay in the look as well.
        ctx::take_card(player_id, c.as_str(), CardPile::Inspection);
        let paid = ctx::ask_yes(
            player_id,
            &Msg::new(key!("ako_place_title")),
            &Msg::new(key!("ako_place_ask")).card("card", c.as_str()),
        )?;
        if paid && ctx::pay(player_id, 500, &Msg::new(key!("ako_place_pay")))? > 0 {
            ctx::set_dest(ctx::Dest::Field, card_sdk::abi::ZoneChangeCause::Effect);
            // Hold the uid `place_card` hands back: this is 「此卡」 -- the copy
            // just placed -- and re-resolving `c` by name would pick whichever
            // copy of that id is first on the field.
            let uid = ctx::place_card(player_id, c.as_str(), &Msg::new(key!("ako_note")));
            ctx::set_face_down_at(uid, true, card_sdk::abi::ZoneChangeCause::Effect);
            ctx::log(
                player_id,
                &Msg::new(key!("ako_placed")).card("card", c.as_str()),
            );
        } else {
            // 「放入弃牌堆」 -- the card is already out of the frame, so the
            // create-only push is right (`to_discard` consumes a hand copy).
            ctx::add_to_dest(player_id, c.as_str(), ctx::Dest::Graveyard, false);
        }
    }
    // 「本次领取奖励被替换为」 -- the tile must not also pay the reward.
    ctx::inspection_end(player_id, false);
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn on_circle_kani(player_id: i32) -> card_sdk::Asked {
    on_circle(player_id)
}
