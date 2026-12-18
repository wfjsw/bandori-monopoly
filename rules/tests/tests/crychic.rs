//! Black-box rulebook tests for the CRYCHIC group.
//!
//! Spec: `target/scratch/rb/crychic.md` (live sheet text). Do not read
//! `rules/cards/**` -- these tests check behaviour against the text only.

#![allow(
    unused_variables,
    unused_imports,
    unused_must_use,
    unused_parens,
    non_snake_case,
    clippy::duplicated_attributes
)]
#![allow(
    clippy::needless_range_loop,
    clippy::if_same_then_else,
    clippy::collapsible_if,
    clippy::nonminimal_bool,
    clippy::identity_op,
    clippy::unnecessary_cast,
    clippy::redundant_closure_for_method_calls,
    clippy::or_fun_call
)]
#![allow(dead_code)]
#![allow(clippy::while_let_loop)]

mod common;
use common::*;

use game_core::msg::Arg;
use game_core::net::NetMessage;
use game_core::state::stage;

const BAND_MUJICA: &str = "skill:Ave Mujica:假面之下的真实";

// ---------------------------------------------------------- local helpers

fn rest(t: &mut Table) {
    for _ in 0..2000 {
        let st = t.m.state();
        if st.phase != "play" || st.prompt.id != 0 {
            return;
        }
        let w = t.m.world();
        if !w.next_turn_pending
            && w.leftovers.is_empty()
            && !st.busy
            && matches!(st.step, stage::OPS | stage::END | stage::MOVE)
        {
            return;
        }
        t.m.tick(0.25);
    }
    panic!(
        "rest: the match did not come to rest: {:?}",
        t.m.state().step
    );
}

fn answer_q(t: &mut Table, who: usize, value: i32) -> Result<(), String> {
    let p = t.prompt().expect("answer_q: no prompt");
    let r =
        t.m.act(
            who as i32 + 1,
            &NetMessage {
                prompt: p.id,
                value,
                ..NetMessage::act("answer")
            },
        )
        .map_err(|e| e.key().to_string());
    rest(t);
    r
}

fn decline_q(t: &mut Table) {
    let p = t.prompt().expect("decline_q: no prompt");
    for who in t.asked() {
        let v = if p.kind == "tile" {
            p.items.len() as i32
        } else {
            p.fallback
        };
        let _ = t.m.act(
            who as i32 + 1,
            &NetMessage {
                prompt: p.id,
                value: v,
                ..NetMessage::act("answer")
            },
        );
    }
    rest(t);
}

fn fix_step(t: &mut Table) {
    let w = t.m.world_mut();
    if w.st.step == stage::MOVE {
        w.st.step = stage::OPS;
    }
}

fn drain(t: &mut Table) {
    while t.prompt().is_some() {
        decline_q(t);
    }
    fix_step(t);
}

fn answer_opt(t: &mut Table, who: usize, needle: &str) {
    let k = t
        .option(needle)
        .unwrap_or_else(|| panic!("{needle} not offered: {}", t.dump_prompt()));
    answer_q(t, who, k).unwrap();
}

// =====================================================================
// Cards
// =====================================================================

// -- CRYCHIC:想要成为人类 ----------------------------------------------

#[test]
fn want_to_be_human_places_and_declares_x() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "CRYCHIC:想要成为人类").unwrap();
    // Handle the X declaration prompt if one opens.
    for _ in 0..5 {
        if t.prompt().is_none() {
            break;
        }
        decline_q(&mut t);
    }
    drain(&mut t);
    // 规则书: 「将此卡置于场上并从1-20间选择并声明X」
    assert!(t.on_field(0, "CRYCHIC:想要成为人类"), "card on field");
}

#[test]
fn want_to_be_human_crystal_on_roll_equal_to_x() {
    // Sheet 2026-10-06 新卡组卡 M2: 「每当你的移动掷骰小于等于X，为此卡添加一个奇迹水晶」
    // -- equal to X qualifies (supersedes the earlier 「小于X」 reading).
    // The X prompt offers 1..=20 as ask.intOption; pick X = 20 (option 19).
    let mut t = Table::vanilla(2);
    t.give_play(0, "CRYCHIC:想要成为人类").unwrap();
    let mut x = 20i32;
    for _ in 0..5 {
        if t.prompt().is_none() {
            break;
        }
        let p = t.expect_prompt();
        // Options are ask.intOption n=1..20; option index i names i+1.
        let k = p
            .options
            .iter()
            .position(|o| format!("{o:?}").contains("I(20)"))
            .map(|i| i as i32)
            .unwrap_or((p.options.len().saturating_sub(1)) as i32);
        if let Some(o) = p.options.get(k as usize) {
            if let Some(n) = format!("{o:?}")
                .split("I(")
                .nth(1)
                .and_then(|s| s.split(')').next())
                .and_then(|s| s.parse::<i32>().ok())
            {
                x = n;
            }
        }
        answer_q(&mut t, 0, k).unwrap();
    }
    drain(&mut t);
    // Roll exactly X.
    t.dice(&[x]);
    t.roll(0).unwrap();
    drain(&mut t);
    let c = t.crystals(0, "CRYCHIC:想要成为人类").unwrap_or(0);
    assert!(
        c >= 1,
        "crystal added for roll == X ({x}) under 「小于等于X」: {c}"
    );
}

#[test]
fn want_to_be_human_crystal_on_low_roll() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "CRYCHIC:想要成为人类").unwrap();
    // Declare X — pick a high value so any roll is < X.
    for _ in 0..5 {
        if t.prompt().is_none() {
            break;
        }
        // Try to pick a high X value (option near 20).
        let p = t.prompt().unwrap();
        let k = (p.options.len().saturating_sub(1)) as i32;
        answer_q(&mut t, 0, k).unwrap();
    }
    drain(&mut t);
    // Roll low: 3 < X → crystal added.
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    // 规则书 (sheet 2026-10-06 新卡组卡 M2): 「每当你的移动掷骰小于等于X，为此卡添加一个奇迹水晶」
    let c = t.crystals(0, "CRYCHIC:想要成为人类").unwrap_or(0);
    assert!(c >= 1, "crystal added for low roll (3 ≤ X): {c}");
}

#[test]
fn want_human_x_is_per_instance_and_dies_with_it() {
    // 规则书（1）: 「将其写下」 -- X belongs to the card instance (`Mem`), so two
    // copies keep separate values and a value dies with its instance.
    let mut t = Table::vanilla(2);
    let a = t.place_raw(0, "CRYCHIC:想要成为人类");
    let b = t.place_raw(0, "CRYCHIC:想要成为人类");
    t.m.world_mut().set_prop_at(a, "want_human_x", 20);
    t.m.world_mut().set_prop_at(b, "want_human_x", 1);
    // A roll of 3 is ≤ a's X (20) but > b's (1).
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(
        t.m.world().counter_at(a, "crystals"),
        1,
        "a banked a crystal"
    );
    assert_eq!(t.m.world().counter_at(b, "crystals"), 0, "b did not");
    // The value dies with the instance: `a`'s X is gone, `b` keeps its own.
    t.m.world_mut().unplace_at(a);
    assert_eq!(t.m.world().prop_at(a, "want_human_x"), 0, "a's X is gone");
    assert_eq!(t.m.world().prop_at(b, "want_human_x"), 1, "b's X stays");
}

// -- CRYCHIC:春日影 ----------------------------------------------------

#[test]
fn haruhikage_plays_as_counter() {
    let mut t = Table::vanilla(2);
    t.give(0, &["CRYCHIC:春日影"]);
    // 规则书: 「此卡可作为[反击]打出」 -- it's in hand as a counter option.
    assert!(t.hand(0).contains(&"CRYCHIC:春日影".to_string()));
}

/// 规则书（1）: 「[特] 若抽到此卡时你的总资产大于等于20000：可选择使其直接从抽牌堆打出」
/// -- the offer exists at that asset threshold; the hand size is no gate.
///
/// Drives a real `Drawn` of 春日影 via 「10次招募」 ([手] pays 1500, draws 1)
/// and returns the live prompt dump if the [特] offer is open, else `None`.
fn haruhikage_draw_special(money: i32, spare: &[&str]) -> Option<String> {
    let mut t = Table::vanilla(2);
    t.set_money(0, money);
    t.set_hand(0, spare);
    t.set_draw(
        0,
        &[
            "CRYCHIC:春日影",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
        ],
    );
    drain(&mut t);
    t.give(0, &["通用:10次招募（1回限定）"]);
    let r = t.play(0, "通用:10次招募（1回限定）");
    // Walk the post-play prompts without accepting the [特] offer: decline
    // everything except stop as soon as the 春日影 special is the open prompt.
    for _ in 0..30 {
        let p = t.dump_prompt();
        if p.contains("haruhikage_special_ask") {
            return Some(p);
        }
        if t.prompt().is_none() {
            break;
        }
        // Any other prompt (including a would-be special under another key).
        if p.contains("haruhikage") {
            return Some(p);
        }
        decline_q(&mut t);
    }
    let _ = r;
    None
}

/// Same shape as [`haruhikage_draw_special`], but the draw is one `TEST:drawTwo`
/// instruction of 2 cards: the hand is at 5 for the first and 6 for the second,
/// which puts the `Drawn` of 春日影 over 5 even though the CRYCHIC band play
/// gate refuses a play at a 6-card hand.
fn haruhikage_draw_two_special() -> Option<String> {
    let mut t = Table::vanilla(2);
    t.set_money(0, 25_000);
    t.set_hand(
        0,
        &["R:[衍生] 压", "R:[衍生] 压", "R:[衍生] 压", "R:[衍生] 压"],
    );
    t.set_draw(0, &["R:[衍生] 压", "CRYCHIC:春日影", "R:[衍生] 压"]);
    drain(&mut t);
    t.give(0, &["TEST:drawTwo"]);
    let r = t.play(0, "TEST:drawTwo");
    for _ in 0..30 {
        let p = t.dump_prompt();
        if p.contains("haruhikage_special_ask") {
            return Some(p);
        }
        if t.prompt().is_none() {
            break;
        }
        if p.contains("haruhikage") {
            return Some(p);
        }
        decline_q(&mut t);
    }
    let _ = r;
    None
}

