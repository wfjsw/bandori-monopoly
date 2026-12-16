//! `AG:回家的路上绕个道`
//!
//! 规则书（docs/rulebook/cards.json, id `AG:回家的路上绕个道`）:
//! > 回家的路上绕个道：
//!
//! > （1）此卡可作为[反击]使用。
//!
//! > （2）依次进行以下操作：
//! > 1. 进行1次“Afterglow”式的移动，视为使用1次初始Afterglow角色的[主动]（1）效果。
//! > 2. 将用于确定下一次移动步数的[投掷]变更为1d6。
//!
//! an Afterglow-style move plan (or reverse a move) plus next roll 1d6.
//!
//! Reviewed 10/23/2026

use bandori_std::ctx::{self, trigger};
use card_sdk::abi::{prop, ChainKind, Dice};
use card_sdk::serde;
use card_sdk::{it, it_sub, Activation, CardText};
use card_sdk::{key, Action, CardDef, Declared, Filter, Msg, On, PlanValue};

///
/// TODO(规则书)[judgement] OPEN-afterglow式移动
/// (`docs/rulebook/spec/OPEN-QUESTIONS.md:224`): 「初始Afterglow角色」 is never named
/// in the book, so which [主动]（1） is 「"afterglow"式的移动」 is still open. The two Himari
/// rows are the same skill -- the pick is the parity, not a second character.
const PLANS: [&str; 4] = [
    "skill:美竹兰:叛逆的红挑染",
    "skill:宇田川巴:豚骨酱油拉面大姐",
    "skill:上原绯玛丽:大家一起迈出新的一步",
    "skill:上原绯玛丽:大家一起迈出新的一步",
];

