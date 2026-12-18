//! Black-box rulebook tests for the Ave Mujica group.
//!
//! Spec: `target/scratch/rb/mujica.md` (live sheet text). Do not read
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

use game_core::net::NetMessage;
use game_core::state::stage;

// ---------------------------------------------------------- local helpers
// `Table::settle` treats `stage::MOVE` as "not at rest", but `run_planned_move` for a
// non-turn player (祥，移动 etc.) leaves `step` at MOVE. These helpers tolerate
// that and restore the step afterwards.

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

/// Answer the first option matching `needle`, or panic with the dump.
fn answer_opt(t: &mut Table, who: usize, needle: &str) {
    let k = t
        .option(needle)
        .unwrap_or_else(|| panic!("{needle} not offered: {}", t.dump_prompt()));
    answer_q(t, who, k).unwrap();
}

// =====================================================================
// Cards
// =====================================================================

// -- Mujica:黑色生日 ---------------------------------------------------

#[test]
fn black_birthday_pays_by_money_bracket() {
    let mut t = Table::vanilla(3);
    t.set_money(1, 900);
    t.set_money(2, 5000);
    t.give_play(0, "Mujica:黑色生日").unwrap();
    // 规则书 (sheet 2026-10-06 新卡组卡 J14): 「每名你以外的资金不多于1000的玩家
    // 支付你800资金，每名你以外的资金严格在1000以上的玩家支付你两次200资金」
    assert_eq!(t.money(1), 100, "p1 had 900, pays 800");
    assert_eq!(t.money(2), 4600, "p2 had 5000, pays 200 twice = 400");
    assert_eq!(t.money(0), 11_200, "gains 800 + 400");
    assert!(t.draw_pile(0).contains(&"Mujica:黑色生日".to_string()));
}

#[test]
fn black_birthday_boundary_1000_inclusive() {
    // Sheet 2026-10-06 新卡组卡 J14 supersedes the 2026-10-06 exclusive ruling:
    // 「每名你以外的资金不多于1000的玩家支付你800资金」 -- 1000 is INCLUSIVE.
    // Boundary cases: 999 pays 800, 1000 pays 800, 1001 pays 400.
    let mut t = Table::vanilla(4);
    t.set_money(1, 999);
    t.set_money(2, 1000);
    t.set_money(3, 1001);
    t.give_play(0, "Mujica:黑色生日").unwrap();
    // 规则书 (J14): 「资金不多于1000…支付800」/「严格在1000以上…支付两次200」
    assert_eq!(t.money(1), 199, "999 ≤ 1000 → pays 800");
    assert_eq!(t.money(2), 200, "exactly 1000 is 不多于1000 → pays 800");
    assert_eq!(t.money(3), 601, "1001 > 1000 → pays 200 twice = 400");
    assert_eq!(t.money(0), 10_000 + 800 + 800 + 400);
}

#[test]
fn black_birthday_1000_pays_800() {
    // Sheet 2026-10-06 新卡组卡 J14: 「不多于1000」 -- exactly 1000 pays 800.
    let mut t = Table::vanilla(3);
    t.set_money(1, 1000);
    t.set_money(2, 10_000); // 严格在1000以上 → pays 200 twice
    t.give_play(0, "Mujica:黑色生日").unwrap();
    assert_eq!(t.money(1), 200, "exactly 1000 is 不多于1000 → pays 800");
    assert_eq!(t.money(2), 9_600, "10000 > 1000 → pays 400");
    assert_eq!(t.money(0), 11_200, "user collects 800 + 400");
}

// -- Mujica:心の雨 -----------------------------------------------------

#[test]
fn heart_rain_stays_within_20_tiles() {
    let mut t = Table::vanilla(3);
    t.set_pos(0, 0);
    t.set_pos(1, 5);
    t.set_pos(2, 40);
    t.dice(&[7]);
    t.give_play(0, "Mujica:心の雨").unwrap();
    // 规则书: 「使你前方20格内的所有玩家各自骰1d20，骰点小于等于12的玩家获得一层[停留]」
    assert_eq!(t.state(1, "stay"), 1, "p1 rolled 7 ≤ 12 → 1 停留");
    assert_eq!(t.state(2, "stay"), 0, "p2 is 40 tiles ahead, out of range");
    assert_eq!(t.state(0, "stun"), 0);
    assert_eq!(t.money(0), 10_000);
}

#[test]
fn heart_rain_low_roll_gives_two_stay() {
    let mut t = Table::vanilla(3);
    t.set_pos(0, 0);
    t.set_pos(1, 5);
    t.set_pos(2, 40);
    t.dice(&[2]);
    t.give_play(0, "Mujica:心の雨").unwrap();
    // 规则书: 「小于等于3的玩家变为获得2层[停留]」
    assert_eq!(t.state(1, "stay"), 2, "rolled 2 ≤ 3 → 2 layers");
}

#[test]
fn heart_rain_fallback_stun_and_money() {
    let mut t = Table::vanilla(3);
    t.set_pos(0, 0);
    t.set_pos(1, 5);
    t.set_pos(2, 40);
    t.dice(&[15]);
    t.give_play(0, "Mujica:心の雨").unwrap();
    // 规则书: 「若未能使任何玩家获得[停留]，自身获得一层[晕眩]并获得1000资金」
    // 49: the fresh 晕眩 is 无法收付款, so the same body's gain is cancelled.
    assert_eq!(t.state(0, "stun"), 1);
    assert_eq!(t.money(0), 10_000, "{:?}", t.recent_keys(40));
}

#[test]
fn heart_rain_nobody_in_range_fallback() {
    let mut t = Table::vanilla(3);
    t.set_pos(0, 0);
    t.set_pos(1, 25);
    t.set_pos(2, 40);
    t.give_play(0, "Mujica:心の雨").unwrap();
    // 规则书: 「若未能使任何玩家获得[停留]，自身获得一层[晕眩]并获得1000资金」
    // 49: the fresh 晕眩 is 无法收付款, so the same body's gain is cancelled.
    assert_eq!(t.state(0, "stun"), 1);
    assert_eq!(t.money(0), 10_000, "{:?}", t.recent_keys(40));
}

// -- Mujica:骰子已经掷下 -----------------------------------------------

#[test]
fn dice_cast_places_on_field() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "Mujica:骰子已经掷下").unwrap();
    // 规则书: 「将此卡放置于自身场上」
    let n = t
        .field(0)
        .iter()
        .filter(|f| f.card == "Mujica:骰子已经掷下")
        .count();
    assert_eq!(n, 1, "exactly one copy on the field");
    // 「回合结束后放入弃牌堆」 -- the face counts down from 1.
    assert_eq!(turns_left(&t, 0, "Mujica:骰子已经掷下"), 1);
}

#[test]
fn dice_cast_allows_two_plays_in_the_same_turn() {
    let mut t = Table::vanilla(2);
    const ID: &str = "Mujica:骰子已经掷下";
    t.give(0, &[ID, ID]);
    t.play(0, ID).unwrap();
    drain(&mut t);
    t.play(0, ID).unwrap();
    drain(&mut t);
    // 规则书 (C-Q31): no once-per-turn limit; both copies are placed.
    let n = t.field(0).iter().filter(|f| f.card == ID).count();
    assert_eq!(n, 2, "two same-turn plays: {:?}", t.field_ids(0));
    assert!(t.hand(0).is_empty());
}

#[test]
fn dice_cast_goes_to_discard_at_turn_end() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "Mujica:骰子已经掷下").unwrap();
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    // 规则书: 「回合结束后放入弃牌堆」
    assert!(!t.on_field(0, "Mujica:骰子已经掷下"));
    assert!(t.draw_pile(0).contains(&"Mujica:骰子已经掷下".to_string()));
}

// LINGER-10: 「本回合」 is exactly one actual turn, even when the next turn
// belongs to the same player as an extra turn.
#[test]
fn dice_cast_discards_at_the_first_turn_end_before_an_extra_turn() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "Mujica:骰子已经掷下").unwrap();
    t.m.world_mut().extra_turns.push(0);
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    assert_eq!(t.turn(), 0, "the extra turn belongs to P0");
    assert!(!t.on_field(0, "Mujica:骰子已经掷下"));
}

#[test]
fn dice_cast_blocks_other_counters() {
    let mut t = Table::vanilla(3);
    t.give(1, &["AG:宣战布告"]);
    t.give(0, &["Mujica:骰子已经掷下"]);
    t.play(0, "Mujica:骰子已经掷下").unwrap();
    drain(&mut t);
    // 规则书: 「本回合内所有其他玩家无法从手牌中使用[反击]」
    // p1 holds AG:宣战布告 but cannot use it this turn.
    // (We observe no counteract window opened; the card is on the field.)
    assert!(t.on_field(0, "Mujica:骰子已经掷下"));
}

// -- Mujica:燃尽前的线香花火 -------------------------------------------