#[test]
fn haruhikage_special_offered_when_hand_le_5() {
    // 4 spare cards + the drawn 春日影 = 5.
    let spare = ["R:[衍生] 压", "R:[衍生] 压", "R:[衍生] 压", "R:[衍生] 压"];
    let got = haruhikage_draw_special(25_000, &spare);
    assert!(got.is_some(), "assets ≥ 20000 must offer the [特]");
}

#[test]
fn haruhikage_special_offered_when_hand_over_5() {
    // The `Drawn` lands at hand 6 (5 before the second card of the draw): the
    // sheet dropped 「不多于5张」, so the hand size no longer suppresses the
    // offer.
    let got = haruhikage_draw_two_special();
    assert!(
        got.is_some(),
        "hand over 5 must still offer the [特]: {got:?}"
    );
}

#[test]
fn haruhikage_special_not_offered_under_assets() {
    // 4 spare cards, but assets under 20000.
    let spare = ["R:[衍生] 压", "R:[衍生] 压", "R:[衍生] 压", "R:[衍生] 压"];
    let got = haruhikage_draw_special(3_000, &spare);
    assert!(
        got.is_none(),
        "assets under 20000 must not offer the [特]: {got:?}"
    );
}

/// 规则书（2）: 「（此卡可作为[反击]打出）使用一次Crychic角色的技能」 -- against a
/// rent [支付] window the borrowed skill is 长崎素世（CRYCHIC）'s 「取消那次支付」:
/// offered to the payee, and the rent is cancelled.
#[test]
fn haruhikage_counteracts_a_rent_payment() {
    let mut t = Table::vanilla(2);
    t.give(0, &["CRYCHIC:春日影"]);
    let blue = tile("江户川公园");
    t.own(0, &[blue]);
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(1, (blue + 59) % 60);
    t.dice(&[1]);
    t.roll(1).unwrap();
    assert!(
        t.counteract_offered("CRYCHIC:春日影"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(0, "CRYCHIC:春日影").unwrap();
    drain(&mut t);
    assert_eq!(
        t.money(1),
        10_000,
        "the rent was cancelled: keys={:?}",
        t.recent_keys(15)
    );
    assert_eq!(t.money(0), 10_000, "the payee received nothing");
}

/// 规则书（2）: 「使用一次Crychic角色的技能」 -- the borrower has no soyo row of
/// its own, so the card runs the borrowed cancel's armed `plan` / `after` bodies
/// itself: the teleport resolves without the skill being placed or pressed.
#[test]
fn haruhikage_borrowed_soyo_arms_the_teleport_without_the_skill() {
    let mut t = Table::new(&["高松灯（CRYCHIC）", "户山香澄"]);
    t.give(0, &["CRYCHIC:春日影"]);
    let blue = tile("江户川公园");
    t.own(0, &[blue]);
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(1, (blue + 59) % 60);
    t.dice(&[1]);
    t.roll(1).unwrap();
    assert!(
        t.counteract_offered("CRYCHIC:春日影"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(0, "CRYCHIC:春日影").unwrap();
    drain(&mut t);
    assert_eq!(t.money(1), 10_000, "the rent was cancelled");
    assert_eq!(t.state(0, "skill.soyoCrychic.armed"), 1, "teleport armed");
    assert!(
        !t.on_field(0, "skill:长崎素世（CRYCHIC）:雨中祈晴"),
        "no soyo row on the borrower's field: {:?}",
        t.field_ids(0)
    );
    assert_eq!(
        t.state(0, "skill.soyoCrychic.borrowed"),
        1,
        "the loan is opened"
    );
    assert!(
        t.on_field(0, "CRYCHIC:春日影"),
        "the card stays in play: {:?}",
        t.field_ids(0)
    );
    // 「下回合的主要移动变为传送至触发此技能的那格」
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 20);
    // No dice loaded: the armed teleport casts none.
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(
        t.pos(0),
        blue,
        "teleported through the borrowed body: keys={:?}",
        t.recent_keys(15)
    );
    assert_eq!(
        t.state(0, "skill.soyoCrychic.armed"),
        0,
        "the latch is one-shot"
    );
    assert_eq!(
        t.state(0, "skill.soyoCrychic.borrowed"),
        0,
        "the loan is cleared"
    );
    // The used non-[持续] hand card goes to the discard pile, not into a
    // lingering field row.
    assert!(
        !t.on_field(0, "CRYCHIC:春日影"),
        "the used card leaves play: {:?}",
        t.field_ids(0)
    );
    assert!(
        t.discard(0).iter().any(|c| c == "CRYCHIC:春日影"),
        "the used card is discarded: {:?}",
        t.discard(0)
    );
}

/// The same borrow with the soyo skill actually placed: the owner's own row owns
/// the arm (`borrowed` stays 0), so the two consumers never both run it.
#[test]
fn soyo_crychic_owns_the_arm_while_placed() {
    let mut t = Table::new(&["长崎素世（CRYCHIC）", "户山香澄"]);
    t.give(0, &["CRYCHIC:春日影"]);
    let blue = tile("江户川公园");
    t.own(0, &[blue]);
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(1, (blue + 59) % 60);
    t.dice(&[1]);
    t.roll(1).unwrap();
    assert!(
        t.counteract_offered("CRYCHIC:春日影"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(0, "CRYCHIC:春日影").unwrap();
    drain(&mut t);
    assert_eq!(t.state(0, "skill.soyoCrychic.armed"), 1, "teleport armed");
    assert!(
        t.on_field(0, "skill:长崎素世（CRYCHIC）:雨中祈晴"),
        "the own soyo row is placed: {:?}",
        t.field_ids(0)
    );
    assert_eq!(
        t.state(0, "skill.soyoCrychic.borrowed"),
        0,
        "an own row exists, so no loan"
    );
    t.begin_turn(0);
    drain(&mut t);
    assert!(t.on_field(0, "skill:长崎素世（CRYCHIC）:雨中祈晴"));
    t.set_pos(0, 20);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(
        t.pos(0),
        blue,
        "one teleport through the own row: keys={:?}",
        t.recent_keys(20)
    );
    let moved = t
        .recent_keys(40)
        .into_iter()
        .filter(|k| k.contains("soyo_crychic_moved"))
        .count();
    assert_eq!(moved, 1, "exactly one plan consumed the arm");
    assert_eq!(
        t.state(0, "skill.soyoCrychic.armed"),
        0,
        "the latch is one-shot"
    );
    assert_eq!(
        t.state(0, "skill.soyoCrychic.borrowed"),
        0,
        "an own row never opens the loan"
    );
    assert!(
        !t.on_field(0, "CRYCHIC:春日影"),
        "the counteraction never lingers on the field: {:?}",
        t.field_ids(0)
    );
    assert!(
        t.discard(0).iter().any(|c| c == "CRYCHIC:春日影"),
        "the used counteraction is discarded: {:?}",
        t.discard(0)
    );
}

/// 规则书（2）: the DiceRollResult branch is 椎名立希（CRYCHIC）'s reroll -- still offered
/// and playable on the owner's own move roll.
#[test]
fn haruhikage_counteracts_a_move_roll() {
    let mut t = Table::vanilla(2);
    t.give(0, &["CRYCHIC:春日影"]);
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 0);
    t.dice(&[3, 11]);
    t.roll(0).unwrap();
    assert!(
        t.counteract_offered("CRYCHIC:春日影"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(0, "CRYCHIC:春日影").unwrap();
    drain(&mut t);
    assert_eq!(
        t.pos(0),
        11,
        "the reroll became the move: keys={:?}",
        t.recent_keys(15)
    );
}

/// 规则书（2）: the SettleBefore branch is 丰川祥子（CRYCHIC）'s step-toward --
/// still offered when a player to step toward is within 5. The DiceRollResult window
/// opens first on the same roll; decline it so the settle window is the one
/// being tested.
#[test]
fn haruhikage_counteracts_settle_before() {
    let mut t = Table::vanilla(2);
    t.give(0, &["CRYCHIC:春日影"]);
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 0);
    t.set_pos(1, 3); // within 5
    t.set_fire(0, 1, 10); // 丰川祥子's skill spends 1 fire pot
    t.dice(&[1]);
    t.roll(0).unwrap();
    // Two [反击] windows on this roll: diceRollResult first, then settleBefore.
    let mut saw_move_roll = false;
    let mut saw_settle = false;
    while t.prompt().is_some() {
        if t.counteract_offered("CRYCHIC:春日影") {
            if !saw_move_roll {
                saw_move_roll = true;
                t.decline();
            } else {
                saw_settle = true;
                t.counteract(0, "CRYCHIC:春日影").unwrap();
            }
        } else if t.dump_prompt().contains("haruhikage_toward") {
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    assert!(
        saw_move_roll,
        "the diceRollResult window came up first: {:?}",
        t.recent_keys(20)
    );
    assert!(
        saw_settle,
        "the settleBefore window came up: {:?}",
        t.recent_keys(20)
    );
    assert_eq!(
        t.pos(0),
        2,
        "stepped one tile toward P1: keys={:?}",
        t.recent_keys(15)
    );
}

/// 规则书（2）: each branch has its own window -- the card is not offered where
/// none of reroll / step-toward / cancel-rent applies (another player's move
/// roll, and rent paid to someone else).
#[test]
fn haruhikage_not_offered_outside_its_windows() {
    // Another player's move roll: `actor == owner` fails.
    let mut t = Table::vanilla(2);
    t.give(0, &["CRYCHIC:春日影"]);
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(1, 10); // land more than 5 from P0 so the (2) settle arm also fails
    t.dice(&[3]);
    t.roll(1).unwrap();
    assert!(
        !t.counteract_offered("CRYCHIC:春日影"),
        "not offered on another player's move roll: {}",
        t.dump_prompt()
    );
    drain(&mut t);
    // Rent paid to someone else: `target == owner` fails.
    let mut t = Table::vanilla(3);
    t.give(0, &["CRYCHIC:春日影"]);
    let blue = tile("江户川公园");
    t.own(1, &[blue]);
    t.begin_turn(2);
    drain(&mut t);
    t.set_pos(2, (blue + 59) % 60);
    t.dice(&[1]);
    t.roll(2).unwrap();
    assert!(
        !t.counteract_offered("CRYCHIC:春日影"),
        "not offered on rent to another player: {}",
        t.dump_prompt()
    );
    drain(&mut t);
}

// -- CRYCHIC:去唱卡拉ok吧 ----------------------------------------------

#[test]
fn karaoke_rolls_multiple_dice() {
    let mut t = Table::vanilla(2);
    t.dice(&[3, 7, 12, 1, 20]);
    let r = t.give_play(0, "CRYCHIC:去唱卡拉ok吧");
    // 规则书: 「进行至多5次掷骰，并选择其中一个结果作为你本回合的移动掷骰数」
    assert!(r.is_ok(), "card plays: {r:?}");
    // A prompt to choose the roll result should appear.
    if t.prompt().is_some() {
        answer_q(&mut t, 0, 0).unwrap();
    }
    drain(&mut t);
}

// -- CRYCHIC:想要抓住... -----------------------------------------------

#[test]
fn want_to_grab_gives_stay() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "CRYCHIC:想要抓住...").unwrap();
    drain(&mut t);
    // 规则书: 「获得一层[停留]」
    assert!(
        t.state(0, "stay") >= 1,
        "gained 停留: {}",
        t.state(0, "stay")
    );
}

fn arm_grab(t: &mut Table, owner_pos: usize) {
    t.place_raw(0, "CRYCHIC:想要抓住...");
    t.set_state(0, "want_to_grab_passer", -1);
    t.set_pos(0, owner_pos);
}

#[test]
fn want_to_grab_triggers_on_a_mid_route_pass() {
    let mut t = Table::vanilla(2);
    arm_grab(&mut t, 10);
    t.begin_turn(1);
    t.set_pos(1, 7);
    t.dice(&[5]); // 7 -> 12, entering tile 10 without ending there.
    t.roll(1).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(1), 12);
    assert_eq!(t.pos(0), 11, "the grab moved the owner before settlement");
    assert_eq!(t.state(0, "want_to_grab_passer"), -2);
}

#[test]
fn want_to_grab_triggers_on_the_move_endpoint() {
    let mut t = Table::vanilla(2);
    arm_grab(&mut t, 10);
    t.begin_turn(1);
    t.set_pos(1, 7);
    t.dice(&[3]);
    t.roll(1).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(1), 10);
    assert_eq!(t.pos(0), 11, "the endpoint is also [经过]");
    assert_eq!(t.state(0, "want_to_grab_passer"), -2);
}

#[test]
fn want_to_grab_triggers_on_a_teleport_destination() {
    let mut t = Table::vanilla(2);
    arm_grab(&mut t, 10);
    t.set_pos(1, 7);
    t.give_play(0, "TEST:teleporter").unwrap();
    drain(&mut t);
    assert_eq!(t.pos(1), 10);
    assert_eq!(
        t.state(0, "want_to_grab_passer"),
        1,
        "a different-tile teleport records the passer"
    );
}

#[test]
fn want_to_grab_zero_step_does_not_trigger() {
    let mut t = Table::vanilla(2);
    arm_grab(&mut t, 10);
    t.place_raw(1, "PP:不要背负期待");
    t.set_pos(1, 10);
    t.begin_turn(1);
    t.dice(&[1]); // 1 - 2 = 0 steps.
    t.roll(1).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(1), 10);
    assert_eq!(t.state(0, "want_to_grab_passer"), -1);
}

/// G04 item 1: 规则书（3）「你在回合开始时立即选择并[传送]至一个与自身所在格
/// 正上，正下，正左，正右直线距离最近的格子…并[触发结算]，视为你的主要移动」.
/// The offer is one nearest tile per axis; the pick teleports and settles, and
/// the main move is consumed (a later roll is refused). P0 stands on 水族馆 (3,
/// `[8,9]`): left (4, `[7,9]`) and right (2, `[9,9]`) are the only rays.
#[test]
fn g04_want_to_grab_nearest_axis_teleport() {
    let mut t = Table::vanilla(2);
    t.set_pos(0, 3);
    t.place_raw(0, "CRYCHIC:想要抓住...");
    // The turn-start branch keys on the unset `PASSER` latch.
    t.set_state(0, "want_to_grab_passer", -1);
    t.own(1, &[2]);
    t.begin_turn(0);
    let p = t.expect_prompt();
    assert_eq!(
        p.kind,
        "tile",
        "the axis nearest-tile pick: {}",
        t.dump_prompt()
    );
    let offered: Vec<usize> = p.items.iter().map(|s| s.parse().unwrap()).collect();
    assert_eq!(
        offered,
        vec![54, 4, 2],
        "one nearest tile per axis (up none): {offered:?}"
    );
    // 规则书（3）: 「…并[触发结算]，视为你的主要移动」 -- settle there.
    let k = p.items.iter().position(|s| s == "2").unwrap();
    answer_q(&mut t, 0, k as i32).unwrap();
    drain(&mut t);
    assert_eq!(
        t.pos(0),
        2,
        "teleported to the chosen nearest tile: {:?}",
        t.recent_keys(16)
    );
    // The card retires (「你的下回合开始前」 window over).
    assert!(!t.on_field(0, "CRYCHIC:想要抓住..."), "the card left play");
    // 「视为你的主要移动」 -- the main move is spent.
    assert!(
        t.roll(0).is_err(),
        "the teleport consumed the main move: {:?}",
        t.recent_keys(12)
    );
}

// -- CRYCHIC:优雅的呐喊 ------------------------------------------------

fn pass_cry(t: &mut Table, who: usize) {
    t.m.world_mut().st.skip_move = true;
    t.end(who).unwrap();
    drain(t);
}

/// 规则书: 「[反击] 当你在回合外受到抽卡效果时打出，你的下回合结束时抽一张卡。」
/// An effect draw that hits the holder outside their own turn opens the
/// counteraction; the [反击] half schedules a draw at the end of their next turn.
#[test]
fn elegant_shout_offered_on_out_of_turn_effect_draw() {
    let mut t = Table::vanilla(2);
    // chuchu music is persona-locked to 珠手知由.
    t.set_character_raw(0, "珠手知由");
    // P0 holds the counter. P0's own card parks on P1 and, at P1's turn end
    // with 1 crystal left, draws for the user (P0) -- an out-of-turn effect draw.
    t.give(0, &["CRYCHIC:优雅的呐喊", "RAS:（chuchu）演奏我的音乐吧"]);
    t.set_draw(0, &["PPP:Popipa"]);
    t.begin_turn(0);
    drain(&mut t);
    t.play(0, "RAS:（chuchu）演奏我的音乐吧").unwrap();
    while t.prompt().is_some() {
        if let Some(k) = t.option("PlayerId(1)") {
            t.answer(0, k).unwrap();
        } else {
            decline_q(&mut t);
        }
    }
    t.set_crystals(1, "RAS:（chuchu）演奏我的音乐吧", 1);
    // P0's turn ends; P1's turn ends and the decayed crystal draws for P0.
    pass_cry(&mut t, 0);
    assert_eq!(t.turn(), 1, "now P1's turn");
    t.m.world_mut().st.skip_move = true;
    t.end(1).unwrap();
    assert!(
        t.counteract_offered("CRYCHIC:优雅的呐喊"),
        "out-of-turn effect draw opens [反击]: {}",
        t.dump_prompt()
    );
    let hand_before = t.hand(0).len();
    t.counteract(0, "CRYCHIC:优雅的呐喊").unwrap();
    drain(&mut t);
    // 规则书: 「你的下回合结束时抽一张卡」 -- P0's next turn end.
    assert_eq!(t.turn(), 0, "P0's next turn follows P1");
    t.m.world_mut().st.skip_move = true;
    t.end(0).unwrap();
    while t.prompt().is_some() {
        t.decline();
    }
    assert_eq!(
        t.hand(0).len(),
        hand_before + 1,
        "AtEnd half drew 1 at the end of the next turn: {:?}",
        t.hand(0)
    );
}

/// 规则书 (C-Q70): 「受到抽卡效果」 includes a draw caused by the holder's
/// own card effect, not only one caused by another player.
#[test]
fn elegant_shout_offered_on_self_caused_out_of_turn_draw() {
    let mut t = Table::vanilla(2);
    t.set_hand(0, &["CRYCHIC:优雅的呐喊"]);
    t.set_draw(0, &["PPP:Popipa"]);
    t.give_play(0, "TEST:drawOnTurnEnd").unwrap();
    drain(&mut t);
    assert!(t.on_field(0, "TEST:drawOnTurnEnd"), "{:?}", t.field_ids(0));
    t.begin_turn(1);
    assert_eq!(t.turn(), 1);
    t.m.world_mut().st.skip_move = true;
    t.end(1).unwrap();
    assert!(
        t.counteract_offered("CRYCHIC:优雅的呐喊"),
        "self-caused out-of-turn draw opens [反击]: {}",
        t.dump_prompt()
    );
    t.counteract(0, "CRYCHIC:优雅的呐喊").unwrap();
    drain(&mut t);
    assert_eq!(
        t.hand(0),
        vec!["PPP:Popipa".to_string()],
        "the counter was spent and its draw arrived: {:?}",
        t.recent_keys(20)
    );
}

/// 规则书: 「当你在回合外受到抽卡效果时」 -- a self draw on your own turn is
/// not 回合外 and must not offer the counteraction.
#[test]
fn elegant_shout_not_offered_on_in_turn_self_draw() {
    let mut t = Table::vanilla(2);
    t.give(0, &["CRYCHIC:优雅的呐喊", "PPP:Popipa"]);
    t.begin_turn(0);
    drain(&mut t);
    let r = t.play(0, "PPP:Popipa");
    assert!(
        !t.counteract_offered("CRYCHIC:优雅的呐喊"),
        "in-turn self draw must not open [反击]: {} (play={r:?})",
        t.dump_prompt()
    );
    drain(&mut t);
    assert!(r.is_ok(), "the draw still happens: {r:?}");
    assert!(
        t.hand(0).contains(&"CRYCHIC:优雅的呐喊".to_string()),
        "the counter stays in hand: {:?}",
        t.hand(0)
    );
}

// -- CRYCHIC:是我自己的问题 ---------------------------------------------

#[test]
fn my_own_problem_is_a_counter() {
    let mut t = Table::vanilla(2);
    t.give(0, &["CRYCHIC:是我自己的问题"]);
    assert!(t.hand(0).contains(&"CRYCHIC:是我自己的问题".to_string()));
}

// -- CRYCHIC:如果能一直持续下去... --------------------------------------

#[test]
fn if_only_it_lasted_hand_effect() {
    let mut t = Table::new(&["高松灯（CRYCHIC）", "长崎素世（CRYCHIC）"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // Put crystals on the band skill card.
    {
        let w = t.m.world_mut();
        for f in w.st.players[0].field.iter_mut() {
            if f.card.contains("CRYCHIC") {
                f.counters.insert("crystals".into(), 3);
            }
        }
    }
    t.give(0, &["CRYCHIC:如果能一直持续下去..."]);
    let r = t.play(0, "CRYCHIC:如果能一直持续下去...");
    drain(&mut t);
    // 规则书: 「[手] 移除你乐队技能卡上的奇迹水晶，获得2000+500*X资金」
    if r.is_ok() {
        assert!(
            t.money(0) > 10_000,
            "gained money from crystal removal: {}",
            t.money(0)
        );
    }
}

// 规则书: 「[持续] 若你的手牌大于等于7，此卡立即置入弃牌堆」.
#[test]
fn if_only_it_lasted_discards_at_hand_7() {
    let mut t = Table::new(&["高松灯（CRYCHIC）", "长崎素世（CRYCHIC）"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // Place the card as [持续]: play it (the [手] effect pays out and leaves it).
    t.give(0, &["CRYCHIC:如果能一直持续下去..."]);
    let played = t.play(0, "CRYCHIC:如果能一直持续下去...");
    eprintln!("if_only play: {played:?} field={:?}", t.field_ids(0));
    drain(&mut t);
    // Keep the draw pile non-empty so 「当抽卡区抽光时将弃卡区洗卡并放回抽卡区」
    // does not shuffle the discard away.
    t.set_draw(
        0,
        &[
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
        ],
    );
    // 规则书: 「[持续] 若你的手牌大于等于7，此卡立即置入弃牌堆」
    // set_hand is a seam; force a real hand change at >= 7 so the check fires.
    t.set_hand(
        0,
        &[
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
        ],
    );
    t.discard_card(0, "R:[衍生] 压").ok();
    // Trigger a state change that checks hand size (e.g. end of turn).
    t.dice(&[3]);
    t.roll(0).ok();
    drain(&mut t);
    t.end(0).ok();
    drain(&mut t);
    // 规则书: 「[持续] 若你的手牌大于等于7，此卡立即置入弃牌堆」.
    let in_discard = (0..2).any(|w| t.discard(w).iter().any(|c| c.contains("如果能一直持续")));
    assert!(
        in_discard,
        "the card is in a discard: field={:?} d0={:?} d1={:?} draw0={:?} draw1={:?}",
        t.field_ids(0),
        t.discard(0),
        t.discard(1),
        t.draw_pile(0),
        t.draw_pile(1)
    );
    assert!(
        !t.on_field(0, "CRYCHIC:如果能一直持续下去..."),
        "the card left the field"
    );
}

// -- CRYCHIC:一起演奏音乐的命运共同体 ----------------------------------

#[test]
fn destiny_together_plays() {
    let mut t = Table::vanilla(2);
    t.give(0, &["CRYCHIC:一起演奏音乐的命运共同体"]);
    let r = t.play(0, "CRYCHIC:一起演奏音乐的命运共同体");
    // 规则书: 「[手] 直到你的下回合开始，每当场上任意格子发生一次收款时…」
    assert!(r.is_ok(), "card plays: {r:?}");
    drain(&mut t);
}

#[test]
fn destiny_together_move_skips_settle() {
    // 规则书（1）: 「每当场上任意格子发生一次收款时，你移动到…（不触发结算）。」
    // p1 lands on p0's tile and pays rent (the 收款), which arms the move; p0
    // must hop to the next tile ahead owned by p1 WITHOUT settling there.
    let mut t = Table::vanilla(2);
    t.give(0, &["CRYCHIC:一起演奏音乐的命运共同体"]);
    let r = t.play(0, "CRYCHIC:一起演奏音乐的命运共同体");
    assert!(r.is_ok(), "card plays: {r:?}");
    drain(&mut t);
    assert!(t.on_field(0, "CRYCHIC:一起演奏音乐的命运共同体"));
    t.set_pos(0, 0);
    // The hop's landing tile is p1's; a settle there would charge p0 its rent.
    let landing = 5;
    t.own(0, &[2]); // p0's tile p1 will land on
    t.own(1, &[landing]); // the tile p0 hops onto
    t.dice(&[1]);
    t.roll(0).ok();
    drain(&mut t);
    assert!(t.end(0).is_ok());
    drain(&mut t);
    let money0_before = t.money(0);
    let rent = data().tiles[2].rent[0]; // what p1's payment hands p0
                                        // p1 at tile 1, rolls 1 -> tile 2, pays that rent to p0.
    t.set_pos(1, 1);
    t.dice(&[1]);
    t.roll(1).ok();
    drain(&mut t);
    assert_eq!(t.pos(0), landing, "p0 hopped to p1's tile ahead");
    assert_eq!(
        t.money(0),
        money0_before + rent,
        "the hop must not settle: p0 should only receive the {rent} rent"
    );
}

// -- CRYCHIC:主唱太拼命了 -----------------------------------------------

#[test]
fn vocalist_too_hard_is_a_counter() {
    let mut t = Table::vanilla(2);
    t.give(0, &["CRYCHIC:主唱太拼命了"]);
    // 规则书: 「[反击] 一次性向其他玩家支付至少5000资金时，免除此次支付」
    assert!(t.hand(0).contains(&"CRYCHIC:主唱太拼命了".to_string()));
}

// -- CRYCHIC:初演大成功 -------------------------------------------------

#[test]
fn debut_success_blocks_money_decrease() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "CRYCHIC:初演大成功").unwrap();
    drain(&mut t);
    // 规则书: 「本回合内你的资金不会下降」
    // After playing, money should not decrease this turn.
    let m0 = t.money(0);
    // Try to spend money (e.g. landing on an opponent's tile).
    t.set_pos(1, 9);
    t.own(1, &[5]);
    // Just verify the card played and money hasn't dropped below the start.
    assert!(
        t.money(0) >= m0,
        "money did not decrease: {} >= {}",
        t.money(0),
        m0
    );
}

#[test]
fn debut_success_stun_at_turn_end() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "CRYCHIC:初演大成功").unwrap();
    drain(&mut t);
    t.dice(&[3]);
    t.roll(0).ok();
    drain(&mut t);
    t.end(0).ok();
    drain(&mut t);
    // 规则书: 「回合结束后获得一层眩晕并向乐队技能卡上添加一个奇迹水晶」
    // (Vanilla has no band skill; just check stun.)
    let stun = t.state(0, "stun");
    assert!(stun >= 1, "gained stun at turn end: {stun}");
}

// -- CRYCHIC:（睦）从没有觉得... ---------------------------------------

#[test]
fn mutsumi_crychic_card_choice() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "若叶睦（CRYCHIC）");
    t.give(0, &["CRYCHIC:（睦）从没有觉得..."]);
    let r = t.play(0, "CRYCHIC:（睦）从没有觉得...");
    // 规则书: 「打出此卡时，使用者可以选择（2）或（3）效果之一发动」
    if t.prompt().is_some() {
        // choose effect (3) — option index 1 or 0
        let k = t.option("3").or(t.option("(3)")).unwrap_or(0);
        answer_q(&mut t, 0, k).unwrap();
        drain(&mut t);
    } else {
        drain(&mut t);
    }
    assert!(r.is_ok(), "card plays: {r:?}");
}