pub const DETOUR: CardDef = CardDef::new(
    "AG:回家的路上绕个道",
    &[
        On::Play(
            "",
            // Gate: only allow play if the move is not blocked, and some
            // candidate [主动]（1） is activatable (docs/ACTIVATION.md §3 -- the
            // card's own activation depends on the skill's gate).
            Some(|player_id| {
                if let Some(reason) = rules_status::move_blocked(player_id) {
                    return Some(reason);
                }
                if !some_plan_fires(player_id) {
                    return Some(Msg::new(key!("detour_no_skill")));
                }
                None
            }),
            unused_body)
        // The four-way pick is part of *declaring* the play, not of running it
        // -- the activation cannot be cancelled once `hand.remove` commits
        // (docs/ACTIVATION.md §2). Decline = the card stays in hand.
        .declare_arg(pick_plan, play_with_plan),
        // G4: kind (DiceRollValue) is the category; `mine` + move fields are the
        // condition. Residual guard deleted -- nothing left.
        // > (1)此卡可作为反击使用
        // 规则书: 「(1)此卡可作为反击使用」
        On::Counteract(
            &[ChainKind::DiceRollResult], "actor == owner && move.roll != null && move.kind != Teleport",
            // TODO(规则书)（(1)此卡可作为反击使用）: The window opens at `diceRollResult`, after the main
            // move already latched `main_moved` (`cant_move` 2) and possibly for a roll
            // outside this seat's turn (1) -- both are expected here, so only the [停留] move
            // gate (3) refuses.
            Some(|player_id| {
                ctx::cant_move_code(player_id) != 3 && some_plan_fires(player_id)
            }),
            unused_body
            // TODO: This should not be pickable at all. Change it to act based on active skill card.
        ).declare_arg(pick_plan, counteract_with_plan),
        // The body-top applicability check (`state::get(NEXT_ROLL) == 0`) is
        // the condition now: the routine runs -- and flashes -- only when the
        // counteraction armed it.
        // > [主动]（1）进行一次 “afterglow”式的移动（视为使用一次初始Afterglow角色的
        // > [主动]（1）效果），并将下一次的移动掷骰变更为1d6
        On::Filter(Filter::DiceRollPlan("slot('latch:detour_next_roll') != 0 && slot('latch:detour_next_roll') == turn_key", None, next_roll))
            .prefetch(&[REVERSE], &[]),
        // One-shot consume of the armed next-roll rewrite, on the roll that the
        // plan just built (`diceRollPlan` -> the roll -> `diceRollValue` ->
        // `diceRollAfter`).
        // > [主动]（1）进行一次 “afterglow”式的移动（视为使用一次初始Afterglow角色的
        // > [主动]（1）效果），并将下一次的移动掷骰变更为1d6
        On::Action(Action::DiceRollAfter("slot('latch:detour_next_roll') != 0 && slot('latch:detour_next_roll') == turn_key", None, consume_next_roll)).silent(),
        // `TurnCtx` is rebuilt at every next_turn, including an extra turn.
        // Clear the old arm at every player's turn start, not just the owner's.
        On::Action(Action::TurnStartBefore(
            "slot('latch:detour_next_roll') != 0",
            None,
            consume_next_roll,
        ))
        .silent(),
        // 规则书: 「视为使用一次初始Afterglow角色的[主动]（1）效果」 -- the CiRCLE veto
        // armed by the reverse plan ends with the turn.
        On::Schedule("clear_no_reward", "", None, clear_no_reward),

    ],
)
.meta(&card_sdk::meta::CardMeta::new()
        .name(r#"回家的路上绕个道"#)
        .raw_name(r#"回家的路上绕个道"#)
        .tags(&[r#"手"#, r#"反击"#])
        .text(CardText::items(&[it(r#"此卡可作为[反击]使用。"#), it_sub(r#"依次进行以下操作："#, &[r#"进行1次“Afterglow”式的移动，视为使用1次初始Afterglow角色的[主动]（1）效果。"#, r#"将用于确定下一次移动步数的[投掷]变更为1d6。"#])]))
        // sheet cell C9
        .fields(&[("group", r#"Afterglow"#), ("owner", "")]));

/// Does some candidate 「[主动]（1）」 press entry admit right now? This is the
/// guard dependency the card's activation has on the skill's gate
/// (docs/ACTIVATION.md §3): 「视为使用一次初始Afterglow角色的[主动]（1）效果」 can only
/// fire when that [主动]（1） can fire.
///
/// Note this makes detour require a fire pot -- the Afterglow [主动]（1） gates read
/// `state_key::CHARGE`. That is the dependency asked for, not an accident.
fn some_plan_fires(player_id: i32) -> bool {
    PLANS
        .iter()
        .any(|id| ctx::query_guard(player_id, id, ctx::entry::PRESS))
}

/// The card's own activation argument -- nobody else uses the type
/// (docs/ACTIVATION.md §2). Not shared with any other card: only `postcard`
/// crosses, so the shape is ours to choose. `pub` so the `cfg(kani)`
/// `*_with_plan_kani` exports can name it in their signature.
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct DetourPick {
    /// Index into [`PLANS`].
    plan: i32,
    /// Unused: always -1 (`apply_plan` recomputes the aim from `plan`).
    tile: i32,
    /// Unused: always -1.
    seat: i32,
}

/// `kani::any()` for the two `*_with_plan_kani` exports the generated dispatch
/// calls (the buffer-ABI argument cannot be synthesised under Kani). `plan`
/// stays inside `PLANS`; the two unused fields stay at their real `-1`.
#[cfg(kani)]
impl kani::Arbitrary for DetourPick {
    fn any() -> Self {
        let plan: i32 = kani::any();
        kani::assume(plan >= 0 && plan < PLANS.len() as i32);
        DetourPick {
            plan,
            tile: -1,
            seat: -1,
        }
    }
}

/// Activation-argument collector (docs/ACTIVATION.md §2): which 「[主动]（1）」 to arm.
/// Options are exactly the candidates whose press entry admits -- the pick is
/// made before the activation commits, so a decline is still real.
fn pick_plan(player_id: i32) -> Declared<DetourPick> {
    // The label set is fixed and matches `PLANS` order; a candidate whose [主动]（1）
    // is not activatable is simply not offered. If none is, decline rather
    // than offering a pick that cannot work.
    let mut live: [bool; 4] = [false; 4];
    let mut any = false;
    for (i, id) in PLANS.iter().enumerate() {
        live[i] = ctx::query_guard(player_id, id, ctx::entry::PRESS);
        any |= live[i];
    }
    if !any {
        return Ok(Activation::Decline);
    }
    // Only offer the live plans, then map the pick back to a `PLANS` index.
    let keys = [
        key!("detour_opt_reverse"),
        key!("detour_opt_tomoe"),
        key!("detour_opt_odd"),
        key!("detour_opt_even"),
    ];
    let mut opts = alloc::vec::Vec::new();
    let mut map = alloc::vec::Vec::new();
    for i in 0..4 {
        if live[i] {
            opts.push(Msg::new(keys[i]));
            map.push(i);
        }
    }
    let k = ctx::ask_choice(
        player_id,
        &Msg::new(key!("detour_title")),
        &Msg::new(key!("detour_ask")),
        &opts,
    )?;
    Ok(Activation::Arg(DetourPick {
        plan: map[k.min(map.len() - 1)] as i32,
        tile: -1,
        seat: -1,
    }))
}

/// Constructor placeholder: `.declare_arg` replaces the body (docs/ACTIVATION.md §2).
const fn unused_body(_player_id: i32) -> card_sdk::Asked {
    Ok(())
}

fn play_with_plan(player_id: i32, pick: DetourPick) -> card_sdk::Asked {
    // TODO(规则书)[judgement] TODO(规则书)（视为使用一次初始Afterglow角色的[主动]（1） 规则书[主动]（1）: 「进行一次
    // "afterglow"式的移动（视为使用一次初始Afterglow角色的[主动]（1）效果）」 The pick was made at declaration
    // time (`pick_plan`); `pick.plan` is a [`PLANS`] index.
    apply_plan(player_id, pick);
    // The counteraction path's `NextRollFx` half is separate (below).
    ctx::plan::set_base_dice(1, 6, "（回家的路上绕个道）");
    ctx::log(
        player_id,
        &Msg::new(key!("detour_planned")).player_id("who", player_id),
    );
    Ok(())
}

/// `pick` is a [`PLANS`] index. 规则书: 「视为使用一次初始Afterglow角色的[主动]（1）效果」
fn apply_plan(player_id: i32, pick: DetourPick) {
    match pick.plan {
        0 => {
            // The walk already cloned the move, so a `set_reverse` here would not reach it;
            // the reverse rides the next plan instead, applied by the `DiceRollPlan` hook
            // ([`next_roll`]) that rewrites the roll -- the direction is read now, off the
            // move being countered.
            ctx::state::set(player_id, REVERSE, (ctx::plan::dir() >= 0) as i32);
            arm_no_reward(player_id);
        }
        2 => {
            // 规则书: the [主动]（1） effect -- only 上/下 tiles until the roll is spent;
            // the walk reads the frame's parity each step.
            ctx::plan::set_parity(1);
        }
        3 => {
            // 规则书: the [主动]（1） effect -- only 左/右 tiles. `0` canonicalizes to even.
            ctx::plan::set_parity(0);
        }
        _ => {
            let n = ctx::tile_count();
            let pos = ctx::player_pos(player_id);
            let b = ctx::tile_named("银河拉面馆");
            if n > 0 && pos >= 0 && b >= 0 {
                let forward = ctx::tile_forward(pos, ctx::position_of_tile(b));
                let toward = if forward <= n - forward { 1 } else { -1 };
                let start = (pos + toward * 10).rem_euclid(n);
                ctx::plan::set_start(start, "回家的路上绕个道");
            }
        }
    }
}

fn counteract_with_plan(player_id: i32, pick: DetourPick) -> card_sdk::Asked {
    let Some(_before) = trigger::move_roll() else {
        return Ok(());
    };

    // TODO: Call the skill card to apply the 2nd effect there.
    // This entire thing should splitted to a separate function to keep uniform to the
    // play handler.

    // TODO(规则书)[judgement]: 规则书[主动]（1）: 「进行一次 "afterglow"式的移动」 -- the pick was
    // made at declaration time (`pick_plan`); `pick` is a [`PLANS`] index. The
    // counter path writes the same `ctx::plan::*` the play path does --
    // `diceRollResult` runs inside the move frame and before `walk`, so the walk
    // reads these writes. See the judgement block at the foot of this file.
    ctx::state::set(player_id, REVERSE, 0);
    apply_plan(player_id, pick);
    // A counter's card is not placed; its explicitly conditioned hooks still
    // listen through the global CardDef dispatch.
    ctx::state::set(player_id, NEXT_ROLL, ctx::turn_key());
    ctx::log(
        player_id,
        &Msg::new(key!("detour_counteract")).player_id("who", player_id),
    );
    Ok(())
}

/// Armed when the counteraction fired; the next plan is the one it rewrites.
const NEXT_ROLL: &str = "latch:detour_next_roll";

/// The direction the reverse plan picked (1 = reverse the next walk), armed
/// beside [`NEXT_ROLL`] and consumed with it.
const REVERSE: &str = "latch:detour_reverse";

/// 规则书[主动]（1）: 「下一次的移动掷骰变更为1d6」 -- `DiceRollPlan` is the moment the dice
/// plan is being built, so this is where the override belongs. Pure: only the
/// dice reshape (and the reverse plan's direction flip). The one-shot latches
/// are consumed by [`consume_next_roll`] on `DiceRollAfter`.
fn next_roll(player_id: i32, v: PlanValue) -> PlanValue {
    PlanValue {
        base: Some(Dice { count: 1, sides: 6 }),
        reverse: (ctx::state::get(player_id, REVERSE) != 0)
            .then_some(true)
            .or(v.reverse),
        ..v
    }
}

/// Drop the one-shot [`NEXT_ROLL`] / [`REVERSE`] latches once the rewritten
/// roll has landed.
fn consume_next_roll(player_id: i32) -> card_sdk::Asked {
    ctx::state::set(player_id, NEXT_ROLL, 0);
    ctx::state::set(player_id, REVERSE, 0);
    Ok(())
}

// TODO: Remove
/// 规则书: 「视为使用一次初始Afterglow角色的[主动]（1）效果」 -- the reverse [主动]（1） carries
/// 「因该技能的效果反向移动[经过]CiRCLE时，不获得[CiRCLE奖励]」. The veto is `prop::NO_REWARD` on
/// the CiRCLE tile's `tile:circle` instance (`docs/TILES.md`), not a walk-plan
/// flag. This card is played from hand and leaves the field, so it cannot arm
/// the prop in a per-pass hook: it arms it here and schedules
/// [`clear_no_reward`] for the turn end, when the clause 「进行一次 "afterglow"式的移动」
/// is over. The reward step consumes the prop, so a walk that does pass CiRCLE
/// disarms it early.
fn arm_no_reward(player_id: i32) {
    let circle = ctx::tile_named("CiRCLE");
    if circle < 0 {
        return;
    }
    ctx::set_tile_prop(circle, prop::NO_REWARD, 1);
    ctx::at_turn_end(player_id, "clear_no_reward");
}

// TODO: Remove
/// The clause ends at the turn end -- disarm the veto this card armed.
fn clear_no_reward(_player_id: i32) -> card_sdk::Asked {
    let circle = ctx::tile_named("CiRCLE");
    if circle >= 0 {
        ctx::set_tile_prop(circle, prop::NO_REWARD, 0);
    }
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
// The arg-taking bodies' wrappers take the activation argument so a proof
// drives the real shape (docs/ACTIVATION.md §2; rules/kani BodyShape::ActionArg).
#[cfg(kani)]
#[inline(always)]
pub fn play_with_plan_kani(player_id: i32, pick: DetourPick) -> card_sdk::Asked {
    play_with_plan(player_id, pick)
}

#[cfg(kani)]
#[inline(always)]
pub fn counteract_with_plan_kani(player_id: i32, pick: DetourPick) -> card_sdk::Asked {
    counteract_with_plan(player_id, pick)
}

#[cfg(kani)]
#[inline(always)]
pub fn pick_plan_kani(player_id: i32) -> card_sdk::Declared<DetourPick> {
    pick_plan(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn next_roll_kani(player_id: i32, v: card_sdk::PlanValue) -> card_sdk::PlanValue {
    next_roll(player_id, v)
}

#[cfg(kani)]
#[inline(always)]
pub fn consume_next_roll_kani(player_id: i32) -> card_sdk::Asked {
    consume_next_roll(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn clear_no_reward_kani(player_id: i32) -> card_sdk::Asked {
    clear_no_reward(player_id)
}
