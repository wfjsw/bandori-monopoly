//! Black-box rulebook tests for Roselia.
//! Spec: `target/scratch/rb/roselia.md` (live Google Sheet extract).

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
use game_core::state::stage;

// ---------------------------------------------------------------- helpers

/// Tick until the engine rests (same shape as `mygo::rest`) -- a paused run
/// needs the queue driven, not just prompts declined.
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
    panic!("rest: stuck at {:?}", t.m.state().step);
}

/// Answer every open prompt with its default (decline / skip).
fn drain(t: &mut Table) {
    for _ in 0..32 {
        if t.prompt().is_none() {
            return;
        }
        t.decline();
    }
    panic!("drain: prompts never stopped: {}", t.dump_prompt());
}

/// Answer prompts, preferring options whose dump mentions `needle`.
fn drain_taking(t: &mut Table, needle: &str) {
    for _ in 0..32 {
        if t.prompt().is_none() {
            return;
        }
        if let Some(k) = t.option(needle) {
            let who = t.asked()[0];
            let _ = t.answer(who, k);
        } else {
            t.decline();
        }
    }
}

fn r2() -> Table {
    let mut t = Table::new(&["凑友希那", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t
}

fn vanilla2() -> Table {
    Table::vanilla(2)
}

/// Land on an unowned deed and buy it via the settle prompt.
fn land_and_buy(t: &mut Table, who: usize, tile: usize) {
    t.set_pos(who, (tile + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(who).unwrap();
    // G-SETTLE-06/07: the settle of an unowned buyable IS the optional buy.
    t.buy(who).expect("buy the unowned deed");
    drain(t);
}

/// Roll the main move (1 step) so the turn may end.
fn roll_then_end(t: &mut Table, who: usize) {
    t.dice(&[1]);
    let _ = t.roll(who);
    drain(t);
    t.end(who).unwrap();
    drain(t);
}

// ================================================================ cards

// ----- R:（ykn）louder

#[test]
fn louder_is_consumed_and_exclusive_to_yukina() {
    // 规则书: 「每次打出此卡时使ring的价格基础乘数+5」 (exclusive to 凑友希那)
    let mut t = Table::new(&["凑友希那", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.give(0, &["R:（ykn）louder"]);
    t.play(0, "R:（ykn）louder").unwrap();
    drain(&mut t);
    assert!(
        t.discard(0).contains(&"R:（ykn）louder".to_string()) || t.on_field(0, "R:（ykn）louder")
    );
}

#[test]
fn louder_is_refused_for_a_non_owner() {
    // 规则书: exclusive to 凑友希那
    let mut t = Table::new(&["户山香澄", "美竹兰"]);
    t.begin_turn(0);
    drain(&mut t);
    t.give(0, &["R:（ykn）louder"]);
    let r = t.play(0, "R:（ykn）louder");
    assert!(r.is_err(), "non-owner should be refused: {r:?}");
}

// ----- R:曲奇时间

#[test]
fn cookie_time_reshuffles_the_discard_and_pays_500_each() {
    // 规则书: 「将自己弃牌堆的卡全部返回抽牌堆并洗切，获得500*X资金，X为返回卡的总数。」
    let mut t = vanilla2();
    t.set_hand(0, &["R:Sprechchor", "R:[衍生] 压"]);
    let hand = t.hand(0);
    t.set_draw(0, &["R:向着顶点"]);
    t.set_discard(0, &["R:NFO", "R:轨迹", "R:Fire bird"]);
    t.give_play(0, "R:曲奇时间").unwrap();
    drain(&mut t);
    assert_eq!(
        t.money(0),
        10_000 + 3 * 500,
        "events: {:?}",
        t.recent_keys(8)
    );
    assert_eq!(t.hand(0), hand, "other hand cards must not be shuffled");
    let mut draw = t.draw_pile(0);
    draw.sort();
    let mut expected = vec!["R:向着顶点", "R:NFO", "R:轨迹", "R:Fire bird"];
    expected.sort();
    assert_eq!(draw, expected);
    assert_eq!(
        t.discard(0),
        vec!["R:曲奇时间"],
        "discard this card after reshuffling"
    );
}

#[test]
fn cookie_time_only_returns_copies_already_in_the_discard() {
    let mut t = vanilla2();
    t.set_hand(0, &["R:曲奇时间", "R:曲奇时间", "R:[衍生] 压"]);
    t.set_draw(0, &[]);
    t.set_discard(0, &["R:曲奇时间", "R:NFO"]);
    t.play(0, "R:曲奇时间").unwrap();
    drain(&mut t);

    assert_eq!(t.money(0), 10_000 + 2 * 500);
    assert_eq!(t.hand(0), vec!["R:曲奇时间", "R:[衍生] 压"]);
    let mut draw = t.draw_pile(0);
    draw.sort();
    assert_eq!(draw, vec!["R:NFO", "R:曲奇时间"]);
    assert_eq!(t.discard(0), vec!["R:曲奇时间"]);
}

#[test]
fn cookie_time_refuses_with_an_empty_discard() {
    // 规则书: 「将自己弃牌堆的卡全部返回抽牌堆…获得500*X资金」 -- nothing to return.
    let mut t = vanilla2();
    t.set_discard(0, &[]);
    t.give(0, &["R:曲奇时间"]);
    let hand = t.hand(0);
    let r = t.play(0, "R:曲奇时间");
    // observed: the card refuses (`cookie_time_no_discard`) rather than paying 0
    assert!(r.is_err(), "expected a refusal, got {r:?}");
    assert_eq!(t.hand(0), hand);
    assert_eq!(t.money(0), 10_000);
    assert!(t.discard(0).is_empty());
}

// ----- R:Fire bird

#[test]
fn fire_bird_costs_1600_and_gains_chosen_crystals() {
    // 规则书: 「支付1600资金将此卡放置在自己场地上并为其添加X（自选）个奇迹水晶」
    let mut t = vanilla2();
    t.give(0, &["R:Fire bird"]);
    t.play(0, "R:Fire bird").unwrap();
    // crystal-count prompt
    let p = t.expect_prompt();
    eprintln!("fire_bird prompt: {}", t.dump_prompt());
    // pick X = 2 (whatever index that is -- options are the legal counts)
    let _ = t.answer_one(2);
    drain(&mut t);
    assert!(t.on_field(0, "R:Fire bird"), "{:?}", t.field_ids(0));
    let n = t.crystals(0, "R:Fire bird").unwrap();
    assert!(n >= 1, "crystals {n}, prompt was {}", p.options.len());
    assert_eq!(t.money(0), 10_000 - 1_600);
}

#[test]
fn fire_bird_turn_end_burns_400_and_a_crystal() {
    // 规则书: 「每回合结束时失去400资金并移除1个奇迹水晶…奇迹水晶耗尽时将此卡放入弃牌堆」
    let mut t = vanilla2();
    t.place_raw(0, "R:Fire bird");
    {
        let w = t.m.world_mut();
        for f in w.st.players[0].field.iter_mut() {
            if f.card == "R:Fire bird" {
                f.counters.insert("crystals".into(), 1);
            }
        }
    }
    roll_then_end(&mut t, 0);
    assert_eq!(t.money(0), 10_000 - 400, "events: {:?}", t.recent_keys(8));
    assert!(
        !t.on_field(0, "R:Fire bird"),
        "crystals exhausted -> discard"
    );
    assert!(
        t.draw_pile(0).contains(&"R:Fire bird".to_string()),
        "empty draw refills immediately: hand={:?}, draw={:?}, discard={:?}",
        t.hand(0),
        t.draw_pile(0),
        t.discard(0)
    );
    assert!(t.discard(0).is_empty());
}

#[test]
fn fire_bird_burns_on_turn_end() {
    // 规则书: 「每回合结束时失去400资金并移除1个奇迹水晶」 (one tick per turn
    // end: 400 and one crystal, as the -400 exact test above pins).
    let mut t = vanilla2();
    t.place_raw(0, "R:Fire bird");
    {
        let w = t.m.world_mut();
        for f in w.st.players[0].field.iter_mut() {
            if f.card == "R:Fire bird" {
                f.counters.insert("crystals".into(), 5);
            }
        }
    }
    let before = t.money(0);
    let cry_before = t.crystals(0, "R:Fire bird").unwrap();
    roll_then_end(&mut t, 0);
    assert!(t.money(0) < before, "burned some money");
    assert!(t.crystals(0, "R:Fire bird").unwrap() < cry_before);
    assert!(t.on_field(0, "R:Fire bird"), "still has crystals");
}

// ----- R:NFO

#[test]
fn nfo_rolls_1d6_and_stays_at_turn_end() {
    // 规则书: 「投掷1d6并在回合结束后获得一层[停留]。若投掷结果为1，获得1500资金」
    let mut t = vanilla2();
    t.dice(&[1]);
    t.give_play(0, "R:NFO").unwrap();
    drain(&mut t);
    assert_eq!(t.money(0), 10_000 + 1_500, "events: {:?}", t.recent_keys(8));
    roll_then_end(&mut t, 0);
    assert_eq!(t.state(0, "stay"), 1, "1 layer of [停留]");
}

#[test]
fn nfo_three_places_the_card_for_a_later_discount() {
    // 规则书: 「若投掷结果为3，将此卡置于场上，你下次付款时自动减免1000资金的消耗并将此卡置入弃牌堆」
    let mut t = vanilla2();
    t.dice(&[3]);
    t.give_play(0, "R:NFO").unwrap();
    drain(&mut t);
    assert!(t.on_field(0, "R:NFO"), "{:?}", t.field_ids(0));
    let blue = tile("江户川公园");
    t.set_owner(blue, Some(1));
    t.set_pos(0, (blue + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.money(0), 10_000, "events: {:?}", t.recent_keys(10));
    assert!(!t.on_field(0, "R:NFO"), "moved to discard");
}

#[test]
fn nfo_six_grants_the_1500_from_result_one() {
    // 规则书: 「若投掷结果为6，依次获得结果1-5的全部效果。」 (result 1 is +1500)
    let mut t = vanilla2();
    t.dice(&[6, 1]);
    t.give_play(0, "R:NFO").unwrap();
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("ask.card") || t.expect_prompt().kind == "card" {
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    assert!(
        t.money(0) >= 10_000 + 1_500,
        "money {} events {:?}",
        t.money(0),
        t.recent_keys(15)
    );
}

// ----- R:向着顶点

#[test]
fn toward_the_top_moves_to_the_next_purchasable_livehouse() {
    // 规则书 (sheet 2026-10-06 新卡组卡 E4): 「移动到下一个可被购买的livehouse格子，
    // 视为你的主要移动。」
    let mut t = vanilla2();
    t.set_pos(0, tile("RiNG 1") + 1);
    t.give_play(0, "R:向着顶点").unwrap();
    drain(&mut t);
    let ring2 = tile("RiNG 2");
    assert_eq!(t.pos(0), ring2, "events: {:?}", t.recent_keys(8));
}

#[test]
fn toward_the_top_counts_as_the_main_move() {
    // Sheet 2026-10-06 新卡组卡 E4 adds 「视为你的主要移动」 -- after the card
    // the turn's main move is spent and a roll must not also move.
    let mut t = vanilla2();
    t.set_pos(0, tile("RiNG 1") + 1);
    t.give_play(0, "R:向着顶点").unwrap();
    drain(&mut t);
    let ring2 = tile("RiNG 2");
    assert_eq!(t.pos(0), ring2);
    // The main move is consumed: a roll either fails or does not move.
    t.dice(&[5]);
    let r = t.roll(0);
    drain(&mut t);
    if let Ok(()) = r {
        assert_eq!(
            t.pos(0),
            ring2,
            "a roll after 「视为你的主要移动」 must not also move: {:?}",
            t.recent_keys(10)
        );
    }
}

// ----- R:蓝玫瑰的骄傲

#[test]
fn blue_rose_pride_pays_20pct_when_livehouses_dominate() {
    // 规则书: 「（1）若你拥有的Livehouse格子多于或等于你拥有的其他格子，获得相当于这些Livehouse格子地契价值20%的资金」
    let mut t = vanilla2();
    let r1 = tile("RiNG 1");
    t.own(0, &[r1]); // 1 livehouse, 0 others -> >=
    t.give_play(0, "R:蓝玫瑰的骄傲").unwrap();
    drain(&mut t);
    // RiNG 1 price 1000 -> 20% = 200
    assert_eq!(t.money(0), 10_000 + 200, "events: {:?}", t.recent_keys(8));
}

#[test]
fn blue_rose_pride_teleports_to_the_next_unbought_livehouse() {
    // 规则书: 「（2）若严格少于，则传送至下一个未被购买的Livehouse格子」
    let mut t = vanilla2();
    let blue = tile("江户川公园");
    let green = tile("花咲川女子学院");
    t.own(0, &[blue, green]); // 2 others, 0 livehouses -> strictly fewer
    t.set_pos(0, 0);
    t.give_play(0, "R:蓝玫瑰的骄傲").unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), tile("RiNG 1"), "events: {:?}", t.recent_keys(8));
}

// ----- R:Sprechchor

#[test]
fn sprechchor_pays_1000_plus_120_per_die_face() {
    // 规则书: 「在Livehouse地块开始回合时，可打出此卡并投掷1d20，获得1000+X*120的资金，X为本次掷骰出目」
    let mut t = vanilla2();
    t.set_pos(0, tile("RiNG 1"));
    t.begin_turn(0);
    drain(&mut t);
    t.dice(&[10]);
    t.give_play(0, "R:Sprechchor").unwrap();
    drain(&mut t);
    assert_eq!(
        t.money(0),
        10_000 + 1_000 + 10 * 120,
        "events: {:?}",
        t.recent_keys(8)
    );
}

// ----- R:live前的准备

#[test]
fn live_prep_stops_at_the_edogawa_store_when_passing() {
    // 规则书: 「[反击] 经过江户川乐器店时可打出此卡，使自己在江户川乐器店强制停下并触发结算」
    let mut t = vanilla2();
    t.give(0, &["R:live前的准备"]);
    let store = tile("江户川乐器店");
    t.set_pos(0, (store + 60 - 3) % 60);
    t.dice(&[5]); // path crosses the store
    t.roll(0).unwrap();
    if t.counteract_offered("R:live前的准备") {
        t.counteract(0, "R:live前的准备").unwrap();
        drain(&mut t);
        assert_eq!(t.pos(0), store, "force-stopped on the store");
    } else {
        drain(&mut t);
        panic!("live前的准备 window not offered: {}", t.dump_prompt());
    }
}

// ----- R:选择自己的舞台

#[test]
fn choose_your_stage_answers_an_abnormal_move() {
    // 规则书: 「[反击] 受到[除外]以外的异常移动效果影响时可打出此卡，选择自己的本次移动…是否触发结算」
    let mut t = vanilla2();
    t.give(0, &["R:选择自己的舞台"]);
    t.give(0, &["PP:[衍生]重叠的声音"]);
    t.play(0, "PP:[衍生]重叠的声音").unwrap();
    if t.counteract_offered("R:选择自己的舞台") {
        t.counteract(0, "R:选择自己的舞台").unwrap();
        drain(&mut t);
    } else {
        drain(&mut t);
        panic!("选择自己的舞台 window not offered: {}", t.dump_prompt());
    }
}

// ----- R:[衍生] 压

#[test]
fn derived_press_pays_1000() {
    // 规则书: 「[手]：获得1000资金。」
    let mut t = vanilla2();
    t.give_play(0, "R:[衍生] 压").unwrap();
    drain(&mut t);
    assert_eq!(t.money(0), 11_000);
}

// ----- R:[衍生] 觉悟

#[test]
fn derived_resolve_removes_itself_and_pays_on_removal() {
    // 规则书: 「[特]：此卡[移除]时获得1000资金。[手]：[移除]此卡。」
    let mut t = vanilla2();
    t.give_play(0, "R:[衍生] 觉悟").unwrap();
    drain(&mut t);
    assert!(
        !t.recent_keys(10).iter().any(|k| k.is_empty()),
        "no empty 效果适用 header"
    );
    assert_eq!(t.money(0), 11_000, "events: {:?}", t.recent_keys(8));
    assert!(!t.hand(0).contains(&"R:[衍生] 觉悟".to_string()));
    assert!(
        !t.discard(0).contains(&"R:[衍生] 觉悟".to_string()),
        "[移除]ed"
    );
}

// ----- R:（燐子）Ringing Bloom

#[test]
fn ringing_bloom_places_itself() {
    // 规则书: 「（1）将此卡放置于自身场上」
    let mut t = Table::new(&["白金燐子", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.give(0, &["R:（燐子）Ringing Bloom"]);
    t.play(0, "R:（燐子）Ringing Bloom").unwrap();
    drain(&mut t);
    assert!(
        t.on_field(0, "R:（燐子）Ringing Bloom"),
        "{:?}",
        t.field_ids(0)
    );
}

// ----- R:（亚子）黑暗大魔姬亚子

#[test]
fn ako_exclusive_stuns_you_to_dodge_a_payment() {
    // 规则书: 「（1）[反击] 当你即将向其他玩家支付资金时可打出此卡，使自己获得一层[眩晕]。」
    let mut t = Table::new(&["宇田川亚子", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.give(0, &["R:（亚子）黑暗大魔姬亚子"]);
    let blue = tile("江户川公园");
    t.set_owner(blue, Some(1));
    t.set_pos(0, (blue + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(0).unwrap();
    assert!(
        t.counteract_offered("R:（亚子）黑暗大魔姬亚子"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(0, "R:（亚子）黑暗大魔姬亚子").unwrap();
    drain(&mut t);
    assert!(
        t.state(0, "stun") + t.state(0, "stunStart") >= 1,
        "gained [眩晕]"
    );
}

// ================================================================ character skills

#[test]
fn yukina_skill_1_starts_on_ring4_and_owns_it() {
    // 规则书: 「（1）初始获得“RiNG 4”格子，从“RiNG 4”格子开始游戏」
    let t = Table::new(&["凑友希那", "户山香澄"]);
    let r4 = tile("RiNG 4");
    assert_eq!(t.pos(0), r4, "starts on RiNG 4");
    assert_eq!(t.owner(r4), Some(0), "owns RiNG 4");
}

#[test]
fn yukina_skill_1_first_circle_pass_gives_no_reward() {
    // 规则书: 「首次经过CiRCLE不获得经过奖励」
    let mut t = Table::new(&["凑友希那", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 58);
    t.dice(&[3]);
    t.roll(0).unwrap();
    // G-SETTLE-06/07: landing on the unowned deed past CiRCLE opens a buy
    // prompt; that is not the CiRCLE reward. Decline it and check no payout.
    drain(&mut t);
    assert_eq!(t.money(0), 10_000);
}

#[test]
fn yukina_skill_3_gains_a_fire_pot_on_a_ring() {
    // 规则书: 「（3）移动终点为任意“RiNG”时，获得一个火罐（上限1）。」
    let mut t = Table::new(&["凑友希那", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    let r2 = tile("RiNG 2");
    t.set_pos(0, (r2 + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), r2);
    assert_eq!(t.charge(0), 1, "1 fire pot, cap 1");
}

#[test]
fn yukina_skill_3_loses_fire_pots_off_a_ring() {
    // 规则书: 「任何时刻当你不位于RiNG时，失去所有的火罐。」
    let mut t = Table::new(&["凑友希那", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.set_fire(0, 1, 1);
    let blue = tile("江户川公园");
    t.set_pos(0, (blue + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), blue);
    assert_eq!(t.charge(0), 0, "fire pots dropped off a Ring");
}

#[test]
fn rinko_skill_1_gains_three_fire_pots_passing_circle() {
    // 规则书: 「（1）每次[经过]CiRCLE时获得三个[火罐]（初始3，上限3）」
    let mut t = Table::new(&["白金燐子", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.set_fire(0, 0, 3);
    t.set_pos(0, 58);
    t.dice(&[3]); // pass CiRCLE
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.charge(0), 3, "gained 3, cap 3");
}

#[test]
fn rinko_skill_2_fixes_the_move_roll_to_x_times_six() {
    // 规则书: 「你可以在移动掷骰前消耗X个火罐，使这回合移动掷骰的结果固定为X*6。」
    // （2） is a press (「此技能可以正常使用」) with a timing window 「移动掷骰前」,
    // not an auto-prompt: press the skill, then roll.
    let mut t = Table::new(&["白金燐子", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.set_fire(0, 2, 3);
    t.set_pos(0, 0);
    t.dice(&[3]);
    let skill = t.skill_id(0, "1cm");
    t.skill(0, &skill).unwrap();
    // the X prompt (ask_number 1..=2) -- option 1 is X = 2
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("rinko") {
            let _ = t.answer_one(1);
        } else {
            t.decline();
        }
    }
    // The press runs the move itself now (no separate roll).
    drain(&mut t);
    assert_eq!(t.pos(0), 12, "2 * 6 = 12, events {:?}", t.recent_keys(10));
    assert_eq!(t.charge(0), 0, "2 pots spent");
}

#[test]
fn rinko_skill_2_prompt_is_offered_before_the_move_roll() {
    // 规则书: 「你可以在移动掷骰前消耗X个火罐」 -- the press is available
    // before the roll. `can_use` gates on holding ≥1 pot; pressing it opens
    // the X prompt (i18n key `rinko_*`) while the roll has not happened.
    let mut t = Table::new(&["白金燐子", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.set_fire(0, 3, 3);
    t.set_pos(0, 0);
    t.dice(&[1]);
    let skill = t.skill_id(0, "1cm");
    let mk = t.mark();
    t.skill(0, &skill).unwrap();
    let keys = t.keys_since(mk);
    let mut saw = false;
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("rinko") {
            saw = true;
        }
        t.decline();
    }
    assert!(saw, "no pre-roll pot prompt; keys {keys:?}");
}

#[test]
fn sayo_skill_1_gains_fire_pots_passing_circle() {
    // 规则书: 「（1）每次[经过]CiRCLE时获得2个[火罐]…（初始10，上限10）」
    let mut t = Table::new(&["冰川纱夜", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.set_fire(0, 0, 10);
    t.set_pos(0, 58);
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.charge(0), 2);
}

#[test]
fn lisa_skill_1_gains_a_fire_pot_passing_circle() {
    // 规则书: 「（1）每次[经过]CiRCLE时获得1个[火罐]（初始2，上限2）」
    let mut t = Table::new(&["今井莉莎", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.set_fire(0, 0, 2);
    t.set_pos(0, 58);
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.charge(0), 1);
}

#[test]
fn lisa_skill_2_shapes_the_main_move_into_a_teleport() {
    // 规则书: 「（2）移动阶段前，你可以消耗一个火罐，将此次移动变为传送到距离你
    // 正向距离最近的角色所在的格子」 -- the press writes the move plan; the main
    // move is the teleport (no dice are cast).
    let mut t = Table::new(&["今井莉莎", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 0);
    t.set_pos(1, 10);
    t.set_fire(0, 2, 2);
    let skill = t.skill_id(0, "慈爱女神");
    t.skill(0, &skill).unwrap();
    // The optional settle-cancel ask may come up (P1 stands on the target).
    while t.prompt().is_some() {
        t.decline();
    }
    let before = t.pos(0);
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(
        t.pos(0),
        10,
        "teleported to the nearest character ahead: was {before} keys={:?}",
        t.recent_keys(15)
    );
}

/// 必然的联系 (莉莎) [反击]: 「当你使用技能进行传送后，你可以打出此卡并指定一个
/// 和你在同一地块的角色，将此卡放在对方的游戏区」.
///
/// A **skill** teleport (慈爱女神 plan rewrite -> main-move teleport) must open
/// the [反击] window; playing the card places it on the same-tile target's field.
#[test]
fn lisa_link_offers_on_skill_teleport_and_places_on_target_field() {
    const LISA_LINK: &str = "R:必然的联系（莉莎）";
    let mut t = Table::new(&["今井莉莎", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.give(0, &[LISA_LINK]);
    // Keep a non-empty draw pile so the played copy's graveyard dest cannot be
    // undone by the empty-deck refill reshuffling it back into the deck.
    t.set_draw(0, &["通用:安可"]);
    t.set_pos(0, 0);
    t.set_pos(1, 10);
    t.set_fire(0, 2, 2);
    let skill = t.skill_id(0, "慈爱女神");
    t.skill(0, &skill).unwrap();
    // Decline the optional settle-cancel (「此次传送不触发任何结算」).
    while t.prompt().is_some() {
        t.decline();
    }
    t.dice(&[3]);
    t.roll(0).unwrap();
    // Walk the prompts: the MoveAfter [反击] window must offer the card, then
    // the body's same-tile designation.
    let mut offered = false;
    let mut prompts = Vec::new();
    loop {
        let Some(p) = t.prompt() else { break };
        prompts.push(t.dump_prompt());
        if t.counteract_offered(LISA_LINK) {
            offered = true;
            t.counteract(0, LISA_LINK).unwrap();
        } else if p.kind == "player" {
            // 「指定一个和你在同一地块的角色」 -- P1 stands on the landing tile.
            let k = p
                .options
                .iter()
                .position(|o| format!("{o:?}").contains("who") || format!("{o:?}").contains("1"))
                .unwrap_or_else(|| panic!("P1 not offered: {}", t.dump_prompt()));
            t.answer(0, k as i32).unwrap();
        } else {
            t.decline();
        }
    }
    assert!(offered, "the [反击] window offered 必然的联系: {prompts:?}");
    assert_eq!(
        t.pos(0),
        10,
        "skill teleported onto P1: {:?}",
        t.recent_keys(15)
    );
    assert!(
        t.on_field(1, LISA_LINK),
        "card placed on the target's field: p1={:?} prompts={prompts:?}",
        t.field_ids(1)
    );
    // 「当你发动该效果后，此卡进入弃牌堆」 -- the played copy takes the default
    // graveyard dest; the field copy above is the `place_card_at` instance.
    assert!(
        t.discard(0).contains(&LISA_LINK.to_string()),
        "the played copy was discarded: {:?}",
        t.discard(0)
    );
    assert!(
        !t.on_field(0, LISA_LINK),
        "card left the owner's hand/field: p0={:?}",
        t.field_ids(0)
    );
}

/// 必然的联系 discriminates the source: a **non-skill** teleport (Mor:纯真振翅
/// is a hand card, not a `skill:` rule) must NOT offer the card even when the
/// landing tile shares a character.
#[test]
fn lisa_link_does_not_offer_on_non_skill_teleport() {
    const LISA_LINK: &str = "R:必然的联系（莉莎）";
    let mut t = vanilla2();
    t.give(0, &[LISA_LINK]);
    // 纯真振翅: 「传送到移动方向20格后（不触发结算）」 -- put P1 on the landing.
    t.set_pos(0, 5);
    t.set_pos(1, 25);
    t.dice(&[3]);
    t.give_play(0, "Mor:纯真振翅").unwrap();
    // Collect prompts; the card must never be offered.
    let mut prompts = Vec::new();
    loop {
        let Some(_) = t.prompt() else { break };
        prompts.push(t.dump_prompt());
        assert!(
            !t.counteract_offered(LISA_LINK),
            "non-skill teleport must not offer 必然的联系: {prompts:?}"
        );
        t.decline();
    }
    // 纯真振翅: teleport 20 ahead (5 -> 25, onto P1), then 「立刻进行移动掷骰」
    // walks the loaded face from there (25 + 3 = 28).
    assert_eq!(
        t.pos(0),
        28,
        "teleport then roll walks on: {:?}",
        t.recent_keys(15)
    );
    assert!(
        !t.on_field(1, LISA_LINK),
        "card stays in hand: p1={:?} prompts={prompts:?}",
        t.field_ids(1)
    );
}

// ================================================================ band skill

#[test]
fn band_skill_halves_the_first_non_livehouse_purchase() {
    // 规则书: 「（1）本局游戏购买的第一个非Live House格子购买价格减半」
    let mut t = Table::new(&["白金燐子", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    let blue = tile("江户川公园"); // price 1400 -> 700
    land_and_buy(&mut t, 0, blue);
    assert_eq!(t.owner(blue), Some(0));
    assert_eq!(t.money(0), 10_000 - 700, "events: {:?}", t.recent_keys(10));
}

#[test]
fn band_skill_halves_a_livehouse_purchase() {
    // 规则书: 「（2）购买任何Live House格子的地契时购买价格减半」
    let mut t = Table::new(&["白金燐子", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    let r2 = tile("RiNG 2"); // price 1000 -> 500
    land_and_buy(&mut t, 0, r2);
    assert_eq!(t.owner(r2), Some(0));
    assert_eq!(t.money(0), 10_000 - 500, "events: {:?}", t.recent_keys(10));
}

// ================================================================ interactions

#[test]
fn interaction_cookie_time_and_the_discard_pile() {
    // 曲奇时间 pays per card returned; Fire bird in the discard counts.
    let mut t = vanilla2();
    t.set_discard(0, &["R:Fire bird", "R:NFO"]);
    t.give_play(0, "R:曲奇时间").unwrap();
    drain(&mut t);
    assert_eq!(t.money(0), 10_000 + 1_000);
}

#[test]
fn interaction_fire_bird_and_rent() {
    // Fire bird (3) 「自己的所有格子收费变成1.5倍」
    let mut t = vanilla2();
    t.place_raw(0, "R:Fire bird");
    {
        let w = t.m.world_mut();
        for f in w.st.players[0].field.iter_mut() {
            if f.card == "R:Fire bird" {
                f.counters.insert("crystals".into(), 5);
            }
        }
    }
    let blue = tile("江户川公园");
    t.own(0, &[blue]);
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(1, (blue + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(1).unwrap();
    drain(&mut t);
    // rent 140 * 1.5 = 210
    assert_eq!(t.money(0), 10_000 + 210, "events: {:?}", t.recent_keys(10));
}

#[test]
fn interaction_live_prep_vs_a_walk_past_the_store() {
    // live前的准备 [反击] vs an ordinary walk; also a cross-group piece of
    // board geometry (the store is not a Roselia tile).
    let mut t = vanilla2();
    t.give(1, &["R:live前的准备"]);
    let store = tile("江户川乐器店");
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(1, (store + 60 - 3) % 60);
    t.dice(&[5]);
    t.roll(1).unwrap();
    assert!(
        t.counteract_offered("R:live前的准备"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(1, "R:live前的准备").unwrap();
    drain(&mut t);
    assert_eq!(t.pos(1), store);
}

#[test]
fn interaction_nfo_stay_blocks_next_turns_move() {
    // NFO's [停留] is an abnormal move; the player cannot move next turn.
    let mut t = vanilla2();
    t.dice(&[1]);
    t.give_play(0, "R:NFO").unwrap();
    drain(&mut t);
    roll_then_end(&mut t, 0);
    t.begin_turn(0);
    drain(&mut t);
    let pos = t.pos(0);
    assert!(t.state(0, "stay") >= 1, "still wearing [停留]");
    t.dice(&[5]);
    let r = t.roll(0);
    drain(&mut t);
    assert_eq!(t.pos(0), pos, "stay held the piece, roll={r:?}");
}

#[test]
fn interaction_yukina_stop_pot_vs_a_passing_player() {
    // 凑友希那 (3): 「当其他玩家移动[经过]您时，您可以选择使用一个[火罐]令该玩家强制停下并触发结算。」
    // The offer is `yukina_force_*` (i18n keys, not the resolved
    // Chinese text) -- match the key, the same way `settle_stages::m4_kokoro_force_stop_stops_a_passer` does.
    let mut t = Table::new(&["凑友希那", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    // put yukina on RiNG 2 with a fire pot
    let r2 = tile("RiNG 2");
    t.set_pos(0, r2);
    t.set_fire(0, 1, 1);
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(1, (r2 + 60 - 3) % 60);
    t.dice(&[5]); // passes r2
    t.roll(1).unwrap();
    // yukina may fire the pot
    let mut offered = false;
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("yukina_force") {
            offered = true;
            let _ = t.answer_one(0); // yes, stop
        } else {
            t.decline();
        }
    }
    assert!(
        offered,
        "the force-stop offer came up: {:?}",
        t.recent_keys(12)
    );
    assert_eq!(
        t.pos(1),
        r2,
        "forced stop on yukina's tile: {:?}",
        t.recent_keys(12)
    );
}

#[test]
fn interaction_band_skill_with_a_livehouse_and_a_normal_deed() {
    // Band skill (1) + (2): the first non-Livehouse is half price; real
    // Livehouses stay half price.
    let mut t = Table::new(&["白金燐子", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    let blue = tile("江户川公园");
    land_and_buy(&mut t, 0, blue);
    assert_eq!(t.money(0), 10_000 - 700, "first non-Livehouse half price");
    t.end(0).unwrap();
    drain(&mut t);
    t.begin_turn(0);
    drain(&mut t);
    let r2 = tile("RiNG 2");
    land_and_buy(&mut t, 0, r2);
    assert_eq!(t.money(0), 10_000 - 700 - 500, "Livehouse half price");
}

#[test]
fn interaction_ako_counter_vs_a_rent_payment() {
    // 亚子 exclusive [反击] against a rent [支付]; also a cross-group rent.
    let mut t = Table::new(&["宇田川亚子", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.give(0, &["R:（亚子）黑暗大魔姬亚子"]);
    let blue = tile("江户川公园");
    t.set_owner(blue, Some(1));
    t.set_pos(0, (blue + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(0).unwrap();
    assert!(
        t.counteract_offered("R:（亚子）黑暗大魔姬亚子"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(0, "R:（亚子）黑暗大魔姬亚子").unwrap();
    drain(&mut t);
    assert!(t.state(0, "stun") + t.state(0, "stunStart") >= 1);
}

// ================================================================ G04 §8.2

// 规则书: 「当你使用技能进行传送后」 -- a teleport nested inside a settle
// (高松灯 诗超绊 (3)) is still a skill teleport, so the [反击] window opens.
#[test]
fn g04_lisa_bond_opens_after_a_nested_skill_teleport() {
    const LISA_LINK: &str = "R:必然的联系（莉莎）";
    let mut t = Table::new(&["今井莉莎", "户山香澄"]);
    t.clean();
    // P0 is Lisa (the card's `actor == owner`); the teleport is 诗超绊 (3),
    // so P0 also carries the Tomori skill (`set_persona` only adds).
    t.m.set_persona(1, "高松灯");
    t.m.set_persona(1, "今井莉莎");
    t.begin_turn(0);
    drain(&mut t);
    t.give(0, &[LISA_LINK]);
    t.set_draw(0, &["通用:安可"]);
    t.set_fire(0, 4, 4);
    let deed = tile("江户川公园");
    t.set_pos(1, deed);
    t.set_pos(0, deed + 2); // lands at deed+3, within 5 of P1
    t.dice(&[1]);
    t.roll(0).unwrap();
    let mut pressed = false;
    let mut offered = false;
    for _ in 0..32 {
        let Some(p) = t.prompt() else { break };
        if t.prompt_refers("tomori") || p.title.key().contains("tomori") {
            let _ = t.answer_one(0); // the 诗超绊 (3) press: teleport to P1
            pressed = true;
        } else if t.counteract_offered(LISA_LINK) {
            offered = true;
            t.counteract(0, LISA_LINK).unwrap();
        } else if p.kind == "player" {
            // 「指定一个和你在同一地块的角色」 -- P1 stands on the landing.
            let k = p
                .options
                .iter()
                .position(|o| format!("{o:?}").contains("1"))
                .unwrap_or_else(|| panic!("P1 not offered: {}", t.dump_prompt()));
            t.answer(0, k as i32).unwrap();
        } else {
            t.decline();
        }
    }
    assert!(pressed, "诗超绊 was offered; keys={:?}", t.recent_keys(20));
    assert!(
        offered,
        "the nested skill teleport opened 必然的联系; keys={:?}",
        t.recent_keys(20)
    );
    assert_eq!(t.pos(0), deed, "teleported onto P1");
    assert!(
        t.on_field(1, LISA_LINK),
        "card placed on the same-tile target: {:?}",
        t.field_ids(1)
    );
}

// 规则书: 「视为此卡未生效」 carry the 1600 shortfall (CH-07 / C-Q5(a)): with no
// funds and nothing to mortgage, the play is spent anyway; the waste bit rides
// the discard and the card never lands. `TEST:zoner` on the *other* seat hears
// the hand play's discard (`uid -1`).
#[test]
fn fire_bird_shortfall_is_wasted() {
    let mut t = Table::vanilla(3);
    t.place_raw(1, "TEST:zoner");
    t.give(0, &["R:Fire bird"]);
    t.set_money(0, 0);
    let mark = t.mark();
    assert!(t.play(0, "R:Fire bird").is_ok(), "{:?}", t.recent_keys(8));
    drain(&mut t);
    let ev = t.events_since(mark);
    let waste: Vec<i64> = ev
        .iter()
        .filter(|e| log_key(e) == "zoner_discarded" && int_arg(&e.msg, "uid") == Some(-1))
        .filter_map(|e| int_arg(&e.msg, "wasted"))
        .collect();
    assert!(
        waste.contains(&1),
        "the shortfall discard is wasted: {:?}",
        t.keys_since(mark)
    );
    assert!(!t.on_field(0, "R:Fire bird"), "{:?}", t.field_ids(0));
    assert!(t.discard(0).contains(&"R:Fire bird".to_string()));
    assert_eq!(t.hand(0).len(), 0, "the card was spent");
}

/// 「任何时刻当你不位于RiNG时，失去所有的火罐」 is a pass clause: a plain step
/// with no 火罐 has nothing for the hook, so it must stay silent (no
/// 「效果适用 …（无事发生）」 per walked step); a held 火罐 makes the same step
/// announce the loss.
#[test]
fn yukina_pass_hook_is_silent_without_a_pot() {
    let mut t = Table::new(&["凑友希那", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 20); // 20..22 are plain properties, no RiNG
    let mark = t.mark();
    t.dice(&[2]);
    t.roll(0).unwrap();
    drain(&mut t);
    let keys = t.keys_since(mark);
    let announced = t
        .events_since(mark)
        .into_iter()
        .filter(|e| {
            e.card == "skill:凑友希那:来练习吧"
                && e.msg.key() == "log.effect_applied"
                && format!("{:?}", e.msg.args.get("reason")).contains("log.reason.pass")
        })
        .count();
    assert_eq!(announced, 0, "pass activity with no pot: {keys:?}");
    assert!(
        !keys.iter().any(|k| k == "log.effect_nothing"),
        "no 「（无事发生）」: {keys:?}"
    );
}

/// The same plain step while holding a 火罐 announces the loss.
#[test]
fn yukina_pass_hook_announces_the_pot_loss() {
    let mut t = Table::new(&["凑友希那", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.set_fire(0, 1, 1);
    t.set_pos(0, 20);
    let mark = t.mark();
    t.dice(&[2]);
    t.roll(0).unwrap();
    drain(&mut t);
    let keys = t.keys_since(mark);
    assert!(
        keys.iter().any(|k| k.contains("yukina_lost")),
        "the loss is announced: {keys:?}"
    );
    assert!(
        !keys.iter().any(|k| k == "log.effect_nothing"),
        "no 「（无事发生）」: {keys:?}"
    );
}

/// 规则书 (2): 「获得一层[霸体]状态，并立刻进入移动阶段，进行固定为X×6格的移动」
/// -- the press arms `unstoppable` (霸体) and runs the move itself, no roll.
#[test]
fn rinko_gains_unstoppable_and_moves_immediately() {
    let mut t = Table::new(&["白金燐子", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    t.set_fire(0, 1, 3);
    t.set_pos(0, 0);
    let skill = t.skill_id(0, "1cm");
    t.skill(0, &skill).unwrap();
    while t.prompt().is_some() {
        if t.dump_prompt().contains("rinko") {
            let _ = t.answer_one(0); // X = 1
        } else {
            t.decline();
        }
    }
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.state(0, "unstoppable"), 1, "霸体 layer armed");
    assert_eq!(t.pos(0), 6, "moved 1*6 immediately, no roll");
    assert_eq!(t.charge(0), 0, "pot spent");
}