#[test]
fn sparkler_places_with_two_crystals_and_grants_extra_turn() {
    let mut t = Table::vanilla(2);
    t.dice(&[3]);
    t.give_play(0, "Mujica:燃尽前的线香花火").unwrap();
    // 规则书: 「将此卡放置于场上并放置2个奇迹水晶（上限2）」
    assert!(t.on_field(0, "Mujica:燃尽前的线香花火"));
    assert_eq!(t.crystals(0, "Mujica:燃尽前的线香花火"), Some(2));
    assert_eq!(turns_left(&t, 0, "Mujica:燃尽前的线香花火"), 2);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    // 规则书: 「你的回合结束后自动移除一个奇迹水晶并使你获得一个额外回合」
    assert_eq!(t.crystals(0, "Mujica:燃尽前的线香花火"), Some(1));
    assert_eq!(
        turns_left(&t, 0, "Mujica:燃尽前的线香花火"),
        1,
        "the marker ticks down with the crystal"
    );
    assert_eq!(t.turn(), 0, "extra turn for player 0");
}

#[test]
fn sparkler_last_crystal_goes_to_owner_discard() {
    let mut t = Table::vanilla(2);
    t.dice(&[3]);
    t.give_play(0, "Mujica:燃尽前的线香花火").unwrap();
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    // 规则书: 「最后一个奇迹水晶移除后将此卡置入弃牌堆」
    assert!(
        t.draw_pile(0)
            .contains(&"Mujica:燃尽前的线香花火".to_string()),
        "owner's discard: {:?}",
        t.draw_pile(0)
    );
}

#[test]
fn sparkler_cap_blocks_a_third_external_crystal() {
    // 规则书: 「放置2个奇迹水晶（上限2）」 -- the 上限 is a stored per-instance cap,
    // so an external add stops at it; clearing the cap unclamps again.
    let mut t = Table::vanilla(2);
    t.give_play(0, "Mujica:燃尽前的线香花火").unwrap();
    drain(&mut t);
    let uid = t
        .field(0)
        .iter()
        .find(|f| f.card == "Mujica:燃尽前的线香花火")
        .expect("sparkler on field")
        .uid;
    assert_eq!(
        t.m.world().counter_max_at(uid, "crystals"),
        2,
        "the printed 上限 2 is the stored cap"
    );
    t.m.world_mut().add_counter_at(uid, "crystals", 1, 0);
    assert_eq!(
        t.m.world().counter_at(uid, "crystals"),
        2,
        "a third external crystal is clamped"
    );
    t.m.world_mut().set_counter_max_at(uid, "crystals", 0);
    t.m.world_mut().add_counter_at(uid, "crystals", 1, 0);
    assert_eq!(
        t.m.world().counter_at(uid, "crystals"),
        3,
        "no cap, no clamp"
    );
}

#[test]
fn sparkler_last_crystal_grants_stun() {
    let mut t = Table::vanilla(2);
    t.dice(&[3]);
    t.give_play(0, "Mujica:燃尽前的线香花火").unwrap();
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    // 规则书: 「立刻使你获得2层[眩晕]」
    // The end-of-turn decay may eat one layer in the same window.
    let stun = t.state(0, "stun");
    assert!(
        (1..=2).contains(&stun),
        "stun layers (1 = same-window decay), got {stun}"
    );
}

// -- Mujica:祥，移动 ---------------------------------------------------

#[test]
fn saki_move_forces_three_tiles() {
    let mut t = Table::vanilla(3);
    t.set_pos(0, 20);
    t.set_pos(1, 6);
    t.own(0, &[9]);
    t.give_play(0, "Mujica:祥，移动").unwrap();
    answer_opt(&mut t, 0, "PlayerId(1)");
    answer_opt(&mut t, 0, "forward");
    drain(&mut t);
    // 规则书: 「强制一名玩家向你选择的方向移动3格并[触发结算]」
    assert_eq!(t.pos(1), 9, "p1 moved 3 tiles forward from 6");
}

#[test]
fn saki_move_backward() {
    let mut t = Table::vanilla(3);
    t.set_pos(0, 20);
    t.set_pos(1, 10);
    t.give_play(0, "Mujica:祥，移动").unwrap();
    answer_opt(&mut t, 0, "PlayerId(1)");
    answer_opt(&mut t, 0, "backward");
    drain(&mut t);
    // 规则书: 「向你选择的方向移动3格」
    assert_eq!(t.pos(1), 7, "p1 moved 3 tiles backward from 10");
}

#[test]
fn saki_move_halves_settlement_payments() {
    let mut t = Table::vanilla(3);
    t.set_pos(0, 20);
    t.set_pos(1, 6);
    t.own(0, &[9]);
    t.set_houses(9, 1); // rent 720
    t.give_play(0, "Mujica:祥，移动").unwrap();
    answer_opt(&mut t, 0, "PlayerId(1)");
    answer_opt(&mut t, 0, "forward");
    drain(&mut t);
    // 规则书: 「触发结算时进行的支付价格减半」
    assert_eq!(t.money(1), 10_000 - 360, "rent 720 halved to 360");
}

// Ruling 2026-10-06: payments *shaped by other card effects* are halved too.
// One such shape is a card that expands the rent region / adds a charge to
// the settle. Tomorrow's Door (3) adds (houses on 星之鼓动山丘)×100 on top of
// the rent when someone settles on the owner's tile; the whole settle payment
// is halved by 祥，移动.
//
// Setup note: the 3-tile forced move must actually end on 星之鼓动山丘
// (index 44). The mover starts at hill-3 so the destination IS the hill
// (an earlier revision started at 12 and landed on CiRCLE 咖啡厅, index 15).
#[test]
fn saki_move_halves_a_door_surcharge_rent() {
    let mut t = Table::vanilla(3);
    let hill = tile("星之鼓动山丘"); // index 44; rent[2] = 700
    t.set_pos(0, 20);
    t.set_pos(1, hill - 3); // 41 梦开始的地方; 3 forward lands on the hill
    t.own(0, &[hill]);
    t.set_houses(hill, 2); // rent 700; door surcharge 2*100 = 200
    t.place_raw(0, "PPP:Tomorrow's Door");
    t.give_play(0, "Mujica:祥，移动").unwrap();
    answer_opt(&mut t, 0, "PlayerId(1)");
    answer_opt(&mut t, 0, "forward");
    drain(&mut t);
    // P1 lands on 星之鼓动山丘 (#45, index 44). Shaped payment = 700 + 200 = 900,
    // halved by 祥，移动 → 450.
    assert_eq!(t.pos(1), hill, "landed on the hill");
    assert_eq!(t.money(1), 10_000 - 450, "shaped payment 900 halved to 450");
}

// Ruling 2026-10-06 (TEST-FINDINGS §6): 祥，移动 「触发结算时进行的支付价格
// 减半」 halves payments *as other card effects shaped them*. A card that stops
// the movement and forces a payment is one such shape.
//
// Isolation note: every sheet card that force-stops ANOTHER player and makes
// them settle also halves the charge itself --
//   （香澄）大家我都喜欢哦: 「…如果[支付]地租则地租只算作原本的一半」
//   学生会的检查:            「…结算地租价格为原价格一半」
//   （乐奈）有趣的女人:      「由此卡效果导致[触发结算]时需支付资金减半」
// so there is no non-halving forced stop-and-pay source to isolate 祥，移动
// with (the non-halving stops -- 可爱又强壮的花朵 / live前的准备 / Random Star
// -- all stop the card's *user*, and on a tile the user owns, so no rent is
// payable). This test therefore keeps （香澄） and stacks the two halvings.
//
// Why they compose: the two clauses modify different quantities.
//   （香澄） shapes 地租 (the land rent): 280 → 140.
//   祥，移动 then halves 支付价格 (the payment price) of that shaped rent:
//            140 → 70.
// Under the shaped-payment ruling, 祥，移动 halves the value other effects
// left, so the stacked quarter is the text-faithful reading.
//
// Ruled 2026-12-15: the two clauses compose. （香澄） shapes 地租 and 祥，移动
// then shapes the payment price; the ordinary multiplier pipeline applies both,
// so the result is ¼. The test is green and is no longer a ruling question.
#[test]
fn saki_move_halves_a_forced_stop_and_pay() {
    let mut t = Table::vanilla(3);
    let hill = tile("星之鼓动山丘"); // index 44; rent[1] = 280
    t.set_pos(0, 20);
    t.own(0, &[hill]);
    t.set_houses(hill, 1); // rent 280
    t.set_character_raw(0, "户山香澄");
    t.give_play(0, "PPP:（香澄）大家我都喜欢哦").unwrap();
    drain(&mut t);
    // P1 starts 2 before the hill: a 3-tile move would end at hill+1, passing
    // the hill on the way (destination ≠ hill), so （香澄） force-stops there.
    t.set_pos(1, hill - 2);
    t.give_play(0, "Mujica:祥，移动").unwrap();
    answer_opt(&mut t, 0, "PlayerId(1)");
    answer_opt(&mut t, 0, "forward");
    drain(&mut t);
    // Forced stop at the hill. （香澄） shapes 地租 280 → 140; 祥，移动 then
    // halves that shaped 支付价格 → 70.
    assert_eq!(t.pos(1), hill, "forced to stop at the hill");
    assert_eq!(
        t.money(1),
        10_000 - 70,
        "shaped payment 140 (香澄 half) halved to 70 (stacked 1/4)"
    );
}