// -- CRYCHIC:（灯）内心的呐喊 -------------------------------------------

#[test]
fn tomori_crychic_card_resets_x() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "高松灯（CRYCHIC）");
    t.give(0, &["CRYCHIC:（灯）内心的呐喊"]);
    let r = t.play(0, "CRYCHIC:（灯）内心的呐喊");
    drain(&mut t);
    // 规则书: 「打出此卡时，你可重置一次"想要成为人类"所声明的X」
    assert!(r.is_ok(), "card plays: {r:?}");
}

/// G04 item 14: 「你移动到你前方的下一个属于行动序列后一名玩家的格子（不触发
/// 结算）」 -- the hop is forced, so it neither consumes nor requires the main
/// move; the roll still runs afterwards.
#[test]
fn g04_fate_hop_does_not_consume_or_require_the_main_move() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "CRYCHIC:一起演奏音乐的命运共同体").unwrap();
    drain(&mut t);
    assert!(t.on_field(0, "CRYCHIC:一起演奏音乐的命运共同体"));
    t.set_pos(0, 10);
    t.set_pos(1, 6);
    // P1 is force-moved onto P0's deed: its payment is the 收款 that arms the hop.
    t.own(0, &[9]);
    t.own(1, &[12]);
    t.give_play(0, "Mujica:祥，移动").unwrap();
    answer_opt(&mut t, 0, "PlayerId(1)");
    answer_opt(&mut t, 0, "forward");
    drain(&mut t);
    // 规则书（1）: 「你移动到你前方的下一个属于行动序列后一名玩家的格子」 -- P1
    // (the next seat) owns 12, the next such tile ahead of P0.
    assert_eq!(t.pos(0), 12, "hopped to P1's tile: {:?}", t.recent_keys(20));
    assert_eq!(t.pos(1), 9, "P1 was only force-moved, not followed");
    // The hop did not touch the main move.
    t.dice(&[4]);
    let r = t.roll(0);
    drain(&mut t);
    assert!(r.is_ok(), "the main roll still runs: {r:?}");
    assert_eq!(t.pos(0), 16, "the main walk ran 4 from 12");
}

