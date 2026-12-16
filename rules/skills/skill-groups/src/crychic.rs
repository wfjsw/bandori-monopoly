//! `skill:CRYCHIC:美好的往日幻影`
//!
//! 规则书（band sheet, CRYCHIC）:
//! > [资源]：
//! > （1）此卡的[奇迹水晶]：上限10。
//! > [自动]：
//! > （1）自己的手牌数没有上限。任何时刻，自己的手牌数至少为6时，获得[黑刀之夜]状态。
//! > 无法获得或失去资金，无法从手中打出任何卡，且领取[CiRCLE奖励]时必须选择[抽卡]1张。
//! > （2）自己的回合结束时，若自己的抽卡区与弃卡区中均没有卡：依次进行以下操作：
//! > 1. [移除]自己的[黑刀之夜]状态；
//! > 2. [移除]此卡与自己所有区域的全部“CRYCHIC”卡；
//! > 3. 将自己剩余的所有手牌放入抽卡区，并加入自己选择的、角色对应的“MyGO”或“Ave Mujica”
//! > 卡，直至抽卡区共有10张卡，然后洗切；
//! > 4. 获得角色对应的“MyGO”或“Ave Mujica”乐队技能卡，然后自己[抽卡]2张。
//! > （3）自己的手牌数每次从4增加至5时：为此卡添加1个[奇迹水晶]。此卡[移除]时，自己
//! > [获得]X×500资金；X为此卡上的[奇迹水晶]数量。
//! > [黑刀之夜]状态：
//! > 1. 无法获得或失去资金；
//! > 2. 无法主动进行会直接[消耗]或[支付]资金的动作；
//! > 3. 无法从手中打出任何卡；
//! > 4. 领取[CiRCLE奖励]时必须选择[抽卡]1张；
//! > 5. 手牌数量从大等于6变成小等于5时减少1层。
//!
//! [自动]（1）'s 「手牌数至少为6」 is a standing claim: money cannot move and no card
//! can be played from hand. [自动]（2） is the hand-emptying reshuffle that turns the
//! player into a MyGO or Ave Mujica player. [自动]（3） is a crystal on a 4→5 crossing.

use bandori_std::ctx::{self, state};
use bandori_std::kind::Actions;
use bandori_std::state_key;
use card_sdk::abi::CardPile;
use card_sdk::ctx::NameId;
use card_sdk::{key, Action, CardDef, Filter, GateValue, Msg, On};

const ID: &str = "skill:CRYCHIC:美好的往日幻影";
/// Hand size last seen, so [自动]（3） can see a 4→5 crossing.
const SEEN: &str = "skill.crychic.seen";