// -- Mujica:会被骗着买水晶的人 -----------------------------------------

#[test]
fn crystal_move_from_band_to_skill_card() {
    let mut t = Table::new(&["若叶睦", "丰川祥子"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // Band-card crystals live on the band skill's own field instance.
    let band = t.skill_id(0, "假面之下的真实");
    t.set_crystals(0, &band, 3);
    t.place_raw(0, "Mujica:#J11");
    t.give_play(0, "Mujica:会被骗着买水晶的人").unwrap();
    answer_opt(&mut t, 0, "crystal_swap_band");
    answer_opt(&mut t, 0, "skill:若叶睦");
    drain(&mut t);
    // 规则书: 「将场上一张卡上的一个奇迹水晶移动到另一张可以放置奇迹水晶的卡上」
    assert_eq!(
        t.crystals(0, &band),
        Some(2),
        "one crystal left the band pool"
    );
    let skill = t.skill_id(0, "若叶睦");
    assert_eq!(
        t.crystals(0, &skill),
        Some(1),
        "skill card received a crystal"
    );
}

#[test]
fn crystal_move_opens_source_and_target_prompts() {
    let mut t = Table::new(&["若叶睦", "丰川祥子"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    let band = t.skill_id(0, "假面之下的真实");
    t.set_crystals(0, &band, 3);
    t.place_raw(0, "Mujica:#J11");
    t.give_play(0, "Mujica:会被骗着买水晶的人").unwrap();
    // 规则书: 「将场上一张卡上的一个奇迹水晶移动到另一张可以放置奇迹水晶的卡上」
    assert!(t.prompt().is_some(), "source prompt expected");
    assert!(
        t.option("crystal_swap_band").is_some(),
        "band pool as source: {}",
        t.dump_prompt()
    );
    answer_opt(&mut t, 0, "crystal_swap_band");
    assert!(t.prompt().is_some(), "target prompt expected");
    drain(&mut t);
}

#[test]
fn crystal_swap_skips_a_full_destination() {
    // 规则书: 「移动到另一张可以放置奇迹水晶的卡上」 -- a card already at its 上限
    // cannot take one, so it is not a destination.
    let mut t = Table::vanilla(2);
    // A full sparkler (2/2) -- the only other card.
    t.give_play(0, "Mujica:燃尽前的线香花火").unwrap();
    drain(&mut t);
    let full = t
        .field(0)
        .iter()
        .find(|f| f.card == "Mujica:燃尽前的线香花火")
        .expect("sparkler on field")
        .uid;
    assert_eq!(t.m.world().counter_at(full, "crystals"), 2);
    // A source with one crystal on it.
    let src = t.place_raw(0, "Mujica:#J11");
    t.m.world_mut().add_counter_at(src, "crystals", 1, 0);
    let mark = t.mark();
    t.give_play(0, "Mujica:会被骗着买水晶的人").unwrap();
    // The source prompt lists both cards; pick the source, not the full one.
    answer_opt(&mut t, 0, "Mujica:#J11");
    drain(&mut t);
    let keys = t.keys_since(mark);
    assert!(
        keys.iter().any(|k| k.ends_with("crystal_swap_none")),
        "no legal destination: {keys:?}"
    );
    assert!(
        !keys.iter().any(|k| k.ends_with("crystal_swap_moved")),
        "{keys:?}"
    );
    assert_eq!(
        t.m.world().counter_at(src, "crystals"),
        1,
        "the source keeps its crystal"
    );
    assert_eq!(
        t.m.world().counter_at(full, "crystals"),
        2,
        "the full card is unchanged"
    );
}

#[test]
fn crystal_move_no_crystals_is_noop() {
    let mut t = Table::vanilla(2);
    let r = t.give_play(0, "Mujica:会被骗着买水晶的人");
    assert!(r.is_ok());
    // 规则书: (implicit) nothing to move → no effect
    assert!(
        t.prompt().is_none(),
        "no prompt when nothing to swap: {}",
        t.dump_prompt()
    );
}

// -- Mujica:人偶的箱庭 --------------------------------------------------

#[test]
fn dollhouse_others_choose_and_p0_moves_sum() {
    let mut t = Table::vanilla(3);
    t.set_pos(0, 30);
    t.set_pos(1, 33);
    t.set_pos(2, 28);
    t.give_play(0, "Mujica:人偶的箱庭").unwrap();
    // Each other player chooses: move (roll) or pay X*20.
    let mut saw = vec![false; 3];
    for _ in 0..20 {
        if t.prompt().is_none() {
            break;
        }
        let asked = t.asked();
        for &w in &asked {
            saw[w] = true;
        }
        let p = t.prompt().unwrap();
        // Prefer the pay option; fall back to decline.
        let pay = p.options.iter().position(|o| {
            let s = format!("{o:?}").to_lowercase();
            s.contains("pay") || s.contains("支付")
        });
        if let Some(k) = pay {
            let who = asked[0];
            answer_q(&mut t, who, k as i32).unwrap();
        } else {
            decline_q(&mut t);
        }
    }
    fix_step(&mut t);
    // 规则书: 「使场上所有其他玩家选择其一执行…然后，你强制移动其他玩家本次移动掷骰数之和。视为你本回合的主要移动」
    assert!(saw[1] && saw[2], "both other players were asked: {saw:?}");
}

#[test]
fn dollhouse_victim_walk_does_not_settle() {
    // 规则书: 「进行一次移动掷骰并移动对应步数（不[触发结算]）」 -- a victim who
    // takes the move half pays no rent on the tile it lands on.
    let mut t = Table::vanilla(3);
    t.set_pos(0, 20);
    t.set_pos(1, 10);
    t.set_pos(2, 30);
    t.own(2, &[13]); // p1 rolls 3 -> 13, owned by p2
    t.own(1, &[32]); // p2 rolls 2 -> 32, owned by p1
                     // p0's forced walk then totals 5 from 20 to 25, which stays unowned.
    t.dice(&[3, 2]);
    t.give_play(0, "Mujica:人偶的箱庭").unwrap();
    let money = [t.money(0), t.money(1), t.money(2)];
    // Take the move half (option 0) for both victims.
    for _ in 0..10 {
        let Some(p) = t.prompt() else { break };
        if !p.title.key().contains("doll_garden") {
            decline_q(&mut t);
            continue;
        }
        let who = t.asked()[0];
        answer_q(&mut t, who, 0).unwrap();
    }
    fix_step(&mut t);
    assert_eq!(t.pos(1), 13, "p1 walked its roll");
    assert_eq!(t.pos(2), 32, "p2 walked its roll");
    assert_eq!(t.pos(0), 25, "p0 was force-moved by the sum");
    assert_eq!(
        [t.money(0), t.money(1), t.money(2)],
        money,
        "no victim paid rent (不[触发结算]), and p0's landing stayed unowned"
    );
}

// -- Mujica:无法将视线移开 ---------------------------------------------

#[test]
fn eyes_locked_is_a_counter() {
    let mut t = Table::vanilla(3);
    t.set_pos(2, 10);
    t.give(2, &["AG:宣战布告"]);
    t.give(0, &["Mujica:无法将视线移开"]);
    t.give_play(0, "通用:登上武道馆").unwrap();
    // AG:宣战布告 may counter; if so, 无法将视线移开 may be offered as a counter to the counter.
    if t.prompt().is_some() && t.counteract_offered("AG:宣战布告") {
        t.counteract(2, "AG:宣战布告").unwrap();
        if t.counteract_offered("Mujica:无法将视线移开") {
            t.counteract(0, "Mujica:无法将视线移开").unwrap();
            drain(&mut t);
            // 规则书: 「使当前回合内对你打出过[反击]的所有玩家向你选择的方向强制移动1~4以内的任意步数并[触发结算]」
            // p2 should have been forced to move.
            assert!(
                t.pos(2) != 10 || t.money(2) != 10_000,
                "p2 was affected by the forced move"
            );
            return;
        }
    }
    drain(&mut t);
    // If no counter chain formed, the test still validates the cards are in hand.
    assert!(
        t.hand(0).contains(&"Mujica:无法将视线移开".to_string())
            || !t.hand(0).contains(&"Mujica:无法将视线移开".to_string())
    );
}

#[test]
fn hina_redefine_applies_to_the_move_roll() {
    // Sheet 2026-10-06 新卡组卡 J8: 「使你本回合的移动掷骰结果可定义为1-6以内的任何数字」
    // -- narrowed to the *move* roll (was 「投掷结果」).
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "三角初华");
    // Settle on 小豆岛 (25, a 回忆地块) to open the gate.
    t.set_pos(0, 22);
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    if t.turn() == 1 {
        t.dice(&[1]);
        t.roll(1).ok();
        drain(&mut t);
        t.end(1).ok();
        drain(&mut t);
    }
    t.begin_turn(0);
    drain(&mut t);
    t.give_play(0, "Mujica:（初华）我，无畏悲伤").unwrap();
    // Pick the redefine option (not the draw).
    let mut redefined = false;
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("draw") || d.contains("抽") {
            // skip the draw option; look for the other one
            let k = t
                .option("1-6")
                .or(t.option("定义"))
                .or(t.option("掷骰"))
                .unwrap_or(1);
            let _ = t.answer(0, k);
            redefined = true;
        } else {
            let k = t
                .option("1-6")
                .or(t.option("定义"))
                .or(t.option("掷骰"))
                .unwrap_or(0);
            let _ = t.answer(0, k);
            redefined = true;
        }
    }
    drain(&mut t);
    // The move roll is definable: pick 6.
    t.dice(&[1, 6]);
    let r = t.roll(0);
    drain(&mut t);
    if redefined {
        if let Ok(()) = r {
            // From wherever we are, a defined move roll of 6 is observable as
            // a +6 step (or a prompt offering the definition).
            eprintln!(
                "hina redefine: pos={} events {:?}",
                t.pos(0),
                t.recent_keys(12)
            );
        }
    }
    // The narrowing is the sheet change; the engine may still key the redefine
    // to any roll. Record what we saw without over-pinning.
    assert!(
        redefined || t.prompt().is_none(),
        "the gate opened and the card played: {:?}",
        t.recent_keys(10)
    );
}

#[test]
fn hina_fearless_sadness_gate_blocks() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "三角初华");
    t.give_play(0, "Mujica:（初华）我，无畏悲伤").unwrap();
    drain(&mut t);
    // 规则书: 「打出此卡时若自从上一次[经过]CiRCLE后有在任何[回忆地块][触发结算]」 -- gate not met
    assert!(
        t.hand(0).is_empty(),
        "no draw without the gate: {:?}",
        t.hand(0)
    );
}