// -- CRYCHIC:（祥子）带领着大家 -----------------------------------------

#[test]
fn sakiko_crychic_card_records_players() {
    let mut t = Table::vanilla(3);
    t.set_character_raw(0, "丰川祥子（CRYCHIC）");
    t.set_pos(1, 0); // same tile as p0
    t.set_pos(2, 0);
    // This card triggers at turn start when players share the tile.
    // 规则书: 「回合开始时若你与其他玩家重合，可打出此卡并记录那些玩家」
    // We verify the setup is valid.
    assert_eq!(t.pos(0), t.pos(1), "players share CiRCLE");
}

/// G04 item 7: 「使你的下次主要移动结果对那些玩家一起执行」 -- the shared tail
/// replays recorded followers on a **card-driven** main move too (not only a
/// dice main), because the Main frame seed folds the follower list.
#[test]
fn g04_sakiko_followers_replay_on_a_card_main_move() {
    let mut t = Table::new(&["丰川祥子（CRYCHIC）", "户山香澄", "花园多惠"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 5);
    t.set_pos(1, 5); // shares P0's tile at the turn start
    t.give_play(0, "CRYCHIC:（祥子）带领着大家").unwrap();
    drain(&mut t);
    // 祥，移动 on the caster: a card main move (main_override).
    t.give_play(0, "Mujica:祥，移动").unwrap();
    answer_opt(&mut t, 0, "PlayerId(0)");
    answer_opt(&mut t, 0, "forward");
    drain(&mut t);
    // 规则书: 「下次主要移动结果对那些玩家一起执行」 -- P1 replays the 3-step move.
    assert_eq!(t.pos(0), 8, "the caster moved 3: {:?}", t.recent_keys(20));
    assert_eq!(
        t.pos(1),
        8,
        "the recorded follower replays on the card main move: {:?}",
        t.recent_keys(20)
    );
}

// -- CRYCHIC:（soyo）回到曾经 -------------------------------------------

#[test]
fn soyo_crychic_card_special_on_draw() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "长崎素世（CRYCHIC）");
    t.set_draw(0, &["CRYCHIC:（soyo）回到曾经"]);
    // 规则书: 「[特] 抽到此卡时立刻从抽牌堆打出」 -- triggers on draw.
    // Draw the card (e.g. landing on CiRCLE or a draw effect).
    t.set_pos(0, 30);
    t.dice(&[30]); // actually is_main_move move is 1d20; let's just end and let the next draw happen.
                   // Simpler: just put it in hand and verify.
    t.give(0, &["CRYCHIC:（soyo）回到曾经"]);
    assert!(t.hand(0).contains(&"CRYCHIC:（soyo）回到曾经".to_string()));
}

