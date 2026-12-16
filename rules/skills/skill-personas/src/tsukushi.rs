//! `skill:二叶筑紫:交给班长吧`
//!
//! 规则书（skill sheet, 二叶筑紫）:
//! > [自动]：
//! > （1）场上除自己以外的玩家均拥有1枚翻面后的[筑紫标记X]时：移除所有[筑紫标记X]，自己[获得]移除标记数量×800资金。每次发动此[自动]（1）效果时，单个标记的收益减少200（最低200）。
//! > [主动]：
//! > （1）自己获得资金或[抽卡]时：可改为[指定]场上除自己以外的1名角色进行1次该动作，并给予那名角色1个[筑紫标记X]。X记录因此效果获得的资金数量；若为[抽卡]，则记录2200。单轮结算（例如“登上武道馆”的结算）中，此效果最多发动1次。
//! > （2）有角色获得资金或[抽卡]时：自己可将那名角色的[筑紫标记X]翻面，代替其进行1次该动作。以此效果获得的资金不能超过记录金额加300，超出部分由原角色获得。替代[抽卡]时，必须翻面记录金额至少为2200的标记。
//!
//! [筑紫标记X] is a two-faced mark: face-up when sent, face-down once
//! claimed in [主动]（2）. A mark has a `count`, not a face, so the face is a second
//! mark kind and 「翻面」 moves one from the up kind to the down kind -- the
//! same composition the P✽P fan flips use.
//!
//! 「记录获得因此效果获得资金的数量」 rides beside the mark: a slot per
//! recipient holding the recorded figure. 「若为抽卡效果则记录2200」 is the
//! text's own constant for a draw.

use bandori_std::ctx::{self, state};
use bandori_std::state_key;
use card_sdk::{key, Action, CardDef, Msg, On};

const UP: &str = "X";
const DOWN: &str = "X标记(反)";
/// Recorded figure per recipient, keyed `skill.tsukushi.rec:<player>`.
fn rec_key(p: i32) -> alloc::string::String {
    alloc::format!("skill.tsukushi.rec:{p}")
}
/// 「每次发动[自动]（1）技能时单个标记的收益减200，最低单标记收益200」.
const RATE: &str = "skill.tsukushi.rate";

pub const TSUKUSHI: CardDef = CardDef::new(
    "skill:二叶筑紫:交给班长吧",
    &[
        On::Play("", Some(can_cash), cash),
        On::Action(Action::TurnStartBefore("card.placed", None, declare)).silent(),
        // [主动]（1）/[主动]（2） interactive redirects. Rides `PaySplitChooseBefore` (v78),
        // restoring the rulebook PaySplitChoose position: the offers sit immediately
        // before the pure `PaySplitChoose` filter stage (per leg on a split).
        On::Action(Action::PaySplitChooseBefore(
            "card.placed",
            Some(mine),
            on_gain,
        )),
        On::Action(Action::PaySplitChooseBefore(
            "card.placed",
            Some(other),
            on_theirs,
        )),
    ],
)
.rule();

/// Residual guard for [`on_gain`]: the payee is the owner and some other
/// survivor exists to redirect to. 「可以改为指定场上除你以外的一个角色」.
fn mine(player_id: i32) -> bool {
    // （1）「当你获得资金」 -- the skill fires on *receiving* money, so the
    // hook's `target` (the payee) is the skill owner. A print carries
    // `target = me`, `player_id = -1`.
    ctx::trigger::target() == player_id
        && ctx::trigger::value() > 0
        && (0..ctx::player_count()).any(|p| p != player_id && !ctx::player_out(p))
}

/// Residual guard for [`on_theirs`]: someone else received money, holds an
/// X mark, and the draw-cap carve-out (「对"抽牌"动作发动时必须翻面记录数字
/// 为2200及以上的标记」) is satisfied.
fn other(player_id: i32) -> bool {
    // （2）「当有角色获得金钱」 -- someone *else* received money.
    let t = ctx::trigger::target();
    if t < 0 || t == player_id || ctx::trigger::value() <= 0 {
        return false;
    }
    // 「你可以将对方的X标记翻面」 -- the mark is the offer's object.
    if ctx::held_count(t, UP) < 1 {
        return false;
    }
    // 「此效果对"抽牌"动作发动时必须翻面记录数字为2200及以上的标记」
    let recorded = state::get(player_id, &rec_key(t));
    !(recorded < 2200 && ctx::slot(player_id, "skill.tsukushi.isDraw") != 0)
}

/// The per-lap rate starts at 800 and drops by 200 per (3), floored at 200.
fn declare(player_id: i32) -> card_sdk::Asked {
    if state::get(player_id, RATE) == 0 {
        state::set(player_id, RATE, 800);
    }
    let _ = state_key::SKILL_STATE;
    Ok(())
}