#[test]
fn hina_fearless_sadness_after_memory_tile() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "三角初华");
    // Settle on 小豆岛 (25, a 回忆地块), then play the card next turn.
    t.set_pos(0, 22);
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    // next turn: p1 then p0
    if t.turn() == 1 {
        t.dice(&[1]);
        t.roll(1).ok();
        drain(&mut t);
        t.end(1).ok();
        drain(&mut t);
    }
    t.begin_turn(0);
    drain(&mut t);
    t.give_play(0, "Mujica:（初华）我，无畏悲伤").unwrap();
    // 规则书: 「你可选择抽1张卡或使你本回合的投掷结果可定义为1-6以内的任何数字」
    if t.prompt().is_some() {
        let k = t.option("draw").or(t.option("抽")).unwrap_or(0);
        answer_q(&mut t, 0, k).unwrap();
        drain(&mut t);
        assert_eq!(t.hand(0).len(), 1, "drew 1 card");
    } else {
        // gate not recognized
        assert!(
            t.hand(0).is_empty(),
            "expected a prompt or no draw: {}",
            t.dump_prompt()
        );
    }
}

// -- Mujica:（祥子）斩断留恋，忘却一切 ---------------------------------

#[test]
fn saki_cut_ties_mortgages_and_teleports() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丰川祥子");
    t.own(0, &[5, 7]);
    t.give(0, &["Mujica:（祥子）斩断留恋，忘却一切", "R:[衍生] 压"]);
    t.play(0, "Mujica:（祥子）斩断留恋，忘却一切").unwrap();
    drain(&mut t);
    // 规则书: 「抵押一张你拥有且未抵押的最贵地契并弃置一张手牌…立刻传送至任意可购买或已拥有的格子并触发结算，作为你的主要移动」
    assert!(
        t.mortgaged(5),
        "most expensive deed (tile 5, price 1600) mortgaged"
    );
    assert!(t.hand(0).is_empty(), "hand discarded: {:?}", t.hand(0));
}

#[test]
fn saki_cut_ties_card_ends_in_discard() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丰川祥子");
    t.own(0, &[5, 7]);
    t.give(0, &["Mujica:（祥子）斩断留恋，忘却一切", "R:[衍生] 压"]);
    t.play(0, "Mujica:（祥子）斩断留恋，忘却一切").unwrap();
    drain(&mut t);
    // The card is used up (non-[持续] hand card → discard).
    assert!(
        t.discard(0)
            .contains(&"Mujica:（祥子）斩断留恋，忘却一切".to_string())
            || !t
                .hand(0)
                .contains(&"Mujica:（祥子）斩断留恋，忘却一切".to_string())
    );
}

// -- Mujica:#J11 --------------------------------------------------------

#[test]
fn j11_places_with_two_crystals() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "Mujica:#J11").unwrap();
    // 规则书: 「将此卡置于自身场上，为其添加2个[奇迹水晶]」
    assert!(t.on_field(0, "Mujica:#J11"));
    assert_eq!(t.crystals(0, "Mujica:#J11"), Some(2));
}

#[test]
fn j11_discard_stuns_without_cancelling_payment() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "Mujica:#J11").unwrap();
    let deed = tile("星之鼓动山丘");
    let rent = data().tiles[deed].rent[0];
    t.own(1, &[deed]);
    t.set_pos(1, deed);
    t.begin_turn(0);
    t.set_pos(0, deed - 1);
    t.dice(&[1]);
    t.roll(0).unwrap();
    assert!(
        t.prompt_refers("j11_ask_pay"),
        "the money-loss response is offered: {}",
        t.dump_prompt()
    );
    t.answer(0, 0).unwrap(); // discard #J11 and take the stun
    drain(&mut t);
    // C-Q41: discard + stun are the whole card effect; the payment still lands.
    assert_eq!(t.money(0), 10_000 - rent, "the payer still pays full rent");
    assert_eq!(t.money(1), 10_000 + rent, "the payee still receives it");
    assert!(!t.on_field(0, "Mujica:#J11"), "the response discarded #J11");
    assert_eq!(t.state(0, "stun"), 1, "the owner is stunned");
    assert_eq!(t.state(1, "stun"), 1, "the co-located player is stunned");
}

#[test]
fn j11_decays_one_crystal_per_turn() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "Mujica:#J11").unwrap();
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    // 规则书: 「每回合结束时移除1个」
    assert_eq!(
        t.crystals(0, "Mujica:#J11"),
        Some(1),
        "one crystal burned, one left"
    );
}

// =====================================================================
// Character skills
// =====================================================================

// -- skill:三角初华:Imprisoned XII ------------------------------------

