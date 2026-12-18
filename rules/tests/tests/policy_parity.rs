//! The seat-view entry (`act_for_view`, what a real client calls) == the live
//! one (`act_for`) on the same decision -- same command, same card / value /
//! card list.
//!
//! A bot seat is driven over the human interface (`docs/BOT-DRIVE.md`), so the
//! online path (server / worker: `view` -> policy -> `act`) must decide exactly
//! like the harness path on the live match. The view is determinized on a
//! fixed seed; the seat's own zones are public to itself, so every covered
//! surface has to agree.
//!
//! Covered surfaces: a rich and a low-cash [pass-reward] prompt, a turn start
//! in 运营 (roll), a `skip_move` surface (end) and an over-hand discard.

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

use bot_core::policy::act_for;
use game_core::state::{stage, BotMentality};
use rules_spec::global::movement::BOARD_TILES;
use rules_spec::Table;

/// Make `who` a bot seat (the policy answers it either way).
fn hold(t: &mut Table, who: usize) {
    t.make_bot(who, BotMentality::Standard);
}

/// Both entries must produce the exact same command for `who`.
fn assert_same(t: &Table, who: usize, label: &str) {
    let member = t.m.state().players[who].member;
    let want = act_for(&t.m, member);
    let view = bot_core::view::SeatView::from_match(&t.m, member);
    let rules: std::sync::Arc<dyn game_core::engine::CardRules> = rules_spec::rules();
    let mut rng = bot_core::determinize::DeterminizerRng::new(0);
    let got = bot_core::policy::act_for_view(&rules_spec::data(), &rules, &view, &mut rng);
    assert_eq!(
        got, want,
        "{label}: the seat-view entry diverged from the live one"
    );
}

/// Roll past CiRCLE from `money` and stop with the [pass-reward] prompt open.
fn pass_reward_prompt(money: i32) -> Table {
    let mut t = Table::vanilla(2);
    hold(&mut t, 0);
    t.set_money(0, money);
    t.set_draw(0, &["通用:GREAT!", "通用:PERFECT!"]);
    t.set_pos(0, BOARD_TILES - 2);
    t.set_pos(1, 10);
    t.begin_turn(0);
    t.dice(&[3]);
    t.roll(0).unwrap();
    t.tick_until("the [pass-reward] prompt opens", |t| {
        t.prompt()
            .is_some_and(|p| p.title.key().contains("pass_reward"))
    });
    t
}

fn card_and_money_options(t: &Table) -> (usize, usize) {
    let p = t.prompt().expect("pass-reward prompt open");
    let card = p
        .options
        .iter()
        .position(|o| o.key().contains("pass_reward.card"))
        .expect("a card option");
    let money = p
        .options
        .iter()
        .position(|o| o.key().contains("pass_reward.money"))
        .expect("a money option");
    (card, money)
}

#[test]
fn rich_pass_reward_parity() {
    let t = pass_reward_prompt(100_000);
    let (card, _money) = card_and_money_options(&t);
    let member = t.m.state().players[0].member;
    let got = act_for(&t.m, member).expect("an answer");
    assert_eq!(got.act, "answer");
    assert_eq!(got.value as usize, card, "above the cap the card wins");
    assert_same(&t, 0, "rich pass-reward");
}

#[test]
fn low_cash_pass_reward_parity() {
    let t = pass_reward_prompt(4_000);
    let (_card, money) = card_and_money_options(&t);
    let member = t.m.state().players[0].member;
    let got = act_for(&t.m, member).expect("an answer");
    assert_eq!(got.act, "answer");
    assert_eq!(got.value as usize, money, "below the ramp the money wins");
    assert_same(&t, 0, "low-cash pass-reward");
}

#[test]
fn turn_start_roll_parity() {
    let mut t = Table::vanilla(2);
    hold(&mut t, 0);
    t.begin_turn(0);
    t.set_hand(0, &[]);
    let member = t.m.state().players[0].member;
    assert_eq!(act_for(&t.m, member).map(|m| m.act), Some("roll".into()));
    assert_same(&t, 0, "turn start");
}

#[test]
fn skip_move_end_parity() {
    let mut t = Table::vanilla(2);
    hold(&mut t, 0);
    t.begin_turn(0);
    t.set_hand(0, &[]);
    t.m.world_mut().st.skip_move = true;
    let member = t.m.state().players[0].member;
    assert_eq!(act_for(&t.m, member).map(|m| m.act), Some("end".into()));
    assert_same(&t, 0, "skip_move");
}

#[test]
fn over_hand_discard_parity() {
    let mut t = Table::vanilla(2);
    hold(&mut t, 0);
    t.begin_turn(0);
    t.set_hand(0, &["通用:GREAT!"; 12]);
    {
        let w = t.m.world_mut();
        w.st.turn = 0;
        w.st.step = stage::END;
        w.st.skip_move = false;
    }
    let member = t.m.state().players[0].member;
    let got = act_for(&t.m, member).expect("a discard");
    assert_eq!(got.act, "discard");
    assert_same(&t, 0, "over-hand");
}