pub const CRYCHIC: CardDef = CardDef::new(
    "skill:CRYCHIC:美好的往日幻影",
    &[
        On::Action(Action::TurnStartBefore(
            "card.placed && (actor == owner)",
            None,
            at_turn_start,
        ))
        .silent(),
        // 规则书[自动]（3）: 「自己的手牌数每次从4增加至5时：为此卡添加1个[奇迹水晶]」 -- a
        // **field** point: `Drawn` is the drawn card's own hook (the field walk is
        // skipped for it), so this placed skill has to ride `Drew`.
        On::Action(Action::Drew(
            "card.placed && (actor == owner)",
            None,
            on_drawn,
        )),
        // [自动]（2） 「自己的回合结束时，若自己的抽卡区与弃卡区中均没有卡」 -- only when both piles are
        // empty. The body used to re-check and return early -- a flash per
        // ordinary turn end. Pile sizes are derived scans (docs/GUARDS.md §4.2).
        On::Action(Action::TurnEndBefore(
            "card.placed && (actor == owner)",
            Some(decks_empty),
            at_turn_end,
        )),
        On::Filter(Filter::PaySplitChoose(
            "card.placed",
            Some(in_lock),
            lock_pay,
        )),
        // 「无法主动进行会直接[消耗]或[支付]资金的动作」 -- the 支付 arm is
        // `lock_pay` above; the 消耗 arm is the raw-spend window (`SpendBefore`
        // runs before the debit, so zeroing the figure blocks it).
        On::Action(Action::SpendBefore(
            "card.placed && (actor == owner)",
            Some(in_lock),
            block_spend,
        )),
        On::Action(Actions::PassRewardAffected(
            "card.placed",
            Some(in_lock),
            force_card,
        )),
        // [自动]（1）「任何时刻，自己的手牌数至少为6时…无法从手中打出任何卡」 -- a
        // standing **play-only** lock. `PlayGate` (not `ActGate`: that one also
        // skips the whole turn at 开始阶段). The window's `hand(actor)` is the
        // seat's hand size.
        On::Filter(Filter::PlayGate(
            "card.placed && (hand(actor) >= 6)",
            None,
            refuse,
        )),
        // 「CRYCHIC variants may not use base character's exclusives」 -- a
        // CEL-only `ExclusiveUse` gate (docs/GUARDS.md). The engine's default
        // is the generic own/base rule; this entry closes the base case for
        // CRYCHIC variants. `value` = the card's owner is the actor's base
        // character; `step` = the owner is the actor's own character.
        On::Filter(Filter::ExclusiveUse(
            "card.placed && (group_is(actor, 'CRYCHIC') && value == 1 && step == 0)",
            None,
            refuse,
        )),
        // 规则书（`PPP:Returns` [持续]（3））: 「使用因此卡获得的团卡的主动效果时需要
        // 支付1星星贴纸」 -- declared activation cost (ENG-COST); the host refuses
        // a short player and charges before the body.
        On::Play("", Some(can_transform), transform_now).cost("星星贴纸", crate::copy_sticker_cost),
    ],
)
.rule();

/// The condition under which this band skill closes the exclusive-use gate.
/// CRYCHIC variants may play their own exclusives (`step == 1`) but not the
/// base character's (`value == 1 && step == 0`).
pub const EXCLUSIVE_USE_DENIED: &str = "group_is(actor, 'CRYCHIC') && value == 1 && step == 0";

/// The answer of a closed exclusive-use gate (only run if a gate is ever
/// raised; pure reads use the condition alone).
fn refuse(_owner: i32, mut g: GateValue) -> GateValue {
    g.allowed = Some(false); // deny
    g
}

/// [自动]（1）「任何时刻，自己的手牌数至少为6时」.
fn in_lock(player_id: i32) -> bool {
    ctx::hand_size(player_id) >= 6
}

fn at_turn_start(player_id: i32) -> card_sdk::Asked {
    // [自动]（1）「自己的手牌数没有上限」 -- the engine's hand cap is the `handLimit` key.
    state::set(player_id, state_key::HAND_LIMIT, state_key::NO_HAND_LIMIT);
    state::set(player_id, SEEN, ctx::hand_size(player_id));
    Ok(())
}

/// [自动]（1）「无法获得或失去资金」 -- a payment in **either direction for this
/// player** is voided. The lock is the skill owner's money only (`你`); a
/// payment between two other players is untouched.
fn lock_pay(player_id: i32, _value: i32) -> bool {
    let payer = ctx::trigger::player_id();
    let payee = ctx::trigger::target();
    if payer != player_id && payee != player_id {
        return true;
    }
    ctx::log(player_id, &Msg::new(key!("crychic_locked")));
    false
}

/// 「无法主动进行会直接[消耗]…资金的动作」 -- `SpendBefore` sees the full cost
/// and zeroes it, so the raw debit moves nothing. `actor == owner` in the
/// condition already scopes it to this player's own spend.
pub fn block_spend(player_id: i32) -> card_sdk::Asked {
    if ctx::trigger::value() <= 0 {
        return Ok(());
    }
    ctx::trigger::set_pay_amount(0);
    ctx::log(player_id, &Msg::new(key!("crychic_locked")));
    Ok(())
}