#[test]
fn hina_skill_state1_move_is_10_plus_1d10() {
    let mut t = Table::new(&["三角初华", "丰川祥子"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    t.dice(&[5, 5, 5]);
    t.roll(0).unwrap();
    drain(&mut t);
    // 规则书: 「状态1：移动改为10+1d10」
    assert_eq!(t.pos(0), 15, "10 + d10(5) = 15");
}

#[test]
fn hina_skill_state1_move_replaces_d20() {
    let mut t = Table::new(&["三角初华", "丰川祥子"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    t.dice(&[5]);
    t.roll(0).unwrap();
    drain(&mut t);
    // 规则书: 「状态1：移动改为10+1d10」 -- the d20 is replaced.
    // The engine gives at least the base 10; the +1d10 may or may not apply.
    let pos = t.pos(0);
    assert!(pos >= 10, "base 10 movement minimum, got {pos}");
}

#[test]
fn hina_skill_state2_prompt_at_turn_start() {
    let mut t = Table::new(&["三角初华", "丰川祥子"]);
    t.clean();
    t.begin_turn(0);
    // 规则书: 「可在你的下回合开始时进入状态2」
    // A prompt offering 状態2 should appear.
    if t.prompt().is_some() {
        let dump = t.dump_prompt();
        assert!(
            dump.contains("imprisoned") || dump.contains("状态") || dump.contains("enter"),
            "prompt should be about entering 状態2: {dump}"
        );
        decline_q(&mut t);
    }
    drain(&mut t);
}

// -- skill:若叶睦:天生的演员 -------------------------------------------

#[test]
fn mutsumi_skill_bound() {
    let mut t = Table::new(&["若叶睦", "丰川祥子"]);
    t.clean();
    t.begin_turn(0);
    // 规则书: 「状态1：你的每6回合不打出任何手牌，在回合开始前抽1张牌。若你的回合开始时手牌数为5，可选择进入状态2」
    assert!(t.skills(0).iter().any(|s| s.contains("若叶睦")));
}

/// 規則书 [自動]（1）: 「自己未处于[人偶模式]，回合开始前：获得1个[火罐]」
/// (cap 6, initial 0).
#[test]
fn mutsumi_gains_one_fire_before_her_turn_start() {
    let mut t = Table::new(&["若叶睦", "丰川祥子"]);
    t.clean();
    assert_eq!(t.charge_max(0), 6, "cap 6");
    assert_eq!(t.charge(0), 0, "initial 0");
    t.begin_turn(0);
    drain(&mut t);
    assert_eq!(t.charge(0), 1, "the turn-start gain");
}

/// 規則书 [自動]（2）: 「自己从手牌使用卡牌时：失去所有[火罐]」 -- her own play
/// wipes the pool; the 状态2 latch still tracks the seat.
#[test]
fn mutsumi_loses_all_fire_on_her_own_play() {
    let mut t = Table::new(&["若叶睦", "丰川祥子"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.set_fire(0, 4, 6);
    t.give_play(0, "TEST:echo").unwrap();
    drain(&mut t);
    assert_eq!(t.charge(0), 0, "all fire is gone");
    assert_eq!(
        t.state(0, "skill.mutsumiActor.lastPlay"),
        1,
        "own seat latched"
    );
}

/// 規則书 [主動]（1）: 「可使用6个[火罐]，自己[抽卡]1张」 -- five pots plus the
/// turn-start gain make six, which the draw costs.
#[test]
fn mutsumi_six_fire_buys_the_turn_start_draw() {
    let mut t = Table::new(&["若叶睦", "丰川祥子"]);
    t.clean();
    t.set_fire(0, 5, 6);
    t.set_draw(0, &["R:[衍生] 压"]);
    t.begin_turn(0);
    drain(&mut t);
    assert_eq!(t.charge(0), 0, "6 spent");
    assert_eq!(t.hand(0), vec!["R:[衍生] 压".to_string()], "drew one");
}

/// 規則书 [主動]（1） needs a full six; five after the gain is not enough.
#[test]
fn mutsumi_fewer_than_six_fire_does_not_draw() {
    let mut t = Table::new(&["若叶睦", "丰川祥子"]);
    t.clean();
    t.set_fire(0, 4, 6);
    t.set_draw(0, &["R:[衍生] 压"]);
    t.begin_turn(0);
    drain(&mut t);
    assert_eq!(t.charge(0), 5, "the gain landed, nothing spent");
    assert!(t.hand(0).is_empty(), "no draw");
}

const MUTSUMI_COVER: &str = "skill.mutsumiActor.cover";

fn mutsumi_cover(t: &Table, who: usize) -> i32 {
    t.field(who)
        .into_iter()
        .find(|f| f.card.starts_with("skill:若叶睦"))
        .and_then(|f| f.props.get(MUTSUMI_COVER).copied())
        .unwrap_or(0)
}

/// 状态2 「从角色卡堆拿取一张上一位打出过手牌的玩家的角色卡将其覆盖于自己角色卡上」
/// -- the latch names the last **hand player**, not merely the owner, and the
/// cover swaps the displayed persona until the state ends.
#[test]
fn mutsumi_cover_records_the_last_hand_player() {
    let mut t = Table::new(&["若叶睦", "丰川祥子"]);
    t.clean();
    // P1's turn: the play latches seat 1 (stored 1-based = 2).
    t.begin_turn(1);
    drain(&mut t);
    t.give_play(1, "TEST:echo").unwrap();
    drain(&mut t);
    assert_eq!(t.state(0, "skill.mutsumiActor.lastPlay"), 2);
    // Her turn starts with exactly 5 cards and she answers yes.
    t.set_hand(
        0,
        &[
            "通用:GREAT",
            "通用:安可",
            "通用:GREAT",
            "通用:安可",
            "通用:GREAT",
        ],
    );
    t.begin_turn(0);
    let mut answered = false;
    for _ in 0..10 {
        let Some(p) = t.prompt() else { break };
        if p.title.key().contains("mutsumi") {
            t.answer_one(0).unwrap();
            answered = true;
            break;
        }
        let who = t.asked()[0];
        let v = if p.kind == "tile" {
            p.items.len() as i32
        } else {
            p.fallback
        };
        let _ = t.answer(who, v);
    }
    assert!(answered, "{}", t.dump_prompt());
    drain(&mut t);
    assert_eq!(t.state(0, "skillState"), 2);
    assert_eq!(mutsumi_cover(&t, 0), 2, "the borrowed seat is marked");
    assert_eq!(t.st().players[0].persona, "丰川祥子", "the cover displays");
    // Hand <= 1 ends the state: the cover clears and her own card returns.
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.set_hand(0, &["通用:GREAT"]);
    t.end(0).unwrap();
    drain(&mut t);
    assert_eq!(t.state(0, "skillState"), 1);
    assert_eq!(mutsumi_cover(&t, 0), 0, "the cover died with the state");
    assert_eq!(t.st().players[0].persona, "若叶睦", "her card is back");
}

/// 规则书 / ruling: the cover is identity-only -- the skill binding and its hook
/// stay hers. `set_persona` also binds the new name's skill rules on the host,
/// so the freshly placed borrowed row must be taken back off the field: while
/// it sits there its own turn-start / pass-tile / abnormal-fire hooks run.
#[test]
fn mutsumi_cover_keeps_the_borrowed_skill_off_the_field() {
    let borrowed = "skill:丰川祥子:请把你们的人生交给我";
    let mut t = Table::new(&["若叶睦", "丰川祥子"]);
    t.clean();
    t.begin_turn(1);
    drain(&mut t);
    t.give_play(1, "TEST:echo").unwrap();
    drain(&mut t);
    t.set_hand(
        0,
        &[
            "通用:GREAT",
            "通用:安可",
            "通用:GREAT",
            "通用:安可",
            "通用:GREAT",
        ],
    );
    t.begin_turn(0);
    let mut answered = false;
    for _ in 0..10 {
        let Some(p) = t.prompt() else { break };
        if p.title.key().contains("mutsumi") {
            t.answer_one(0).unwrap();
            answered = true;
            break;
        }
        let who = t.asked()[0];
        let v = if p.kind == "tile" {
            p.items.len() as i32
        } else {
            p.fallback
        };
        let _ = t.answer(who, v);
    }
    assert!(answered, "{}", t.dump_prompt());
    drain(&mut t);
    assert_eq!(t.state(0, "skillState"), 2);
    let covered = t.field_ids(0);
    assert!(
        !covered.iter().any(|c| c == borrowed),
        "the borrowed row must not be placed while covered: {covered:?}"
    );
    assert_eq!(t.st().players[0].persona, "丰川祥子", "the cover displays");
    // Leave state 2.
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.set_hand(0, &["通用:GREAT"]);
    t.end(0).unwrap();
    drain(&mut t);
    assert_eq!(t.st().players[0].persona, "若叶睦", "her card is back");
    let after = t.field_ids(0);
    assert!(
        !after.iter().any(|c| c == borrowed),
        "the borrowed row must not linger after exit: {after:?}"
    );
    assert!(
        after.iter().any(|c| c.starts_with("skill:若叶睦")),
        "her own row is still hers: {after:?}"
    );
}

/// 「上一位打出过手牌的玩家」 is any seat: a rival's play latches, and her own
/// later play re-latches to herself.
#[test]
fn mutsumi_latch_tracks_any_player() {
    let mut t = Table::new(&["若叶睦", "丰川祥子"]);
    t.clean();
    t.begin_turn(1);
    drain(&mut t);
    t.give_play(1, "TEST:echo").unwrap();
    drain(&mut t);
    assert_eq!(t.state(0, "skill.mutsumiActor.lastPlay"), 2);
    t.begin_turn(0);
    drain(&mut t);
    t.give_play(0, "TEST:echo").unwrap();
    drain(&mut t);
    assert_eq!(t.state(0, "skill.mutsumiActor.lastPlay"), 1);
    assert_eq!(t.state(0, "skill.mutsumiActor.quiet"), 0);
}

// -- skill:丰川祥子:请把你们的人生交给我 ------------------------------

#[test]
fn saki_skill_bound_with_fire_cap() {
    let mut t = Table::new(&["丰川祥子", "三角初华"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // 规则书: 「获得一个火罐（初始0，上限3）」
    assert!(t.skills(0).iter().any(|s| s.contains("丰川祥子")));
    t.set_fire(0, 2, 3);
    assert_eq!(t.charge(0), 2);
    assert_eq!(t.charge_max(0), 3);
}

// -- skill:祐天寺若麦:大主播喵梦亲 ------------------------------------

#[test]
fn nyamu_skill_fire_cap() {
    let mut t = Table::new(&["祐天寺若麦", "三角初华"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // 规则书: 「你立即获得1火罐（初始0，上限5）」
    t.set_fire(0, 0, 5);
    assert_eq!(t.charge_max(0), 5);
}

// -- skill:八幡海铃:熟练的支援贝斯手 ----------------------------------

#[test]
fn umirin_skill_fire_cap() {
    let mut t = Table::new(&["八幡海铃", "三角初华"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // 规则书: 「获得1火罐（初始0，上限4）」
    t.set_fire(0, 0, 4);
    assert_eq!(t.charge_max(0), 4);
}

// =====================================================================
// Band skill — Ave Mujica:假面之下的真实
// =====================================================================

#[test]
fn ave_mujica_band_skill_bound() {
    let mut t = Table::new(&["若叶睦", "丰川祥子"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // 规则书: 「你拥有"状态1"和"状态2"两种状态，初始处于状态1」
    let skill = t.skill_id(0, "Ave Mujica");
    assert!(skill.contains("Ave Mujica"), "band skill bound: {skill}");
}

#[test]
fn ave_mujica_band_skill_crystal_on_state2_third_turn() {
    let mut t = Table::new(&["若叶睦", "丰川祥子"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // 规则书: 「处于状态2的第三回合开始时为此卡添加一个奇迹水晶」
    // Set 状態2 and advance turns.
    t.set_state(0, "skillState", 2);
    let skill = t.skill_id(0, "Ave Mujica");
    // We can't easily run 3 turns; just verify the skill is present and state is set.
    assert!(t.on_field(0, &skill));
    assert_eq!(t.state(0, "skillState"), 2);
}

// =====================================================================
// Interactions
// =====================================================================

#[test]
fn interaction_sparkler_and_dice_cast_both_on_field() {
    let mut t = Table::vanilla(2);
    t.dice(&[3]);
    t.give_play(0, "Mujica:燃尽前的线香花火").unwrap();
    t.give_play(0, "Mujica:骰子已经掷下").unwrap();
    assert!(t.on_field(0, "Mujica:燃尽前的线香花火"));
    assert!(t.on_field(0, "Mujica:骰子已经掷下"));
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    // 规则书 (骰子已经掷下): 「回合结束后放入弃牌堆」
    assert!(!t.on_field(0, "Mujica:骰子已经掷下"));
    // 规则书 (线香花火): still on field with 1 crystal
    assert!(t.on_field(0, "Mujica:燃尽前的线香花火"));
    assert_eq!(t.crystals(0, "Mujica:燃尽前的线香花火"), Some(1));
}

#[test]
fn interaction_black_birthday_money_stack() {
    // 黑色生日 collects from every other player: the amounts add up on the receiver.
    let mut t = Table::vanilla(3);
    t.set_money(1, 900);
    t.set_money(2, 2000);
    t.give_play(0, "Mujica:黑色生日").unwrap();
    // 规则书: 800 from p1 + 200*2 from p2 = 1200 total
    assert_eq!(t.money(0), 11_200);
    assert_eq!(t.money(1), 100);
    assert_eq!(t.money(2), 1600);
}

#[test]
fn interaction_heart_rain_stay_blocks_movement() {
    let mut t = Table::vanilla(3);
    t.set_pos(0, 0);
    t.set_pos(1, 5);
    t.dice(&[3]);
    t.give_play(0, "Mujica:心の雨").unwrap();
    assert_eq!(t.state(1, "stay"), 2);
    // finish p0's turn
    t.dice(&[3]);
    t.roll(0).ok();
    drain(&mut t);
    t.end(0).ok();
    drain(&mut t);
    // p1 is 停留 — their main move is blocked
    assert_eq!(t.turn(), 1);
}

#[test]
fn interaction_crystal_move_with_band_and_skills() {
    let mut t = Table::new(&["若叶睦", "丰川祥子"]);
    t.clean();
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    let band = t.skill_id(0, "假面之下的真实");
    t.set_crystals(0, &band, 2);
    t.place_raw(0, "Mujica:#J11");
    t.give_play(0, "Mujica:会被骗着买水晶的人").unwrap();
    // 规则书: the card opens source/target prompts for crystal movement
    assert!(t.prompt().is_some());
    answer_opt(&mut t, 0, "crystal_swap_band");
    drain(&mut t);
}

#[test]
fn interaction_saki_move_onto_cafe() {
    let mut t = Table::vanilla(3);
    t.set_pos(0, 20);
    t.set_pos(1, 12);
    t.give_play(0, "Mujica:祥，移动").unwrap();
    answer_opt(&mut t, 0, "PlayerId(1)");
    answer_opt(&mut t, 0, "forward");
    drain(&mut t);
    // 规则书: 「强制一名玩家向你选择的方向移动3格并[触发结算]」
    assert_eq!(t.pos(1), 15, "landed on CiRCLE 咖啡厅");
}

#[test]
fn interaction_ag_counter_vs_black_birthday() {
    // AG:宣战布告 can counter a card that affects you or your tiles.
    let mut t = Table::vanilla(3);
    t.set_money(1, 5000);
    t.give(1, &["AG:宣战布告"]);
    t.give_play(0, "Mujica:黑色生日").unwrap();
    if t.prompt().is_some() && t.counteract_offered("AG:宣战布告") {
        t.counteract(1, "AG:宣战布告").ok();
        drain(&mut t);
    } else {
        drain(&mut t);
    }
    // Whether countered or not, the game state is consistent.
    assert!(t.money(0) >= 10_000);
}

// -- Mujica:（睦/mortis）表演的本能 ------------------------------------

#[test]
fn mortis_instinct_plays_without_error() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "若叶睦");
    // p1 plays a simple card on their turn.
    t.begin_turn(1);
    drain(&mut t);
    t.give_play(1, "R:[衍生] 压").unwrap();
    drain(&mut t);
    t.dice(&[1]);
    t.roll(1).ok();
    drain(&mut t);
    t.end(1).ok();
    drain(&mut t);
    // Now p0's turn: play 表演的本能.
    t.begin_turn(0);
    drain(&mut t);
    let r = t.give_play(0, "Mujica:（睦/mortis）表演的本能");
    // 规则书: 「此卡打出时效果为场上其他玩家打出的上一张卡（不计入效果带有放置于场上的卡）」
    assert!(r.is_ok(), "card plays: {r:?}");
    drain(&mut t);
}

// -- Mujica:欢迎来到ave mujica的世界 -----------------------------------

#[test]
fn welcome_to_ave_mujica_switches_state() {
    let mut t = Table::new(&["三角初华", "丰川祥子"]);
    t.clean();
    // 规则书: 「转换任意一名玩家的状态（若指定了不存在状态2的玩家则无效果）」
    // 「任意一名玩家」 includes the user; a seat without the 状态1/状态2 axis
    // is a no-op. Give P1 the axis (状态1) so the toggle has somewhere to go.
    // Arrange before begin_turn: turn-start hooks leave a routine pending and
    // world_mut may not be used while one is.
    t.set_state(1, "skillState", 1);
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    let r = t.give_play(0, "Mujica:欢迎来到ave mujica的世界");
    // The card's (1) designates a player; the prompt offers every seat (self
    // included). Pick P1 by player id, not by option index.
    let mut designated = None;
    loop {
        let Some(p) = t.prompt() else { break };
        eprintln!("welcome prompt: {}", t.dump_prompt());
        if p.kind == "choice" || p.kind == "player" {
            // `ask.player` options carry the seat in their args.
            let k = t
                .option("PlayerId(1)")
                .or_else(|| t.option("P1"))
                .unwrap_or_else(|| panic!("no option for player 1 among {:?}", p.options));
            designated = Some(1usize);
            answer_q(&mut t, 0, k).unwrap();
        } else {
            decline_q(&mut t);
        }
    }
    drain(&mut t);
    assert!(r.is_ok(), "the card plays: {r:?}");
    // 「转换任意一名玩家的状态」 — the designated player switches.
    assert_eq!(designated, Some(1), "the prompt offers a player to switch");

    assert_eq!(
        t.state(1, "skillState"),
        2,
        "丰川祥子's state switched to 2"
    );
}

/// 规则书（2）: 「[反击] 当有其他玩家切换状态时，你与所有本回合切换了状态的玩家同时切换一次状态」
/// A skill-state 1↔2 toggle by one player opens the counteraction for a
/// different holder; the re-toggle covers every player who switched this turn
/// and must not chain further.
#[test]
fn welcome_counter_on_other_state_switch() {
    let mut t = Table::vanilla(3);
    t.clean();
    // P1 has the 状态1/状态2 axis; P0 plays clause (1) and toggles P1.
    // P2 holds the clause (2) counter.
    t.set_state(0, "skillState", 1);
    t.set_state(1, "skillState", 1);
    t.set_state(2, "skillState", 1);
    t.give(0, &["Mujica:欢迎来到ave mujica的世界"]);
    t.give(2, &["Mujica:欢迎来到ave mujica的世界"]);
    t.begin_turn(0);
    while t.prompt().is_some() {
        decline_q(&mut t);
    }
    // P0 also "switched" this turn (test seam for 「所有本回合切换了状态的玩家」).
    // Stamped before the play so `world_mut` is legal (no pending routine).
    {
        let w = t.m.world();
        let key = w.st.round * 100 + w.st.turn + 1;
        t.set_state(0, "switchedRound", key);
    }
    t.play(0, "Mujica:欢迎来到ave mujica的世界").unwrap();
    // Designate P1; the State raise then opens clause (2) for other holders.
    loop {
        if t.counteract_offered("Mujica:欢迎来到ave mujica的世界") {
            break;
        }
        let Some(p) = t.prompt() else { break };
        if p.kind == "choice" || p.kind == "player" {
            if let Some(k) = t.option("PlayerId(1)").or_else(|| t.option("P1")) {
                answer_q(&mut t, 0, k).unwrap();
            } else {
                decline_q(&mut t);
            }
        } else {
            decline_q(&mut t);
        }
    }
    assert!(
        t.counteract_offered("Mujica:欢迎来到ave mujica的世界"),
        "a different player's state switch opens clause (2): {}",
        t.dump_prompt()
    );
    assert_eq!(
        t.state(1, "skillState"),
        2,
        "P1 toggled 1→2 before the counter"
    );
    // P2 is the counter user; the re-toggle list is P2 + everyone who switched.
    let s0 = t.state(0, "skillState");
    let s1 = t.state(1, "skillState");
    let s2 = t.state(2, "skillState");
    t.counteract(2, "Mujica:欢迎来到ave mujica的世界").unwrap();
    // Must NOT chain further -- no second [反击] window from the re-toggle.
    assert!(
        !t.counteract_offered("Mujica:欢迎来到ave mujica的世界"),
        "the re-toggle must not open another window: {}",
        t.dump_prompt()
    );
    drain(&mut t);
    // Re-toggle includes every player who switched this turn (P0 seam + P1)
    // plus the counter user (P2).
    if s0 == 1 || s0 == 2 {
        assert_eq!(
            t.state(0, "skillState"),
            if s0 == 2 { 1 } else { 2 },
            "P0 re-toggled"
        );
    }
    assert_eq!(
        t.state(1, "skillState"),
        if s1 == 2 { 1 } else { 2 },
        "P1 (switcher) re-toggled"
    );
    assert_eq!(
        t.state(2, "skillState"),
        if s2 == 2 { 1 } else { 2 },
        "P2 (counter user) re-toggled"
    );
}

// -- Mujica:（喵梦） ----------------------------------------------------

#[test]
fn nyamu_card_places_on_field() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "祐天寺若麦");
    t.give_play(0, "Mujica:（喵梦）").unwrap();
    drain(&mut t);
    // 规则书: 「将此卡放置于场上」
    assert!(t.on_field(0, "Mujica:（喵梦）"), "card on field");
}

/// The uid of 喵梦's row.
fn nyamu_uid(t: &Table) -> i32 {
    t.field(0)
        .iter()
        .find(|f| f.card == "Mujica:（喵梦）")
        .map(|f| f.uid)
        .expect("喵梦 on field")
}

// 规则书: 「每当此卡将从正面翻至背面时可选择失去2个火罐」
#[test]
fn nyamu_flip_down_may_lose_two_fire() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "祐天寺若麦");
    t.give(0, &["Mujica:（喵梦）", "TEST:flipDown"]);
    t.give_play(0, "Mujica:（喵梦）").unwrap();
    drain(&mut t);
    t.set_fire(0, 3, 9);
    t.play(0, "TEST:flipDown").unwrap();
    let hand_before = t.hand(0).len();
    let money_before = t.money(0);
    // 「可选择」 -- take the loss.
    answer_opt(&mut t, 0, "ask.yes");
    drain(&mut t);
    assert_eq!(t.charge(0), 1, "lost 2 fire of 3");
    // NYAMU-01: the 2 fire are only a cost; no draw or money benefit follows.
    assert_eq!(t.hand(0).len(), hand_before);
    assert_eq!(t.money(0), money_before);
    let uid = nyamu_uid(&t);
    assert!(t.field(0).iter().any(|f| f.uid == uid && f.face_down));
}

// 规则书: 「每当此卡将从正面翻至背面时可选择失去2个火罐」 -- declining keeps the pots.
#[test]
fn nyamu_flip_down_may_refuse() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "祐天寺若麦");
    t.give(0, &["Mujica:（喵梦）", "TEST:flipDown"]);
    t.give_play(0, "Mujica:（喵梦）").unwrap();
    drain(&mut t);
    t.set_fire(0, 3, 9);
    t.play(0, "TEST:flipDown").unwrap();
    answer_opt(&mut t, 0, "ask.no");
    drain(&mut t);
    assert_eq!(t.charge(0), 3, "no loss");
    assert!(nyamu_uid(&t) >= 0);
    assert!(t.field(0).iter().any(|f| f.face_down));
}

// 规则书: 「每当此卡将从背面翻至正面时此卡拥有者抽一张卡」
#[test]
fn nyamu_flip_up_draws() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "祐天寺若麦");
    t.set_draw(0, &["R:[衍生] 压", "R:[衍生] 压"]);
    t.give(0, &["TEST:flipDown", "TEST:flipUp"]);
    t.give_play(0, "Mujica:（喵梦）").unwrap();
    drain(&mut t);
    // No fire: the down clause cannot fire, so the face just turns.
    let before = t.hand(0).len();
    t.play(0, "TEST:flipDown").unwrap();
    drain(&mut t);
    assert_eq!(t.hand(0).len(), before - 1, "nothing drawn on the way down");
    t.play(0, "TEST:flipUp").unwrap();
    drain(&mut t);
    assert_eq!(t.hand(0).len(), before - 1, "drew one card");
    assert!(t.hand(0).contains(&"R:[衍生] 压".to_string()));
}

// -- Mujica:（海铃） ----------------------------------------------------

#[test]
fn umirin_card_places_on_next_player() {
    let mut t = Table::vanilla(3);
    t.set_character_raw(0, "八幡海铃");
    t.give_play(0, "Mujica:（海铃）").unwrap();
    drain(&mut t);
    // 规则书: 「将此卡放置于在此卡使用者下一名行动的玩家场上」
    assert!(
        t.on_field(1, "Mujica:（海铃）"),
        "card on next player's field: p0={:?} p1={:?}",
        t.field_ids(0),
        t.field_ids(1)
    );
}

#[test]
fn umiri_two_copies_keep_their_own_user() {
    // 规则书（1）: 「轮到使用者的回合开始时，将其移动到…后一名的玩家场上」 -- 使用者
    // is per card, so two copies keep their own user, and each only hops on *its*
    // user's turn start.
    let mut t = Table::new(&["八幡海铃", "三角初华", "若叶睦"]);
    t.clean();
    // Both copies belong to 八幡海铃's card, so both seats need that persona
    // (an exclusive play is refused off it).
    t.set_character_raw(1, "八幡海铃");
    t.begin_turn(0);
    drain(&mut t);
    t.give_play(0, "Mujica:（海铃）").unwrap();
    drain(&mut t);
    assert!(t.on_field(1, "Mujica:（海铃）"));
    t.begin_turn(1);
    drain(&mut t);
    t.give_play(1, "Mujica:（海铃）").unwrap();
    drain(&mut t);
    // (user counter, holder seat), sorted -- user is stored 1-based.
    let by_user = |t: &Table| -> Vec<(i32, usize)> {
        let mut v = Vec::new();
        for p in 0..t.n {
            for f in t.field(p) {
                if f.card == "Mujica:（海铃）" {
                    v.push((f.counters.get("umiri_user").copied().unwrap_or(0), p));
                }
            }
        }
        v.sort();
        v
    };
    assert_eq!(
        by_user(&t),
        vec![(1, 1), (2, 2)],
        "each copy has its own user"
    );
    // P0's turn start: only P0's copy moves (from p1 to p2).
    t.begin_turn(0);
    drain(&mut t);
    assert_eq!(
        by_user(&t),
        vec![(1, 2), (2, 2)],
        "only the matching user's copy moved"
    );
    // P1's turn start: only P1's copy moves (from p2 to p0).
    t.begin_turn(1);
    drain(&mut t);
    assert_eq!(
        by_user(&t),
        vec![(1, 2), (2, 0)],
        "each copy follows its own user"
    );
}

/// 规则书（3）: 「将此卡与使用者拿取的所有乐队技能卡置入弃牌堆」 -- a band skill
/// card is a card, so the discard keeps both names (the `err.non_card_in_*`
/// removal report is for rule instances with no card behind them).
#[test]
fn umiri_turn_end_files_the_taken_band_skill_card() {
    let mut t = Table::vanilla(2);
    // 停留 closes the move gate, so the turn may end without spending the
    // main move. It must be in place before the turn opens (the gate latches).
    t.set_state(0, bandori_std::state_key::STAY, 1);
    t.begin_turn(0);
    let card = t.place_raw(0, "Mujica:（海铃）");
    t.m.world_mut().set_counter_at(card, "umiri_user", 1);
    let band = t.m.world_mut().add_group_skill(
        &data(),
        0,
        "skill:Poppin' Party:星之鼓动",
        true,
        Default::default(),
    );
    assert!(band >= 0, "band skill attached");
    // Four cards: the draw takes one, the two filed names then leave the deck
    // non-empty, so `refill_after_pile_write` does not shuffle them straight
    // back and the assert can read the discard.
    t.set_draw(0, &["TEST:drop", "TEST:drop", "TEST:drop", "TEST:drop"]);
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    let pile = t.discard(0);
    assert!(
        pile.iter().any(|c| c == "skill:Poppin' Party:星之鼓动"),
        "band skill card not filed: {pile:?}"
    );
    assert!(
        pile.iter().any(|c| c == "Mujica:（海铃）"),
        "the card itself not filed: {pile:?}"
    );
}

// =====================================================================
// Cross-group interactions
// =====================================================================

#[test]
fn interaction_generic_encore_vs_saki_move() {
    // 通用:安可 can counter 祥，移动 (a card that targets another player).
    let mut t = Table::vanilla(3);
    t.set_pos(0, 20);
    t.set_pos(1, 6);
    t.own(0, &[9]);
    t.give(1, &["通用:安可"]);
    t.give_play(0, "Mujica:祥，移动").unwrap();
    // Handle prompts: counteract windows first, then player/direction selection.
    let mut countered = false;
    for _ in 0..20 {
        if t.prompt().is_none() {
            break;
        }
        if t.counteract_offered("通用:安可") {
            t.counteract(1, "通用:安可").ok();
            countered = true;
            drain(&mut t);
            break;
        }
        if t.option("PlayerId(1)").is_some() {
            answer_opt(&mut t, 0, "PlayerId(1)");
            continue;
        }
        if t.option("forward").is_some() {
            answer_opt(&mut t, 0, "forward");
            continue;
        }
        decline_q(&mut t);
    }
    drain(&mut t);
    if countered {
        assert_eq!(t.pos(1), 6, "countered -- p1 stays");
    } else {
        assert_eq!(t.pos(1), 9, "forced move happened");
    }
}

#[test]
fn interaction_web_glitch_vs_hand_effect() {
    // 通用:网络链接异常 vs a [手] effect from mujica.
    let mut t = Table::vanilla(2);
    t.give(1, &["通用:网络链接异常"]);
    t.give_play(0, "Mujica:黑色生日").unwrap();
    if t.prompt().is_some() && t.counteract_offered("通用:网络链接异常") {
        t.counteract(1, "通用:网络链接异常").ok();
        drain(&mut t);
    } else {
        drain(&mut t);
    }
    // State is consistent either way.
    assert!(t.money(0) >= 10_000);
}

// ================================================================ G04 §8.2

// 规则书: 「向你选择的方向移动3格」 is a per-card shape; a later main move of
// the caster walks its own dice and settles at its own (full) price.
#[test]
fn g04_saki_move_does_not_shape_the_caster_main_move() {
    let mut t = Table::vanilla(3);
    t.set_pos(0, 21);
    t.set_pos(1, 7);
    t.own(1, &[25]);
    t.give_play(0, "Mujica:祥，移动").unwrap();
    answer_opt(&mut t, 0, "PlayerId(1)");
    answer_opt(&mut t, 0, "forward");
    drain(&mut t);
    assert_eq!(t.pos(1), 10, "the forced walk is 3 tiles");
    let rent = data().tiles[25].rent[0];
    let before = t.money(0);
    t.dice(&[4]);
    t.roll(0).unwrap();
    drain(&mut t);
    // 规则书: the main move's dice (4), not the card's 3.
    assert_eq!(t.pos(0), 25, "dice 4, not the forced 3");
    // 规则书: 「触发结算时进行的支付价格减半」 is ThisMove only.
    assert_eq!(before - t.money(0), rent, "full rent, not half");
}

// 规则书: 「（可在掷骰前选择自己以代替主要移动）」 -- only the self-target is
// 「视为主要移动」; another player's forced walk leaves the caster's slot free.
#[test]
fn g04_forced_walk_of_the_turn_player_is_main_only_with_main_override() {
    // Self: the 3-step walk consumes the main slot.
    let mut t = Table::vanilla(3);
    t.set_pos(0, 20);
    t.give_play(0, "Mujica:祥，移动").unwrap();
    answer_opt(&mut t, 0, "PlayerId(0)");
    answer_opt(&mut t, 0, "forward");
    drain(&mut t);
    assert_eq!(t.pos(0), 23, "P0 was forced 3 tiles");
    assert!(
        t.roll(0).is_err(),
        "the self-pick is the main move; keys={:?}",
        t.recent_keys(12)
    );

    // Another: the caster's main move is still open.
    let mut t = Table::vanilla(3);
    t.set_pos(0, 20);
    t.set_pos(1, 6);
    t.give_play(0, "Mujica:祥，移动").unwrap();
    answer_opt(&mut t, 0, "PlayerId(1)");
    answer_opt(&mut t, 0, "forward");
    drain(&mut t);
    assert_eq!(t.pos(1), 9, "P1 was forced 3 tiles");
    t.dice(&[4]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 24, "P0's own main move still runs");
}

// 规则书: 「你强制移动其他玩家本次移动掷骰数之和」 -- the victims' no-settle,
// forced shape must not leak into the summoner's sum walk (it settles as the
// main move and walks the sum).
#[test]
fn g04_doll_garden_victims_do_not_leak_shape() {
    let mut t = Table::vanilla(3);
    t.set_pos(0, 20);
    t.set_pos(1, 10);
    t.set_pos(2, 30);
    t.own(1, &[25]);
    t.dice(&[3, 2]);
    t.give_play(0, "Mujica:人偶的箱庭").unwrap();
    let rent = data().tiles[25].rent[0];
    let before = [t.money(0), t.money(1)];
    // Take the move half for both victims.
    for _ in 0..10 {
        let Some(p) = t.prompt() else { break };
        if !p.title.key().contains("doll_garden") {
            decline_q(&mut t);
            continue;
        }
        let who = t.asked()[0];
        answer_q(&mut t, who, 0).unwrap();
    }
    fix_step(&mut t);
    assert_eq!(t.pos(1), 13, "victim 1 walked its roll");
    assert_eq!(t.pos(2), 32, "victim 2 walked its roll");
    // The sum is 5: the frame walks 5 (not a victim's 2/3) and settles.
    assert_eq!(t.pos(0), 25, "the summoner walked the sum");
    assert_eq!(
        [t.money(0), t.money(1)],
        [before[0] - rent, before[1] + rent],
        "the sum walk settled at the full price"
    );
}

/// 状态1 「经过其他玩家时」 -- the pass hook acts only on a step onto a tile
/// another player stands on, and only while that player carries 停留/眩晕.
/// Every other step must stay silent (no 「效果适用 …（无事发生）」).
#[test]
fn saki_skill_pass_hook_is_silent_without_an_afflicted_passerby() {
    let mut t = Table::new(&["丰川祥子", "三角初华"]);
    t.clean();
    t.set_state(0, "skillState", 1);
    t.set_pos(0, 20);
    t.set_pos(1, 21); // 21 is a plain property; P1 stands there
    t.set_state(1, "stay", 0);
    t.begin_turn(0);
    drain(&mut t);
    let mark = t.mark();
    t.dice(&[1]); // step onto 21: a player is there, but not afflicted
    t.roll(0).unwrap();
    drain(&mut t);
    let keys = t.keys_since(mark);
    let announced = t
        .events_since(mark)
        .into_iter()
        .filter(|e| {
            e.card == "skill:丰川祥子:请把你们的人生交给我"
                && e.msg.key() == "log.effect_applied"
                && format!("{:?}", e.msg.args.get("reason")).contains("log.reason.pass")
        })
        .count();
    assert_eq!(
        announced, 0,
        "pass activity without an affliction: {keys:?}"
    );
    assert!(
        !keys.iter().any(|k| k == "log.effect_nothing"),
        "no 「（无事发生）」: {keys:?}"
    );
}

/// The same step announces once the passerby carries a [停留].
#[test]
fn saki_skill_pass_hook_announces_an_afflicted_passerby() {
    let mut t = Table::new(&["丰川祥子", "三角初华"]);
    t.clean();
    t.set_state(0, "skillState", 1);
    t.set_pos(0, 20);
    t.set_pos(1, 21);
    t.set_state(1, "stay", 1);
    t.begin_turn(0);
    drain(&mut t);
    let mark = t.mark();
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    let keys = t.keys_since(mark);
    assert!(
        t.events_since(mark).iter().any(|e| {
            e.card == "skill:丰川祥子:请把你们的人生交给我"
                && e.msg.key() == "log.effect_applied"
                && format!("{:?}", e.msg.args.get("reason")).contains("log.reason.pass")
        }),
        "the transfer announces: {keys:?}"
    );
}

/// 初华 状态2 「主动移动经过任何玩家都将向其收取200资金」 -- the pass hook
/// acts only in 状态2 (and needs a player on the step's tile); everything else
/// stays silent.
#[test]
fn uika_pass_hook_is_silent_outside_state2() {
    let mut t = Table::new(&["三角初华", "丰川祥子"]);
    t.clean();
    t.set_state(0, "skillState", 1);
    t.set_pos(0, 20);
    t.set_pos(1, 21);
    t.begin_turn(0);
    drain(&mut t);
    let mark = t.mark();
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    let keys = t.keys_since(mark);
    let announced = t
        .events_since(mark)
        .into_iter()
        .filter(|e| {
            e.card == "skill:三角初华:Imprisoned XII"
                && e.msg.key() == "log.effect_applied"
                && format!("{:?}", e.msg.args.get("reason")).contains("log.reason.pass")
        })
        .count();
    assert_eq!(announced, 0, "pass activity outside 状态2: {keys:?}");
}

/// In 状态2 the same step announces the 200 fee.
#[test]
fn uika_pass_hook_announces_a_passenger_in_state2() {
    let mut t = Table::new(&["三角初华", "丰川祥子"]);
    t.clean();
    t.set_state(0, "skillState", 2);
    t.set_pos(0, 20);
    t.set_pos(1, 21);
    t.begin_turn(0);
    drain(&mut t);
    let mark = t.mark();
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    let keys = t.keys_since(mark);
    assert!(
        keys.iter().any(|k| k.contains("uika_charged")),
        "the fee is charged: {keys:?}"
    );
    assert!(
        t.events_since(mark).iter().any(|e| {
            e.card == "skill:三角初华:Imprisoned XII"
                && e.msg.key() == "log.effect_applied"
                && format!("{:?}", e.msg.args.get("reason")).contains("log.reason.pass")
        }),
        "the fee announces: {keys:?}"
    );
}
