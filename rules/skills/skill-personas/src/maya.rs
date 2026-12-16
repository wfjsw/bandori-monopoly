//! `skill:大和麻弥:朝阳照耀的片刻`
//!
//! 规则书（skill sheet, 大和麻弥）:
//! > [自动]：
//! > （1）游戏开始后，自己获得5个正面[P✽P粉丝]，所有非Pastel✽Palettes玩家获得大和麻弥的[主动]（1）技能。
//! > [主动]：
//! > （1）自己[抽卡]时：可选择将自己Y个正面[P✽P粉丝]变反。若如此做，依次进行以下操作：
//! > 1. 此次[抽卡]改为观看自己卡组顶端Y+1张卡（卡组数量不足Y+1则观看全部卡组），然后选择其中1张卡加入自己手牌（不公开，此次加入手牌视为[抽卡]动作），将剩余观看的卡洗回自己卡组；
//! > 2. 如果自己是Pastel✽Palettes角色，则将Y个其他乐队玩家拥有的反面[P✽P粉丝]变正；否则，将所有Pastel✽Palettes角色的Y个反面[P✽P粉丝]变正。
//!
//! [自动]（1）'s grant is the skill rule placed on the grantee's field (see
//! [`super::aya`]).
//!
//! [主动]（1） 「此次抽卡改为观看卡组顶端Y+1张卡」 replaces the draw with a look: the
//! top `Y+1` are shown, one goes to hand as a draw, the rest go back to the
//! deck. 「剩余观看的牌洗回卡组」 is the return Ok(()), not a discard.

use bandori_std::ctx::{self, trigger};
use card_sdk::abi::CardPile;
use card_sdk::ctx::NameId;
use card_sdk::{key, Action, CardDef, Msg, On};
use skill_groups::fans;

pub const MAYA: CardDef = CardDef::new(
    "skill:大和麻弥:朝阳照耀的片刻",
    &[
        // The (1) entry carries its own seal guard -- 「[拥有者]不可使用…大和麻弥…的
        // [主动]（1）技能」 (初次演出事故).
        On::Action(Action::DeckAtGameStart(
            "card.placed && (group_is(owner, 'Pastel✽Palettes'))",
            Some(press_gate),
            at_start,
        )),
        // [主动]（1） replaces the draw, so it runs at the per-card **before** point.
        On::Action(Action::DrewBefore(
            "card.placed && (actor == owner && slot('ppFansUp') >= 1)",
            None,
            on_draw,
        )),
    ],
)
.rule();

/// （1）「游戏开始后获得5个正面[P✽P粉丝]，所有非Pastel✽Palettes玩家获得大和麻弥的
/// [主动]（1）技能」.
fn at_start(player_id: i32) -> card_sdk::Asked {
    // （1） belongs to the skill's own Pastel✽Palettes character, not to
    // the grantees of the (2) below -- the `group_is(owner, …)` condition owns that.
    let _ = fans::grant(player_id, 5, 0)?;
    for p in 0..ctx::player_count() {
        if p == player_id || ctx::player_out(p) || ctx::in_group(p, "Pastel✽Palettes") {
            continue;
        }
        ctx::place_card(
            p,
            "skill:大和麻弥:朝阳照耀的片刻",
            &Msg::new(key!("maya_granted")),
        );
    }
    Ok(())
}

/// [主动]（1）「自己[抽卡]时：可选择将自己Y个正面[P✽P粉丝]变反，此次[抽卡]改为观看自己卡组顶端
/// Y+1张卡…」.
fn press_gate(player_id: i32) -> bool {
    // 「[持续]：[拥有者]不可使用…大和麻弥…的[主动]（1）技能」 (初次演出事故) --
    // the (1) entry is the press. `ctx::skill_blocked` covers the seal tag, the
    // global `skillBlock`, and a `skillBlock` mark on the tile.
    !ctx::skill_blocked(player_id, "skill:大和麻弥:朝阳照耀的片刻:1")
}

fn on_draw(player_id: i32) -> card_sdk::Asked {
    // The (2) automatic, still usable under 初次演出事故 -- its own clause tag
    // plus the global seal / tile mark `ctx::skill_blocked` folds in.
    if ctx::skill_blocked(player_id, "skill:大和麻弥:朝阳照耀的片刻:2") {
        return Ok(());
    }
    let up = fans::up(player_id);
    let y = ctx::ask_number(
        player_id,
        &Msg::new(key!("maya_title")),
        &Msg::new(key!("maya_ask")),
        0,
        up,
    )?;
    if y < 1 {
        return Ok(());
    }
    let mut y = y;
    let _ = fans::flip_down(player_id, y)?;
    // 「观看卡组顶端Y+1张卡（卡组数量不足Y+1则观看全部卡组）」 -- the count is
    // clamped to the deck, and the look holds the cards out of the deck so the
    // take below cannot trip the refill.
    ctx::inspection_begin(player_id, player_id, y + 1, false)?;
    let look: alloc::vec::Vec<NameId> = ctx::cards_in(player_id, CardPile::Inspection);
    if look.is_empty() {
        ctx::inspection_end(player_id, true);
        return Ok(());
    }
    let pick = ctx::ask_choice(
        player_id,
        &Msg::new(key!("maya_pick_title")),
        &Msg::new(key!("maya_pick_text")),
        &look
            .iter()
            .map(|c| Msg::new(key!("maya_option")).card("card", c.as_str()))
            .collect::<alloc::vec::Vec<_>>(),
    )?;
    // 「选择一张牌（不公开）加入手牌（此次加手视为抽卡动作）」 -- the pick is
    // the draw: it replaces the plain draw (`set_cancelled`) and the engine's
    // after-draw points fire for the card that entered the hand.
    let Some(&keep) = look.get(pick) else {
        ctx::inspection_end(player_id, true);
        return Ok(());
    };
    if ctx::move_to_pile(
        player_id,
        keep.as_str(),
        CardPile::Inspection,
        ctx::Dest::Hand,
    ) {
        trigger::set_cancelled();
    }
    // 「剩余观看的牌洗回卡组」 -- the leftover stays in the frame, so `shuffle`
    // returns exactly the unpicked remainder into the deck.
    ctx::inspection_end(player_id, true);
    // The fan tail, identical to the other three.
    if ctx::in_group(player_id, "Pastel✽Palettes") {
        for p in 0..ctx::player_count() {
            if y <= 0 {
                break;
            }
            if p == player_id || ctx::player_out(p) || ctx::in_group(p, "Pastel✽Palettes") {
                continue;
            }
            let down = fans::down(p).min(y);
            if down > 0 {
                let _ = fans::flip_up(p, down)?;
                y -= down;
            }
        }
    } else {
        for p in 0..ctx::player_count() {
            if ctx::player_out(p) || !ctx::in_group(p, "Pastel✽Palettes") {
                continue;
            }
            // Always send -- the effect still hits a seat with 0 face-downs, so
            // band [自动]（2） may grant an overflow crystal.
            let _ = fans::flip_up(p, 1)?;
        }
    }
    ctx::log(player_id, &Msg::new(key!("maya_done")).i("n", y as i64));
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn at_start_kani(player_id: i32) -> card_sdk::Asked {
    at_start(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_draw_kani(player_id: i32) -> card_sdk::Asked {
    on_draw(player_id)
}