/// [自动]（3）「自己的手牌数每次从4增加至5时：为此卡添加1个[奇迹水晶]」.
fn on_drawn(player_id: i32) -> card_sdk::Asked {
    let before = state::get(player_id, SEEN);
    let now = ctx::hand_size(player_id);
    state::set(player_id, SEEN, now);
    if before == 4 && now >= 5 {
        ctx::add_crystals(1, 10)?;
        ctx::log(player_id, &Msg::new(key!("crychic_crystal")));
    }
    Ok(())
}

/// [自动]（2）「自己的回合结束时，若自己的抽卡区与弃卡区中均没有卡…」.
/// Residual guard for [`at_turn_end`]: both piles are empty (the [自动]（2）
/// precondition). Derived scan, not CEL (docs/GUARDS.md §4.2).
fn decks_empty(player_id: i32) -> bool {
    ctx::deck_count(player_id) == 0 && ctx::discard_size(player_id) == 0
}

fn at_turn_end(player_id: i32) -> card_sdk::Asked {
    ctx::log(player_id, &Msg::new(key!("crychic_empty")));
    // 「此卡[移除]时，自己[获得]X×500资金」 -- X is this card's own crystals, so the
    // read must be the running instance's. Both entry paths give one: the
    // placed `TurnEndBefore` body, and `mutsumi_never`'s 「立即执行乐队技能的
    // [自动]（2）效果」, whose `invoke_skill` makes the invoked card the running
    // instance (`enter_invoke`). `mutsumi_never_2_runs_the_band_skill_2` pins
    // the cash-out on that path.
    let x = ctx::crystals();
    if x > 0 {
        ctx::gain(
            player_id,
            x * 500,
            &Msg::new(key!("crychic_cash_out")).i("n", (x * 500) as i64),
        )?;
        // 规则书（`Sumimi:#L11`）: 「每当乐队技能需要移除[奇迹水晶]时，可移除此卡
        // 上的一个[奇迹水晶]代替」 -- 「此卡」 is the placed `Sumimi:#L11`.
        crate::spend_crystals(player_id, x)?;
    }
    // 规则书[自动]（2）: 「[移除]此卡与自己所有区域的全部“CRYCHIC”卡」 -- every zone.
    // 「移除」 is the out-of-game keyword (`apply_dest`'s Banished = "just
    // gone"), so the cards leave the game rather than land in a discard pile.
    // 「此卡」 is the band skill instance itself (`skill:CRYCHIC:美好的往日幻影`),
    // whose id does not start with `CRYCHIC:` -- it was skipped by the old
    // prefix sweep and stayed on the field beside the successor.
    //
    // 「此卡不会被你乐队技能的[自动]（2）效果[移除]，该效果发动时，展示此卡
    // 并将其洗入抽卡区」 (内心的呐喊 (2)) -- that card is **not** banished; when
    // this (2) fires it is shown and shuffled into the draw pile instead. Doing
    // it here (not on a separate empty-piles hook) is the text: the band (2)
    // effect is what moves the card, and by then the deck is already refilled.
    const SHOUT: &str = "CRYCHIC:（灯）内心的呐喊";
    let shout_at = |player_id: i32, card: NameId| {
        if card != SHOUT {
            return false;
        }
        ctx::log(
            player_id,
            &Msg::new(key!("tomori_inner_shout_shown")).card("card", SHOUT),
        );
        true
    };
    for (uid, c) in ctx::field_instances(player_id) {
        // The field copy (3) places: unplace it into the draw pile below.
        if shout_at(player_id, c) {
            // `unplace_at` is the one writer and files the copy itself (G08),
            // so the destination is the draw pile, not a discard the sweep
            // below would pick back up.
            ctx::unplace_at(
                uid,
                ctx::Dest::DeckRandom,
                card_sdk::abi::ZoneChangeCause::Effect,
            );
            continue;
        }
        if c == ID || c.as_str().starts_with("CRYCHIC:") {
            // 「移除」 is the out-of-game keyword, not a discard: the card must
            // not be swept back into the draw pile below (`sweep_to_deck` picks
            // the discard up).
            ctx::unplace_at(
                uid,
                ctx::Dest::Banished,
                card_sdk::abi::ZoneChangeCause::Effect,
            );
        }
    }
    for c in ctx::cards_in(player_id, CardPile::Hand) {
        if shout_at(player_id, c) {
            ctx::take_card(player_id, c.as_str(), CardPile::Hand);
            ctx::add_to_dest(player_id, SHOUT, ctx::Dest::DeckRandom, false);
            continue;
        }
        if c.as_str().starts_with("CRYCHIC:") {
            ctx::take_card(player_id, c.as_str(), CardPile::Hand);
        }
    }
    for pile in [CardPile::Deck, CardPile::Graveyard] {
        for c in ctx::cards_in(player_id, pile) {
            if shout_at(player_id, c) {
                if pile != CardPile::Deck {
                    ctx::take_card(player_id, c.as_str(), pile);
                    ctx::add_to_dest(player_id, SHOUT, ctx::Dest::DeckRandom, false);
                }
                continue;
            }
            if c.as_str().starts_with("CRYCHIC:") {
                ctx::take_card(player_id, c.as_str(), pile);
            }
        }
    }
    // 「将自己剩余的所有手牌放入抽卡区」
    for c in ctx::cards_in(player_id, CardPile::Hand) {
        ctx::discard_from_hand(player_id, c.as_str());
    }
    ctx::sweep_to_deck(player_id);
    // 「并加入自己选择的、角色对应的“MyGO”或“Ave Mujica”卡，直至抽卡区共有
    // 10张卡，然后洗切」, and 「获得角色对应的“MyGO”或“Ave Mujica”乐队技能卡」 --
    // one pick names both.
    let mygo = ctx::ask_yes(
        player_id,
        &Msg::new(key!("crychic_title")),
        &Msg::new(key!("crychic_which")),
    )?;
    while ctx::deck_count(player_id) < 10 {
        ctx::add_to_dest(
            player_id,
            if mygo { "MyGO" } else { "Ave Mujica" },
            ctx::Dest::DeckTop,
            false,
        );
    }
    ctx::shuffle_into_deck(player_id, false, true);
    // 「获得角色对应的"MyGO"或"Ave Mujica"乐队技能卡，然后抽2张卡」
    let group_skill = if mygo {
        "skill:MyGO!!!!!:迷途之星"
    } else {
        "skill:Ave Mujica:假面之下的真实"
    };
    ctx::place_card(player_id, group_skill, &Msg::new(key!("crychic_gained")));
    ctx::draw(player_id, 2)?;
    Ok(())
}

