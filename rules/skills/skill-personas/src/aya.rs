//! `skill:丸山彩:With~`
//!
//! 规则书（skill sheet, 丸山彩）:
//! > [自动]：
//! > （1）游戏开始后，自己获得5个正面[P✽P粉丝]，所有非Pastel✽Palettes玩家获得丸山彩的[主动]（1）技能。
//! > [主动]：
//! > （1）自己每次需要[支付]资金时：可选择将自己Y个正面[P✽P粉丝]变反。若如此做，依次进行以下操作：
//! > 1. 此次[支付]的分摊前金额减少Y×100（最低0）；
//! > 2. 如果自己是Pastel✽Palettes角色，则将Y个其他乐队玩家拥有的反面[P✽P粉丝]变正；否则，将所有Pastel✽Palettes角色的Y个反面[P✽P粉丝]变正。
//!
//! [自动]（1） opens the same way on every Pastel✽Palettes character -- 「游戏开始后，自己获得
//! 5个正面[P✽P粉丝]，所有非Pastel✽Palettes玩家获得X的[主动]（1）技能」 -- and only
//! the granted skill differs. The fan half is here; the grant half attaches the
//! named skill to each non-P◇P player.
//!
//! AYA-GRANT-01 (settled 2026-10-20): the clause names the character -- here
//! 「获得丸山彩的[主动]（1）技能」 -- so the grantee **does** run 丸山彩's [主动]（1）. That is the rulebook
//! text, not a mis-dispatch. `aya_flip_all_pp_clause2_crystal` pins the grantee
//! running 丸山彩's [主动]（1）. Each of `chisato` / `eve` likewise places its own named
//! skill.
//!
//! [主动]（1）'s 「分摊前」 is the figure *before* any split-pay divides it -- so the
//! cut applies to the whole, and the split happens afterwards.

use bandori_std::ctx;
use card_sdk::{key, Action, CardDef, Msg, On};
use skill_groups::fans;

pub const AYA: CardDef = CardDef::new(
    "skill:丸山彩:With~",
    &[
        // The (1) entry carries its own seal guard -- 「[拥有者]不可使用丸山彩…的
        // [主动]（1）技能」 (初次演出事故).
        On::Action(Action::DeckAtGameStart(
            "card.placed && (group_is(owner, 'Pastel✽Palettes'))",
            Some(press_gate),
            at_start,
        )),
        // 「此次支付的分摊前资金减少Y×100（最少0）」 -- the **pre-split** total
        // (「分摊前」), so this rides `payCombinedAddBefore` (PIPELINE-AUDIT Q2), not
        // the per-share `paySplitChoose`. A 「[分摊][支付]2000」 is cut to 1500 *before*
        // it divides, not 500 off each share.
        //
        // Rides `PayCombinedAddBefore` (v78), restoring the rulebook PayCombinedAdd
        // position: the interactive `ask_number` + `set_pay_amount` sits
        // immediately before the pure `PayCombinedAdd` filter stage (pre-split).
        On::Action(Action::PayCombinedAddBefore(
            "card.placed && (value > 0 && slot('ppFansUp') >= 1)",
            Some(mine),
            on_pay,
        )),
    ],
)
.rule();

fn press_gate(player_id: i32) -> bool {
    // 「[持续]：[拥有者]不可使用丸山彩…的[主动]（1）技能」 (初次演出事故) --
    // the (1) entry is the press. `skill_blocked` covers the seal tag, the
    // global `skillBlock`, and a `skillBlock` mark on the tile.
    !bandori_std::ctx::skill_blocked(player_id, "skill:丸山彩:With~:1")
}

fn mine(player_id: i32) -> bool {
    // The (2) automatic, still usable under 初次演出事故 -- its own clause tag,
    // plus the global seal / tile mark `skill_blocked` folds in.
    if bandori_std::ctx::skill_blocked(player_id, "skill:丸山彩:With~:2") {
        return false;
    }
    ctx::trigger::player_id() == player_id
}