/// [主动]（1）「自己获得资金或[抽卡]时：可改为[指定]场上除自己以外的1名角色进行1次该动作，
/// 发送给对方一个X（占位）标记并记录…数量」.
/// Rides `PaySplitChooseBefore` (v78): the prompts and the `set_pay_amount(0)` redirect
/// sit at the rulebook PaySplitChoose position.
fn on_gain(player_id: i32) -> card_sdk::Asked {
    let amount = ctx::trigger::value();
    let others: alloc::vec::Vec<i32> = (0..ctx::player_count())
        .filter(|&p| p != player_id && !ctx::player_out(p))
        .collect();
    // 「可以改为指定场上除你以外的一个角色」 -- the 「可以」 is a yes/no first
    // (`tsukushi_ask`: 「改为指定另一名角色进行该动作？」), then one pick over the
    // other players (`tsukushi_who`: 「指定哪名角色？」). Declining the yes/no
    // is "don't redirect" (the gain stays); `ask_choice` has no decline of its own.
    if !ctx::ask_yes(
        player_id,
        &Msg::new(key!("tsukushi_title")),
        &Msg::new(key!("tsukushi_ask")),
    )? {
        return Ok(());
    }
    let pick = ctx::ask_choice(
        player_id,
        &Msg::new(key!("tsukushi_title")),
        &Msg::new(key!("tsukushi_who")),
        &others
            .iter()
            .map(|&p| Msg::new(key!("tsukushi_option")).player_id("who", p))
            .collect::<alloc::vec::Vec<_>>(),
    )?;
    let Some(&who) = others.get(pick) else {
        return Ok(());
    };
    // 「可以改为指定…一个角色进行一次该动作」 -- the figure moves to them.
    // The X mark and the record land *before* the forwarded gain: a downstream
    // `payAfter` hook on that gain may return `Err(Prompt)`, and the mark must
    // not be lost to that pause (the money has already moved by then).
    ctx::trigger::set_pay_amount(0);
    ctx::add_held_by_name(who, UP, 1, i32::MAX)?;
    state::set(player_id, &rec_key(who), amount);
    ctx::gain(
        who,
        amount,
        &Msg::new(key!("tsukushi_forwarded")).i("n", amount as i64),
    )?;
    ctx::log(
        player_id,
        &Msg::new(key!("tsukushi_sent"))
            .player_id("who", who)
            .i("n", amount as i64),
    );
    Ok(())
}

/// [主动]（2）「有角色获得资金或[抽卡]时：自己可将那名角色的[筑紫标记X]翻面，代替其进行1次该动作」.
/// Rides `PaySplitChooseBefore` (v78): the prompt and the `set_pay_amount(0)` + split
/// gains sit at the rulebook PaySplitChoose position.
fn on_theirs(player_id: i32) -> card_sdk::Asked {
    // 「当有角色获得金钱」 -- the gainer is the payee (`target`), not `player_id`
    // (which is the payer, -1 on a print). Applicability is `other`.
    let src = ctx::trigger::target();
    let recorded = state::get(player_id, &rec_key(src));
    let amount = ctx::trigger::value();
    if !ctx::ask_yes(
        player_id,
        &Msg::new(key!("tsukushi_title")),
        &Msg::new(key!("tsukushi_take")).player_id("who", src),
    )? {
        return Ok(());
    }
    // 「将对方的X标记翻面」
    ctx::add_held_by_name(src, UP, -1, i32::MAX)?;
    ctx::add_held_by_name(src, DOWN, 1, i32::MAX)?;
    // 「以此效果获得的金钱数量不能超过记录数字+300，超出部分由原主获得」
    let cap = recorded + 300;
    let mine = amount.min(cap);
    let theirs = amount - mine;
    ctx::trigger::set_pay_amount(0);
    ctx::gain(
        player_id,
        mine,
        &Msg::new(key!("tsukushi_taken")).i("n", mine as i64),
    )?;
    if theirs > 0 {
        ctx::gain(
            src,
            theirs,
            &Msg::new(key!("tsukushi_excess")).i("n", theirs as i64),
        )?;
    }
    Ok(())
}

/// [自动]（1） 「当场上除你之外的玩家都拥有一枚翻面后的X标记时」.
fn can_cash(player_id: i32) -> Option<Msg> {
    if bandori_std::ctx::skill_blocked(player_id, "") {
        return Some(Msg::new(key!("skill_blocked")));
    }
    let all = (0..ctx::player_count())
        .filter(|&p| p != player_id && !ctx::player_out(p))
        .all(|p| ctx::held_count(p, DOWN) >= 1);
    if !all {
        return Some(Msg::new(key!("tsukushi_not_ready")));
    }
    None
}

/// [自动]（1）「移除所有X标记，你获得移除标记数量*800的资金（每次发动[自动]（1）技能时单个标记
/// 的收益减200，最低单标记收益200）」.
fn cash(player_id: i32) -> card_sdk::Asked {
    let mut n = 0;
    for p in 0..ctx::player_count() {
        let both = ctx::held_count(p, UP) + ctx::held_count(p, DOWN);
        if both > 0 {
            ctx::add_held_by_name(p, UP, -ctx::held_count(p, UP), i32::MAX)?;
            ctx::add_held_by_name(p, DOWN, -ctx::held_count(p, DOWN), i32::MAX)?;
            n += both;
        }
    }
    let rate = state::get(player_id, RATE).max(200);
    ctx::gain(
        player_id,
        n * rate,
        &Msg::new(key!("tsukushi_cash")).i("n", (n * rate) as i64),
    )?;
    // 「每次发动[自动]（1）技能时单个标记的收益减200，最低单标记收益200」
    state::set(player_id, RATE, (rate - 200).max(200));
    ctx::log(player_id, &Msg::new(key!("tsukushi_done")));
    Ok(())
}

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn cash_kani(player_id: i32) -> card_sdk::Asked {
    cash(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn declare_kani(player_id: i32) -> card_sdk::Asked {
    declare(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_gain_kani(player_id: i32) -> card_sdk::Asked {
    on_gain(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_theirs_kani(player_id: i32) -> card_sdk::Asked {
    on_theirs(player_id)
}