// [自动]（1）「无法从手中打出任何卡且领取[CiRCLE奖励]时必须选择[抽卡]1张」 -- the play
// block and the forced draw are two more sides of the same standing claim.
// TODO(规则书)[自动]（1）: 「无法从手中打出任何卡」 -- a play gate keyed on *this*
//   player's hand size, which is a global rule rather than one card's `cant_play`.
//   The engine's play path consults the played card's own gate, not every placed
//   card's.
// [自动]（1）「领取[CiRCLE奖励]时必须选择[抽卡]1张」 -- `passRewardAffected` fires between the
// pick and the payout, so the money half can be cancelled and replaced with the
// draw the clause mandates.
// [自动]（2）「[移除]此卡与自己所有区域的全部“CRYCHIC”卡」 -- a zone-by-zone sweep that
// **banishes** (「移除」 = out of the game): `field_instances` + `unplace_at`
// for the field (the band skill itself included -- its id is `skill:CRYCHIC:…`,
// not `CRYCHIC:…`), `take_card` for the hand / deck / discard.
// discard. 「内心的呐喊」 is exempt everywhere (its own (2)).
// 「获得角色对应的“MyGO”或“Ave Mujica”乐队技能卡」 is the same pick the reshuffle
// already offers -- the two band-skill ids are fixed, and the choice names which.

