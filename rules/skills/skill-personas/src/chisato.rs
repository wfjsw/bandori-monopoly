//! `skill:白鹭千圣:保持坦率的你`
//!
//! 规则书（skill sheet, 白鹭千圣）:
//! > [自动]：
//! > （1）游戏开始后，自己获得5个正面[P✽P粉丝]，所有非Pastel✽Palettes玩家获得白鹭千圣的[主动]（1）技能。
//! > [主动]：
//! > （1）自己每次[收取]资金时：可选择将自己Y个正面[P✽P粉丝]变反。若如此做，依次进行以下操作：
//! > 1. 此次[收取]的分摊前金额增加Y×100；
//! > 2. 如果自己是Pastel✽Palettes角色，则将Y个其他乐队玩家拥有的反面[P✽P粉丝]变正；否则，将所有Pastel✽Palettes角色的Y个反面[P✽P粉丝]变正。
//!
//! [自动]（1）'s grant is the skill rule placed on the grantee's field (see
//! [`super::aya`]). [主动]（1） is 丸山彩's [主动]（1） with the sign flipped: a *gain*
//! goes up rather than a payment going down, and the fan tail is identical.

use bandori_std::ctx;
use card_sdk::{key, Action, CardDef, Msg, On};
use skill_groups::fans;

pub const CHISATO: CardDef = CardDef::new(
    "skill:白鹭千圣:保持坦率的你",
    &[
        // The (1) entry carries its own seal guard -- 「[拥有者]不可使用…白鹭千圣…的
        // [主动]（1）技能」 (初次演出事故).
        On::Action(Action::DeckAtGameStart(
            "card.placed && (group_is(owner, 'Pastel✽Palettes'))",
            Some(press_gate),
            at_start,
        )),
        // 「此次获得的分摊前数量增加Y×100」 -- the **pre-split** total (「分摊前」),
        // so this rides `payCombinedAddBefore` (PIPELINE-AUDIT Q2), not the per-share
        // `paySplitChoose`. 「自己每次收取资金时」 -- the skill fires on *receiving*
        // money, so the hook's `target` (the payee) is the skill owner. A print
        // (game -> player) carries `target = me`, `player_id = -1`.
        //
        // Rides `PayCombinedAddBefore` (v78), restoring the rulebook PayCombinedAdd
        // position: the interactive `ask_number` + `set_pay_amount` sits
        // immediately before the pure `PayCombinedAdd` filter stage (pre-split).
        On::Action(Action::PayCombinedAddBefore(
            "card.placed && (target == owner && value > 0 && slot('ppFansUp') >= 1)",
            Some(mine),
            on_gain,
        )),
    ],
)
.rule();

fn press_gate(player_id: i32) -> bool {
    // 「[持续]：[拥有者]不可使用…白鹭千圣…的[主动]（1）技能」 (初次演出事故) --
    // the (1) entry is the press. `skill_blocked` covers the seal tag, the
    // global `skillBlock`, and a `skillBlock` mark on the tile.
    !bandori_std::ctx::skill_blocked(player_id, "skill:白鹭千圣:保持坦率的你:1")
}

fn mine(player_id: i32) -> bool {
    // The (2) automatic, still usable under 初次演出事故 -- its own clause tag
    // plus the global seal / tile mark `skill_blocked` folds in.
    !bandori_std::ctx::skill_blocked(player_id, "skill:白鹭千圣:保持坦率的你:2")
}

/// （1）「游戏开始后获得5个正面[P✽P粉丝]，所有非Pastel✽Palettes玩家获得白鹭千圣的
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
            "skill:白鹭千圣:保持坦率的你",
            &Msg::new(key!("chisato_granted")),
        );
    }
    Ok(())
}

/// [主动]（1）「自己每次收取资金时可选择将自己Y个正面[P✽P粉丝]变反，此次获得的分摊前
/// 数量增加Y×100」 -- the gain is `to == me` and the figure is the amount.
/// Rides `PayCombinedAddBefore` (v78): the prompt picks Y, which drives both the
/// amount rewrite (`set_pay_amount`) and the fan flips.
fn on_gain(player_id: i32) -> card_sdk::Asked {
    let amount = ctx::trigger::value();
    let up = fans::up(player_id);
    let mut y = ctx::ask_number(
        player_id,
        &Msg::new(key!("chisato_title")),
        &Msg::new(key!("chisato_ask")).i("n", amount as i64),
        0,
        up,
    )?;
    if y < 1 {
        return Ok(());
    }
    let _ = fans::flip_down(player_id, y)?;
    // 「此次获得的分摊前数量增加Y×100」
    ctx::trigger::set_pay_amount(amount + y * 100);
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
    ctx::log(player_id, &Msg::new(key!("chisato_done")).i("n", y as i64));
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
pub fn on_gain_kani(player_id: i32) -> card_sdk::Asked {
    on_gain(player_id)
}