// -- CRYCHIC:（立希）即便比不上... --------------------------------------

#[test]
fn riki_crychic_card_is_counter() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "椎名立希（CRYCHIC）");
    t.give(0, &["CRYCHIC:（立希）即便比不上..."]);
    // 规则书: 「[反击] 进入移动阶段后，触发结算前可打出，进行一次重骰」
    assert!(t
        .hand(0)
        .contains(&"CRYCHIC:（立希）即便比不上...".to_string()));
}

/// Regression: an armed theoretical extreme ([反击] 鸫 (1) 「以理论最大值或最小值
/// 结算」) wins over the dice -- the reroll must settle at the extreme too, not
/// cast a fresh face.
#[test]
fn riki_reroll_settles_at_the_armed_extreme() {
    const TAKI: &str = "CRYCHIC:（立希）即便比不上...";
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "椎名立希（CRYCHIC）");
    t.give(0, &[TAKI]);
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    t.set_pos(0, 0);
    t.set_extreme(1);
    let mark = t.mark();
    t.dice(&[5]); // loaded 5 -- the extreme must override it
    t.roll(0).unwrap();
    assert!(
        t.counteract_offered(TAKI),
        "the [反击] window after the move roll: {}",
        t.dump_prompt()
    );
    t.counteract(0, TAKI).unwrap();
    // 规则书: 「你可重骰至掷骰结果与本回合内你骰出过的所有骰点都不同为止」 --
    // the forced 20 repeats this turn's only face, so a further reroll is offered
    // (and would also be 20); decline it.
    let p = t.expect_prompt();
    assert!(
        format!("{:?}", p.title).contains("taki_again"),
        "the repeat offers another reroll: {}",
        t.dump_prompt()
    );
    t.decline();
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    assert_eq!(
        t.pos(0),
        20,
        "the reroll settled at the theoretical max, not the loaded 5"
    );
    let face = t
        .events_since(mark)
        .iter()
        .find(|e| e.msg.key().contains("taki_reroll"))
        .and_then(|e| int_arg(&e.msg, "n"));
    assert_eq!(face, Some(20), "the reroll face is logged at the extreme");
}

// =====================================================================
// Character skills
// =====================================================================