/// [自动]（1）「游戏开始后，自己获得5个正面[P✽P粉丝]，所有非Pastel✽Palettes玩家获得丸山彩的
/// [主动]（1）技能」.
fn at_start(player_id: i32) -> card_sdk::Asked {
    // （1） belongs to the skill's own Pastel✽Palettes character, not to
    // the grantees of the (2) below -- the `group_is(owner, …)` condition owns that.
    // Grant via the band card; no band card on the board → no markers.
    let _ = fans::grant(player_id, 5, 0)?;
    // 「所有非Pastel✽Palettes玩家获得丸山彩的[主动]（1）技能」 -- a grant is the skill
    // rule placed on the grantee's field. `bind_skills` already puts a player's
    // own two there; this adds a third. The body runs for whoever presses it,
    // which is what 「自己」 in [主动]（1） then means for the grantee.
    for p in 0..ctx::player_count() {
        if p == player_id || ctx::player_out(p) || ctx::in_group(p, "Pastel✽Palettes") {
            continue;
        }
        ctx::place_card(p, "skill:丸山彩:With~", &Msg::new(key!("aya_granted")));
        ctx::log(p, &Msg::new(key!("aya_grant")).player_id("who", p));
    }
    Ok(())
}

/// [主动]（1）「自己每次需要支付资金时可选择将自己Y个正面[P✽P粉丝]变反，此次支付的
/// 分摊前资金减少Y×100（最少0）」.
/// Rides `PayCombinedAddBefore` (v78): the prompt picks Y, which drives both the
/// amount rewrite (`set_pay_amount`) and the fan flips.
fn on_pay(player_id: i32) -> card_sdk::Asked {
    // 「不可使用」 -- same gate as `mine`, repeated in the body.
    if bandori_std::ctx::skill_blocked(player_id, "Pastel✽Palettes") {
        return Ok(());
    }
    let amount = ctx::trigger::value();
    let up = fans::up(player_id);
    let y = ctx::ask_number(
        player_id,
        &Msg::new(key!("aya_title")),
        &Msg::new(key!("aya_ask")).i("n", amount as i64),
        0,
        up.min((amount + 99) / 100),
    )?;
    if y < 1 {
        return Ok(());
    }
    // 「将自己Y个正面[P✽P粉丝]变反」
    let _ = fans::flip_down(player_id, y)?;
    // 「此次支付的分摊前资金减少Y×100（最少0）」
    ctx::trigger::set_pay_amount((amount - y * 100).max(0));
    // 「如果自己是Pastel✽Palettes角色则将Y个其他乐队玩家拥有的反面[P✽P粉丝]
    // 变正，否则将所有Pastel✽Palettes角色的Y个反面[P✽P粉丝]变正」
    // Current non-PP implementation sends X = 1 per PP seat; see the spec's
    // text/implementation difference for the upstream Y wording.
    if ctx::in_group(player_id, "Pastel✽Palettes") {
        flip_others(player_id, y)?;
    } else {
        flip_all_pp()?;
    }
    ctx::log(player_id, &Msg::new(key!("aya_done")).i("n", y as i64));
    Ok(())
}

/// 「将Y个其他乐队玩家拥有的反面[P✽P粉丝]变正」 -- spread Y flips across the
/// other players who hold face-down fans. One `fans::flip_up` per seat (X =
/// the slice requested for that seat). TODO(规则书): 「将Y个…变正」 is a pool
/// of Y across others; if each seat instead receives the remaining Y as its
/// own effect X, overflow crystals would fire. Current reading = the slice.
fn flip_others(player_id: i32, mut y: i32) -> card_sdk::Asked {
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
    Ok(())
}

/// 「将所有Pastel✽Palettes角色的Y个反面[P✽P粉丝]变正」. The current helper
/// sends X = 1 per seat even when they hold 0 face-downs -- the effect still
/// hits them, so band [自动]（2） sees `X > down` and adds the overflow crystal.
fn flip_all_pp() -> card_sdk::Asked {
    for p in 0..ctx::player_count() {
        if ctx::player_out(p) || !ctx::in_group(p, "Pastel✽Palettes") {
            continue;
        }
        let _ = fans::flip_up(p, 1)?;
    }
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
pub fn on_pay_kani(player_id: i32) -> card_sdk::Asked {
    on_pay(player_id)
}