/// [自动]（1）「领取[CiRCLE奖励]时必须选择[抽卡]1张」 -- the money option is replaced,
/// for this player's own CiRCLE reward (`你`).
fn force_card(player_id: i32) -> card_sdk::Asked {
    if ctx::trigger::value() != card_sdk::abi::REWARD_MONEY {
        return Ok(());
    }
    if ctx::trigger::player_id() != player_id {
        return Ok(());
    }
    ctx::trigger::set_cancelled();
    ctx::draw(player_id, 1)?;
    ctx::log(player_id, &Msg::new(key!("crychic_forced_draw")));
    Ok(())
}

/// 「立即执行乐队技能的[自动]（2）效果」 -- the (2) reshuffle is also a press, so a card
/// can run it out of turn (`mutsumi_never` calls `ctx::invoke_skill` on the id
/// `ctx::group_skill` names).
fn can_transform(player_id: i32) -> Option<Msg> {
    if ctx::deck_count(player_id) > 0 || ctx::discard_size(player_id) > 0 {
        return Some(Msg::new(key!("crychic_not_empty")));
    }
    None
}

fn transform_now(player_id: i32) -> card_sdk::Asked {
    // No pile re-check: `can_transform` already gated the play on the same
    // condition, and mutsumi's 「立即执行…[自动]（2）效果」 runs the effect
    // unconditionally. Re-checking here would re-evaluate a guard inside a
    // re-run, where the world the previous pass left (the skill it removed is
    // in the discard by now) would fail it.
    at_turn_end(player_id)?;
    Ok(())
}

/// Roster band row for this band skill (ABI v63).
pub const BAND: bandori_std::roster::GroupDef =
bandori_std::roster::GroupDef::new(r#"CRYCHIC"#)
    .short_name(r#"CRYCHIC"#)
    .color(r#"#5AC7BE"#)
    .skill(r#"美好的往日幻影"#)
    .text(r#"[资源]：
（1）此卡的[奇迹水晶]：上限10。
[自动]：
（1）自己的手牌数没有上限。任何时刻，自己的手牌数至少为6时，获得[黑刀之夜]状态。无法获得或失去资金，无法从手中打出任何卡，且领取[CiRCLE奖励]时必须选择[抽卡]1张。
（2）自己的回合结束时，若自己的抽卡区与弃卡区中均没有卡：依次进行以下操作：
1. [移除]自己的[黑刀之夜]状态；
2. [移除]此卡与自己所有区域的全部“CRYCHIC”卡；
3. 将自己剩余的所有手牌放入抽卡区，并加入自己选择的、角色对应的“MyGO”或“Ave Mujica”卡，直至抽卡区共有10张卡，然后洗切；
4. 获得角色对应的“MyGO”或“Ave Mujica”乐队技能卡，然后自己[抽卡]2张。
（3）自己的手牌数每次从4增加至5时：为此卡添加1个[奇迹水晶]。此卡[移除]时，自己[获得]X×500资金；X为此卡上的[奇迹水晶]数量。
[黑刀之夜]状态：
1. 无法获得或失去资金；
2. 无法主动进行会直接[消耗]或[支付]资金的动作；
3. 无法从手中打出任何卡；
4. 领取[CiRCLE奖励]时必须选择[抽卡]1张；
5. 手牌数量从大等于6变成小等于5时减少1层。"#)
    .logo("");

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn at_turn_start_kani(player_id: i32) -> card_sdk::Asked {
    at_turn_start(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_drawn_kani(player_id: i32) -> card_sdk::Asked {
    on_drawn(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn at_turn_end_kani(player_id: i32) -> card_sdk::Asked {
    at_turn_end(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn lock_pay_kani(player_id: i32, value: i32) -> bool {
    lock_pay(player_id, value)
}

#[cfg(kani)]
#[inline(always)]
pub fn force_card_kani(player_id: i32) -> card_sdk::Asked {
    force_card(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn refuse_kani(player_id: i32, v: card_sdk::GateValue) -> card_sdk::GateValue {
    refuse(player_id, v)
}

#[cfg(kani)]
#[inline(always)]
pub fn transform_now_kani(player_id: i32) -> card_sdk::Asked {
    transform_now(player_id)
}