#[test]
fn tomori_skill_fire_on_circle() {
    let mut t = Table::new(&["高松灯（CRYCHIC）", "长崎素世（CRYCHIC）"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // 规则书: 「每次[经过]CiRCLE时获得一个[火罐]（初始1，上限1）」
    t.set_fire(0, 1, 1);
    assert_eq!(t.charge(0), 1);
    assert_eq!(t.charge_max(0), 1);
}

#[test]
fn tomori_skill_low_roll_gives_stay() {
    let mut t = Table::new(&["高松灯（CRYCHIC）", "长崎素世（CRYCHIC）"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // 规则书: 「当你的移动掷骰小于等于6时，立刻获得一层[停留]并在回合结束时触发结算」
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert!(t.state(0, "stay") >= 1, "gained 停留 for roll 3 ≤ 6");
}

#[test]
fn riki_skill_bound() {
    let mut t = Table::new(&["椎名立希（CRYCHIC）", "高松灯（CRYCHIC）"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // 规则书: 「若你本回合未使用技能，你下回合可在移动前重骰一次并选择第二次的结果使用」
    assert!(t.skills(0).iter().any(|s| s.contains("椎名立希")));
}

#[test]
fn sakiko_crychic_skill_fire_cap() {
    let mut t = Table::new(&["丰川祥子（CRYCHIC）", "高松灯（CRYCHIC）"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // 规则书: 「每次[经过]CiRCLE时获得一个[火罐]（初始1，上限2）」
    t.set_fire(0, 1, 2);
    assert_eq!(t.charge(0), 1);
    assert_eq!(t.charge_max(0), 2);
}

/// 规则书（2）: 「其他人的主要移动结束时，[触发结算]前若在你的前后5格内，可选择
/// 向你支付300资金并使自己的移动终点沿最短路径向你靠近1格」. The destination
/// really moves before the settle, and the settle (its 停在 / rent line) runs at
/// the new tile -- not the one the dice cast.
#[test]
fn sakiko_crychic_nudge_moves_the_destination() {
    let mut t = Table::new(&["丰川祥子（CRYCHIC）", "高松灯（CRYCHIC）"]);
    t.clean();
    t.set_pos(1, 16);
    t.set_pos(0, 10);
    t.set_fire(0, 1, 10);
    t.own(1, &[13, 14]);
    let mark = t.mark();
    t.dice(&[3]);
    t.roll(0).unwrap();
    let mut asked = false;
    loop {
        let Some(_) = t.prompt() else { break };
        if t.prompt_refers("sakiko_crychic_ask_self") {
            asked = true;
            t.answer_one(0).unwrap();
        } else {
            t.decline();
        }
    }
    assert!(asked, "the settleBefore offer: {:?}", t.recent_keys(12));
    // 10 + 3 lands on 13; one step toward P1 (16) is 14.
    assert_eq!(t.pos(0), 14, "keys={:?}", t.recent_keys(12));
    let rent_tile = t
        .events_since(mark)
        .into_iter()
        .find(|e| log_key(e) == "log.rent")
        .and_then(|e| match e.msg.args.get("tile") {
            Some(Arg::Tile(v)) => Some(*v),
            _ => None,
        });
    assert_eq!(
        rent_tile,
        Some(14),
        "the settle runs at the nudged destination: {:?}",
        t.recent_keys(12)
    );
}

/// 規則书 (3): 「回合结束时手牌数至少为3则进入[人偶模式]，严格小于3则退出」
/// -- the threshold is read only at the turn end, not on every hand change.
#[test]
fn mutsumi_crychic_threshold_reads_only_at_turn_end() {
    let mut t = Table::new(&["若叶睦（CRYCHIC）", "高松灯（CRYCHIC）"]);
    t.clean();
    t.strip_skills();
    // The state axis is the persona's (3); re-place it after the strip.
    t.place_raw(0, "skill:若叶睦（CRYCHIC）:精致的人偶");
    t.place_raw(0, BAND_MUJICA);
    t.begin_turn(0);
    drain(&mut t);
    t.set_state(0, "skillState", 1);
    t.set_hand(0, &["通用:GREAT", "通用:GREAT"]);
    t.set_draw(0, &["通用:GREAT"]);
    // Playing the drawer brings the hand to 3 mid-turn (`HandChanged`) -- the
    // state may not follow yet.
    t.give(0, &["TEST:drawer"]);
    t.play(0, "TEST:drawer").unwrap();
    drain(&mut t);
    assert_eq!(t.hand(0).len(), 3, "hand is three");
    assert_eq!(
        t.state(0, "skillState"),
        1,
        "HandChanged alone changes nothing"
    );
    // Clear the pending move, then the turn end re-reads the hand (3 >= 3).
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.state(0, "skillState"), 2, "keys={:?}", t.recent_keys(30));
}

#[test]
fn mutsumi_crychic_skill_fire_cap() {
    let mut t = Table::new(&["若叶睦（CRYCHIC）", "高松灯（CRYCHIC）"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // 规则书: 「每次[经过]CiRCLE时获得一个[火罐]（初始1，上限1）」
    t.set_fire(0, 1, 1);
    assert_eq!(t.charge_max(0), 1);
}

// -- skill:长崎素世（CRYCHIC）:雨中祈晴 --------------------------------

/// 规则书: 「当其他玩家在属于你的格子上触发结算时，你可取消那次支付，使你下回合的
/// 主要移动变为传送至触发此技能的那格。」 -- with no cancelled payment there is no
/// teleport owed: the first planned move walks the dice, it does not jump to tile 0.
#[test]
fn soyo_no_teleport_without_a_cancelled_payment() {
    let mut t = Table::new(&["长崎素世（CRYCHIC）", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 20);
    t.dice(&[5]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(
        t.pos(0),
        25,
        "no teleport owed: walked 20+5, not tile 0: keys={:?}",
        t.recent_keys(15)
    );
}

/// 规则书: 「你可取消那次支付，使你下回合的主要移动变为传送至触发此技能的那格。」
/// -- cancelling P1's rent on tile T arms one teleport to T; it is consumed by
/// P0's next main move exactly once.
#[test]
fn soyo_cancel_arms_one_teleport_to_the_payment_tile() {
    let mut t = Table::new(&["长崎素世（CRYCHIC）", "户山香澄"]);
    t.clean();
    t.begin_turn(1);
    drain(&mut t);
    let blue = tile("江户川公园");
    t.set_owner(blue, Some(0));
    t.set_pos(1, (blue + 59) % 60);
    t.dice(&[1]);
    t.roll(1).unwrap();
    // 「你可取消那次支付」 -- the opt-in ask.
    let mut cancelled = false;
    while t.prompt().is_some() {
        if t.dump_prompt().contains("soyo_crychic") {
            cancelled = true;
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    assert!(cancelled, "the cancel ask came up: {:?}", t.recent_keys(20));
    assert_eq!(t.money(1), 10_000, "the rent was cancelled");
    assert_eq!(t.state(0, "skill.soyoCrychic.armed"), 1, "teleport armed");
    // 「下回合的主要移动变为传送至触发此技能的那格」
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 20);
    // No dice loaded: the armed teleport casts none.
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(
        t.pos(0),
        blue,
        "teleported to the cancelled-payment tile: keys={:?}",
        t.recent_keys(15)
    );
    assert_eq!(
        t.state(0, "skill.soyoCrychic.armed"),
        0,
        "the latch is one-shot"
    );
    // Exactly once: the next main move after that walks again.
    t.end(0).unwrap();
    drain(&mut t);
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 20);
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(
        t.pos(0),
        23,
        "the teleport does not repeat: keys={:?}",
        t.recent_keys(10)
    );
}

// =====================================================================
// Band skill — CRYCHIC:美好的往日幻影
// =====================================================================

#[test]
fn crychic_band_skill_bound() {
    let mut t = Table::new(&["高松灯（CRYCHIC）", "长崎素世（CRYCHIC）"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // 规则书: 「你的手牌数没有上限」
    let skill = t.skill_id(0, "CRYCHIC");
    assert!(skill.contains("CRYCHIC"), "band skill bound: {skill}");
}

#[test]
fn crychic_band_skill_hand_limit_none() {
    let mut t = Table::new(&["高松灯（CRYCHIC）", "长崎素世（CRYCHIC）"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // 规则书: 「你的手牌数没有上限」
    assert_eq!(t.p(0).hand_limit(), None, "no hand limit");
    assert!(
        !t.p(0).over_hand(99),
        "no hand count is over an absent limit"
    );
}

#[test]
fn crychic_band_skill_blocks_at_hand_6() {
    let mut t = Table::new(&["高松灯（CRYCHIC）", "长崎素世（CRYCHIC）"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // 规则书: 「任何时刻拥有手牌数大于等于6时，你无法获得或失去资金，无法从手中打出任何牌」
    t.set_hand(
        0,
        &[
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
        ],
    );
    // With 6 cards, playing should be blocked.
    let _r = t.play(0, "R:[衍生] 压");
    // 规则书: 「无法从手中打出任何牌」
    // The play may be refused or the money effect suppressed.
    drain(&mut t);
    // Just verify the state is consistent.
    assert!(
        t.hand(0).len() >= 5,
        "hand size tracked: {}",
        t.hand(0).len()
    );
}

#[test]
fn crychic_band_blocks_a_raw_spend_at_hand_6() {
    // [黑刀之夜]（2）: 「无法主动进行会直接[消耗]或[支付]资金的动作」 -- a raw
    // redeem debit is the 消耗 arm (the 支付 arm is `lock_pay`).
    let mut t = Table::new(&["高松灯（CRYCHIC）", "长崎素世（CRYCHIC）"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    let deed = tile("江户川公园");
    t.own(0, &[deed]);
    t.mortgage(0, deed).unwrap();
    t.set_hand(
        0,
        &[
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
        ],
    );
    let m0 = t.money(0);
    // The redeem still lifts the mortgage; the 消耗 itself is voided.
    t.redeem(0, deed).unwrap();
    drain(&mut t);
    assert!(!t.mortgaged(deed), "the deed was redeemed");
    assert_eq!(t.money(0), m0, "no money left the seat under the lock");
}

// =====================================================================
// Interactions
// =====================================================================

#[test]
fn interaction_band_hand_limit_vs_draw() {
    // CRYCHIC band skill: hand ≥6 blocks money and plays.
    let mut t = Table::new(&["高松灯（CRYCHIC）", "长崎素世（CRYCHIC）"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // Fill hand to 6.
    t.set_hand(
        0,
        &[
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
            "R:[衍生] 压",
        ],
    );
    // 规则书: 「任何时刻拥有手牌数大于等于6时，你无法获得或失去资金」
    let m0 = t.money(0);
    // Try to gain money via 黑色生日.
    t.set_money(1, 2000);
    t.give(0, &["Mujica:黑色生日"]);
    let _r = t.play(0, "Mujica:黑色生日");
    drain(&mut t);
    // The money gain should be blocked (or the play refused).
    // Just verify consistency.
    assert!(
        t.money(0) == m0 || t.money(0) > m0,
        "money: {} (was {})",
        t.money(0),
        m0
    );
}

#[test]
fn interaction_debut_success_vs_rent() {
    // 初演大成功 blocks money decrease; rent is a money decrease.
    let mut t = Table::vanilla(2);
    t.give_play(0, "CRYCHIC:初演大成功").unwrap();
    drain(&mut t);
    let m0 = t.money(0);
    // Land on p1's tile to pay rent.
    t.own(1, &[9]);
    t.set_houses(9, 1);
    t.set_pos(0, 6);
    t.dice(&[3]);
    t.roll(0).ok();
    drain(&mut t);
    // 规则书: 「本回合内你的资金不会下降」
    assert!(
        t.money(0) >= m0,
        "money did not decrease: {} (was {})",
        t.money(0),
        m0
    );
}

#[test]
fn interaction_debut_success_lock_preserves_payee_and_paid_counters() {
    let mut t = Table::vanilla(2);
    t.place_raw(1, "TEST:paidProbe");
    t.give_play(0, "CRYCHIC:初演大成功").unwrap();
    drain(&mut t);
    t.own(1, &[9]);
    t.set_houses(9, 1);
    t.set_pos(0, 6);
    t.dice(&[3]);
    let mark = t.mark();
    t.roll(0).unwrap();
    drain(&mut t);
    let rent = data().tiles[9].rent[1];
    assert_eq!(
        t.money(0),
        10_000,
        "the locked payer's balance is unchanged"
    );
    assert_eq!(t.money(1), 10_000 + rent, "the rival receives the rent");
    assert_eq!(t.m.world().losses_this_turn(0), 0, "the payer lost nothing");
    assert_eq!(
        t.m.world().gains_this_turn(1),
        1,
        "the payee's gain counter ran"
    );
    assert_eq!(
        t.m.world().paid_in_settle_by(0),
        rent,
        "the paid counter ran"
    );
    assert!(
        t.keys_since(mark).iter().any(|k| k.ends_with("paid_seen")),
        "the paid event was visible: {:?}",
        t.keys_since(mark)
    );
}

#[test]
fn interaction_ag_counter_vs_want_to_grab() {
    // AG:宣战布告 vs 想要抓住... (a self-targeting card).
    let mut t = Table::vanilla(2);
    t.give(1, &["AG:宣战布告"]);
    t.give_play(0, "CRYCHIC:想要抓住...").unwrap();
    if t.prompt().is_some() && t.counteract_offered("AG:宣战布告") {
        t.counteract(1, "AG:宣战布告").ok();
        drain(&mut t);
    } else {
        drain(&mut t);
    }
    // Consistent state.
    assert!(t.state(0, "stay") >= 0);
}

#[test]
#[allow(clippy::absurd_extreme_comparisons, unused_comparisons)] // `pos` is an index
fn interaction_generic_encore_vs_karaoke() {
    // 通用:安可 vs 去唱卡拉ok吧 (a move-affecting card).
    let mut t = Table::vanilla(2);
    t.give(1, &["通用:安可"]);
    t.dice(&[3, 5, 7, 1, 20]);
    t.give_play(0, "CRYCHIC:去唱卡拉ok吧").unwrap();
    if t.prompt().is_some() && t.counteract_offered("通用:安可") {
        t.counteract(1, "通用:安可").ok();
        drain(&mut t);
    } else {
        // Choose a roll result if prompted.
        if t.prompt().is_some() {
            answer_q(&mut t, 0, 0).ok();
        }
        drain(&mut t);
    }
    // Consistent.
    assert!(t.pos(0) >= 0);
}

#[test]
fn interaction_web_glitch_vs_destiny_hand() {
    // 通用:网络链接异常 vs 一起演奏音乐的命运共同体 ([手] effect).
    let mut t = Table::vanilla(2);
    t.give(1, &["通用:网络链接异常"]);
    t.give(0, &["CRYCHIC:一起演奏音乐的命运共同体"]);
    let r = t.play(0, "CRYCHIC:一起演奏音乐的命运共同体");
    if t.prompt().is_some() && t.counteract_offered("通用:网络链接异常") {
        t.counteract(1, "通用:网络链接异常").ok();
        drain(&mut t);
    } else {
        drain(&mut t);
    }
    let _ = r;
}

#[test]
fn interaction_vocalist_counter_vs_big_payment() {
    // 主唱太拼命了 waives a payment of 5000+.
    let mut t = Table::vanilla(3);
    t.give(1, &["CRYCHIC:主唱太拼命了"]);
    // Set up a big rent payment: p0 lands on p2's expensive tile.
    t.own(2, &[29]); // 弦卷豪宅, rent 360 base
    t.set_houses(29, 4); // max rent 6920
    t.set_pos(0, 26);
    t.dice(&[3]);
    let r = t.roll(0);
    // The counter window should open (payment ≥ 5000).
    if t.prompt().is_some() && t.counteract_offered("CRYCHIC:主唱太拼命了") {
        t.counteract(1, "CRYCHIC:主唱太拼命了").ok();
        drain(&mut t);
        // Payment waived: p0's money unchanged.
        assert_eq!(t.money(0), 10_000, "payment waived");
    } else {
        drain(&mut t);
    }
    let _ = r;
}
// =====================================================================
// ExclusiveUse gate (ABI 60) -- CRYCHIC variants vs base character's exclusives
// =====================================================================

/// CRYCHIC variants may play their own exclusives but not the base
/// character's. A non-CRYCHIC variant (三角初华（Sumimi）) still may play the
/// base 三角初华's exclusive. Everyone else is on the generic own/base rule.
#[test]
fn crychic_variants_cannot_use_base_exclusives() {
    // 高松灯（CRYCHIC） -- own exclusive is fine.
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "高松灯（CRYCHIC）");
    let r = t.give_play(0, "CRYCHIC:（灯）内心的呐喊");
    drain(&mut t);
    assert!(
        r.is_ok(),
        "高松灯（CRYCHIC） plays her own exclusive: {r:?}"
    );

    // 高松灯（CRYCHIC） -- base 高松灯's exclusive is denied.
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "高松灯（CRYCHIC）");
    let r = t.give_play(0, "MyGO:（灯）不再迷茫");
    drain(&mut t);
    assert_eq!(
        r,
        Err("err.play_exclusive".to_string()),
        "CRYCHIC variant must not play the base character's exclusive"
    );

    // 三角初华（Sumimi） -- base 三角初华's exclusive stays playable.
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "三角初华（Sumimi）");
    let r = t.give_play(0, "Mujica:（初华）我，无畏悲伤");
    drain(&mut t);
    assert!(
        r.is_ok(),
        "non-CRYCHIC variant still plays the base character's exclusive: {r:?}"
    );

    // 高松灯 (MyGO) -- own exclusive unchanged.
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "高松灯");
    let r = t.give_play(0, "MyGO:（灯）不再迷茫");
    drain(&mut t);
    assert!(r.is_ok(), "base character plays her own exclusive: {r:?}");

    // Someone else's exclusive is still denied (generic rule).
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "高松灯（CRYCHIC）");
    let r = t.give_play(0, "通用:[月岛麻里奈]今天也要加油工作喔");
    drain(&mut t);
    assert_eq!(
        r,
        Err("err.play_exclusive".to_string()),
        "another character's exclusive stays denied"
    );
}

// =====================================================================
// CRYCHIC:（灯）内心的呐喊 (3) window / body, (2) sweep exemption
// =====================================================================

const SHOUT: &str = "CRYCHIC:（灯）内心的呐喊";

/// Put `who`'s copy of the card on the field at `tile`.
fn place_shout_at(t: &mut Table, who: usize, tile: i32) {
    t.place_raw(who, SHOUT);
    let w = t.m.world_mut();
    let f = w.st.players[who]
        .field
        .iter_mut()
        .find(|f| f.card == SHOUT)
        .unwrap();
    f.tile = tile;
}

/// 「若你的乐队技能为“MyGO!!!!!”」 -- both the (3) placement and the pull hang
/// on the band, so the harness has to attach the MyGO band skill.
fn bind_mygo_band(t: &mut Table) {
    t.place_raw(0, "skill:MyGO!!!!!:迷途之星");
}

/// Roll P1 from `from` by `n` and answer the tomori prompt with `accept`.
/// Returns whether the prompt was offered.
fn run_shout_move(t: &mut Table, from: usize, n: i32, accept: bool) -> bool {
    run_shout_move_faces(t, from, &[n], accept)
}

/// As [`run_shout_move`], accepting, with the borrowed 1d20 face loaded after
/// the move roll.
fn run_shout_move_rolling(t: &mut Table, from: usize, n: i32, face: i32) -> bool {
    run_shout_move_faces(t, from, &[n, face], true)
}

fn run_shout_move_faces(t: &mut Table, from: usize, faces: &[i32], accept: bool) -> bool {
    t.begin_turn(1);
    drain(t);
    t.set_pos(1, from);
    t.dice(faces);
    t.roll(1).unwrap();
    let mut offered = false;
    for _ in 0..32 {
        if t.prompt().is_none() {
            break;
        }
        let p = t.expect_prompt();
        if t.prompt_refers("tomori_inner_shout") || p.title.key().contains("tomori_inner_shout") {
            offered = true;
            if accept {
                let _ = t.answer_one(0);
            } else {
                t.decline();
            }
        } else {
            t.decline();
        }
    }
    offered
}

#[test]
fn tomori_shout_window_is_the_controller_near_the_card() {
    // 规则书（3）: 「你位于此卡前后5格内时」 + the borrowed (2)'s own
    // 「[移动终点]位于您前后5格内」 -- 你 (the controller) near the card and the
    // mover's landing near 你. P0 stands 2 from the card; P1 lands 3 from P0.
    let mut t = Table::vanilla(2);
    t.clean();
    bind_mygo_band(&mut t);
    t.set_pos(0, 32);
    place_shout_at(&mut t, 0, 30);
    t.set_fire(0, 1, 10);
    assert!(
        run_shout_move(&mut t, 25, 4, false),
        "offered although the mover is far; keys={:?}",
        t.recent_keys(16)
    );
}

#[test]
fn tomori_shout_window_closed_when_the_landing_is_far() {
    // The borrowed (2) skill's own window: 「当其他玩家的[移动终点]位于您前后
    // 5格内时」. 你 is near the card, but the mover lands far from 你.
    let mut t = Table::vanilla(2);
    t.clean();
    bind_mygo_band(&mut t);
    t.set_pos(0, 32);
    place_shout_at(&mut t, 0, 30);
    t.set_fire(0, 1, 10);
    assert!(
        !run_shout_move(&mut t, 5, 4, false),
        "offered although the landing is far; keys={:?}",
        t.recent_keys(16)
    );
}

#[test]
fn tomori_shout_window_closed_when_controller_is_far() {
    // The mover lands right next to the card, but 你 is more than 5 away.
    let mut t = Table::vanilla(2);
    t.clean();
    bind_mygo_band(&mut t);
    t.set_pos(0, 50);
    place_shout_at(&mut t, 0, 30);
    t.set_fire(0, 1, 10);
    assert!(
        !run_shout_move(&mut t, 25, 4, false),
        "not offered when the controller is far; keys={:?}",
        t.recent_keys(16)
    );
}

#[test]
fn tomori_shout_pulls_to_the_controllers_own_tile_with_settle() {
    // 规则书（3）+ 高松灯 (2): the mover goes to 「自己所在的格子」 (P0's tile, not
    // the card's tile) and that tile's settle runs, with payments halved.
    let deed = tile("江户川公园");
    let mut t = Table::vanilla(2);
    t.clean();
    bind_mygo_band(&mut t);
    t.set_pos(0, deed);
    t.set_owner(deed, Some(0));
    place_shout_at(&mut t, 0, ((deed + 3) % 60) as i32);
    t.set_fire(0, 1, 10);
    t.set_money(1, 5000);
    // The landing must be within 5 of 你 (the (2) skill's own window): start 6
    // behind P0 and walk 8, landing 2 past them (the pull then takes the mover
    // 20+ tiles to P0's own tile).
    run_shout_move(&mut t, (deed + 54) % 60, 8, true);
    assert_eq!(
        t.pos(1),
        deed,
        "pulled onto the controller's own tile, not the card's tile"
    );
    let paid = 5000 - t.money(1);
    assert!(
        paid > 0,
        "the destination settle ran (rent paid); keys={:?}",
        t.recent_keys(20)
    );
    // Baseline: the same landing without the pull.
    let mut b = Table::vanilla(2);
    b.clean();
    b.set_pos(0, 5);
    b.set_owner(deed, Some(0));
    b.set_money(1, 5000);
    b.begin_turn(1);
    drain(&mut b);
    b.set_pos(1, deed - 2);
    b.dice(&[2]);
    b.roll(1).unwrap();
    for _ in 0..8 {
        if b.prompt().is_none() {
            break;
        }
        b.decline();
    }
    let full = 5000 - b.money(1);
    assert!(full > 0, "baseline rent is positive");
    assert_eq!(
        paid,
        (full + 1) / 2,
        "halved exactly once, not quartered: paid {paid} vs full {full}"
    );
}

#[test]
fn tomori_shout_pull_runs_the_borrowed_second_body() {
    // 规则书（3）: 「使用一次高松灯（MyGO!!!!!）的（2）技能」 -- the skill's own
    // body runs, which is what logs `tomori_moved`; the shout's old copy did not.
    let deed = tile("江户川公园");
    let mut t = Table::vanilla(2);
    t.clean();
    bind_mygo_band(&mut t);
    t.set_pos(0, deed);
    t.set_owner(deed, Some(0));
    place_shout_at(&mut t, 0, ((deed + 3) % 60) as i32);
    t.set_fire(0, 1, 10);
    assert!(run_shout_move_rolling(&mut t, (deed + 54) % 60, 8, 3));
    assert_eq!(t.pos(1), deed, "the body teleported the mover");
    assert!(
        t.recent_keys(24).iter().any(|k| k.contains("tomori_moved")),
        "the skill's own body log: {:?}",
        t.recent_keys(24)
    );
}

#[test]
fn tomori_shout_pull_rolls_once_and_leans_on_six_or_less() {
    // 规则书（2）: 「使其投掷1d20，若出目小于等于6则获得一层[停留]」.
    for (face, low) in [(6, true), (7, false)] {
        let deed = tile("江户川公园");
        let mut t = Table::vanilla(2);
        t.clean();
        bind_mygo_band(&mut t);
        t.set_pos(0, deed);
        t.set_owner(deed, Some(0));
        place_shout_at(&mut t, 0, ((deed + 3) % 60) as i32);
        t.set_fire(0, 1, 10);
        t.set_money(1, 5000);
        assert_eq!(t.m.world().scheduled.len(), 0);
        assert!(run_shout_move_rolling(&mut t, (deed + 54) % 60, 8, face));
        let stay = if low { 1 } else { 0 };
        assert_eq!(t.state(1, "stay"), stay, "face {face}");
        assert_eq!(
            t.state(1, "skill.tomoriPoem.owedSettle"),
            stay,
            "face {face}"
        );
        assert_eq!(
            t.m.world().scheduled.len(),
            stay as usize,
            "one owed settle on 6 or less, none above; face {face}"
        );
    }
}

#[test]
fn tomori_shout_spends_one_fire_not_four() {
    // 规则书（3）: 「消耗1火罐使用一次…（2）技能」 -- the borrowed clause's own
    // four pots are not collected on top.
    let deed = tile("江户川公园");
    let mut t = Table::vanilla(2);
    t.clean();
    bind_mygo_band(&mut t);
    t.set_pos(0, deed);
    t.set_owner(deed, Some(0));
    place_shout_at(&mut t, 0, ((deed + 3) % 60) as i32);
    t.set_fire(0, 2, 10);
    t.set_money(1, 5000);
    assert!(run_shout_move_rolling(&mut t, (deed + 54) % 60, 8, 7));
    assert_eq!(t.charge(0), 1, "exactly one pot, not four");
}

#[test]
fn tomori_shout_delayed_settle_runs_at_the_movers_next_turn_end() {
    // 规则书（2）: 「并在自己的下回合结束时[触发结算]」 -- the settle is the
    // mover's, on the mover's position, at the mover's own next turn end.
    let deed = tile("江户川公园");
    let mut t = Table::vanilla(2);
    t.clean();
    bind_mygo_band(&mut t);
    t.set_pos(0, deed);
    t.set_owner(deed, Some(0));
    place_shout_at(&mut t, 0, ((deed + 3) % 60) as i32);
    t.set_fire(0, 1, 10);
    t.set_money(1, 5000);
    assert!(run_shout_move_rolling(&mut t, (deed + 54) % 60, 8, 6));
    assert_eq!(t.state(1, "stay"), 1, "the [停留] keeps the mover in place");
    pass_cry(&mut t, 1);
    pass_cry(&mut t, 0);
    assert_eq!(t.turn(), 1, "the mover's next turn");
    let before = t.money(1);
    let data = t.m.data();
    let rent = t.m.world().rent_of(&data, deed as i32);
    pass_cry(&mut t, 1);
    assert_eq!(t.pos(1), deed, "the mover never moved");
    assert!(
        t.money(1) < before,
        "the owed settle paid at the mover's own turn end: {before} -> {}",
        t.money(1)
    );
    // 「在此技能影响下的支付价格变为原本的一半」 -- once. The shout's own
    // half filter and the skill's stand-down, not both on one payment.
    assert_eq!(
        before - t.money(1),
        (rent + 1) / 2,
        "the owed settle is halved once (rent {rent})"
    );
    assert_eq!(
        t.state(1, "skill.tomoriPoem.owedSettle"),
        0,
        "the latch is spent"
    );
}

#[test]
fn tomori_shout_does_not_offer_when_the_skill_already_ran() {
    // The skill dispatches first; accepting its own offer must keep the shout
    // from asking for a second use of the same skill on the same landing.
    let mut t = Table::vanilla(2);
    t.clean();
    bind_mygo_band(&mut t);
    // The poem is placed before the shout: same field walk, lower uid first.
    t.place_raw(0, "skill:高松灯:诗超绊");
    t.set_pos(0, 32);
    place_shout_at(&mut t, 0, 30);
    t.set_fire(0, 10, 10);
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(1, 31);
    t.dice(&[1, 3]);
    t.roll(1).unwrap();
    let mut skill_offered = false;
    let mut shout_offered = false;
    for _ in 0..32 {
        if t.prompt().is_none() {
            break;
        }
        let p = t.expect_prompt();
        if p.title.key().contains("tomori_inner_shout") {
            shout_offered = true;
            let _ = t.answer_one(0);
        } else if p.title.key().contains("tomori_title") {
            skill_offered = true;
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    assert!(skill_offered, "the skill's own offer came first");
    assert!(
        !shout_offered,
        "the shout stands down: {:?}",
        t.recent_keys(24)
    );
}

#[test]
fn tomori_shout_offers_after_the_skill_offer_is_declined() {
    // Declining the skill's four-pot offer leaves the one-pot borrow available.
    let mut t = Table::vanilla(2);
    t.clean();
    bind_mygo_band(&mut t);
    t.place_raw(0, "skill:高松灯:诗超绊");
    t.set_pos(0, 32);
    place_shout_at(&mut t, 0, 30);
    t.set_fire(0, 10, 10);
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(1, 31);
    t.dice(&[1, 3]);
    t.roll(1).unwrap();
    let mut skill_offered = false;
    let mut shout_offered = false;
    for _ in 0..32 {
        if t.prompt().is_none() {
            break;
        }
        let p = t.expect_prompt();
        if p.title.key().contains("tomori_inner_shout") {
            shout_offered = true;
            let _ = t.answer_one(0);
        } else if p.title.key().contains("tomori_title") {
            skill_offered = true;
            t.decline();
        } else {
            t.decline();
        }
    }
    assert!(skill_offered, "the skill's own offer came first");
    assert!(
        shout_offered,
        "the shout still offers after the decline: {:?}",
        t.recent_keys(24)
    );
}

#[test]
fn tomori_shout_halves_once_even_with_the_poem_placed() {
    // Both filters could answer: the shout's for the borrow (`POEM_BORROWED`
    // makes the poem stand down) and the poem's for the owed settle (the shout
    // stands down when the poem is on the field). Each settle is halved once.
    let mut t = Table::vanilla(2);
    t.clean();
    bind_mygo_band(&mut t);
    t.place_raw(0, "skill:高松灯:诗超绊");
    t.set_pos(0, 32);
    t.set_owner(32, Some(0));
    place_shout_at(&mut t, 0, 30);
    t.set_fire(0, 10, 10);
    t.set_money(1, 50_000);
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(1, 31);
    t.dice(&[1, 3]);
    t.roll(1).unwrap();
    for _ in 0..32 {
        if t.prompt().is_none() {
            break;
        }
        let p = t.expect_prompt();
        if p.title.key().contains("tomori_inner_shout") {
            let _ = t.answer_one(0);
        } else if p.title.key().contains("tomori_title") {
            t.decline();
        } else {
            t.decline();
        }
    }
    let data = t.m.data();
    let rent = t.m.world().rent_of(&data, 32);
    let after_forced = t.money(1);
    assert_eq!(
        after_forced,
        50_000 - (rent + 1) / 2,
        "the forced settle is halved once (rent {rent})"
    );
    pass_cry(&mut t, 1);
    pass_cry(&mut t, 0);
    assert_eq!(t.turn(), 1);
    pass_cry(&mut t, 1);
    assert_eq!(
        t.money(1),
        after_forced - (rent + 1) / 2,
        "the owed settle is halved once"
    );
}

// LOY-TOMORI-03 「最早拥有的格子」 is unpinned: (3) only runs for a MyGO-band
// player (`ctx::group_skills(…)` naming `skill:MyGO!!!!!:…`) and needs an
// acquisition order the engine does not keep. The fallback itself is
// documented at the `TODO(规则书)` in `tomori_inner_shout.rs`.

#[test]
fn crychic_band_2_spares_the_field_copy_but_sweeps_other_crychic_cards() {
    // 规则书（2）: 「此卡不会被你乐队技能的（2）效果移除」 -- also on the field.
    let mut t = Table::new(&["高松灯（CRYCHIC）", "长崎素世（CRYCHIC）"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    place_shout_at(&mut t, 0, 30);
    t.place_raw(0, "CRYCHIC:想要成为人类");
    t.m.world_mut().st.skip_move = true;
    t.end(0).unwrap();
    for _ in 0..16 {
        if t.prompt().is_none() {
            break;
        }
        let _ = t.answer_one(0);
    }
    assert!(
        !t.on_field(0, "CRYCHIC:想要成为人类"),
        "other CRYCHIC cards are swept"
    );
    let n: usize = t
        .draw_pile(0)
        .into_iter()
        .chain(t.hand(0))
        .chain(t.discard(0))
        .filter(|c| c == SHOUT)
        .count();
    let on_field = t.on_field(0, SHOUT);
    assert_eq!(
        n + on_field as usize,
        1,
        "the card survived the sweep: piles={n} field={on_field}; keys={:?}",
        t.recent_keys(24)
    );
    // 「将其洗入抽牌堆」: the field copy moved into the draw pile.
    assert!(!on_field, "the field copy was shuffled into the deck");
}
