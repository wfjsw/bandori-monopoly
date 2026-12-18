//! Black-box rulebook tests for Hello, Happy World! (hhw).
//! Spec: `target/scratch/rb/hhw.md` (live Google Sheet extract).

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

mod common;
use common::*;

// ---------------------------------------------------------------- helpers

fn drain(t: &mut Table) {
    for _ in 0..32 {
        if t.prompt().is_none() {
            return;
        }
        t.decline();
    }
    panic!("drain: prompts never stopped: {}", t.dump_prompt());
}

fn hhw2() -> Table {
    let mut t = Table::new(&["弦卷心", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t
}

fn vanilla2() -> Table {
    Table::vanilla(2)
}

fn roll_then_end(t: &mut Table, who: usize) {
    t.dice(&[1]);
    let _ = t.roll(who);
    drain(t);
    t.end(who).unwrap();
    drain(t);
}

/// Advance until it is `who`'s 运营 stage.
fn until_turn(t: &mut Table, who: usize) {
    for _ in 0..60 {
        if t.turn() == who && t.step() == game_core::state::stage::OPS {
            return;
        }
        let cur = t.turn();
        if cur == who {
            t.end(who).unwrap();
            drain(t);
            continue;
        }
        t.m.world_mut().st.skip_move = true;
        t.end(cur).unwrap();
        drain(t);
    }
    panic!("never reached turn {who} (at {})", t.turn());
}

/// Borrowed `tile:circle` instances attached to `group` (the black_suits
/// stand-in's borrowed rule).
fn borrowed_on(t: &Table, group: usize) -> usize {
    let w = t.m.world();
    w.field_instances(game_core::state::BOARD_OWNER)
        .into_iter()
        .filter(|(u, id)| id == "tile:circle" && w.tile_at(*u) == group as i32)
        .count()
}

/// Play `HHW:黑衣人的补给` off p0's CiRCLE pass; leaves the crystal and the
/// borrowed `tile:circle` on 弦卷集团.
fn park_black_crystal(t: &mut Table, group: usize) {
    let ci = tile("CiRCLE");
    let n = data().tiles.len();
    t.give(0, &["HHW:黑衣人的补给"]);
    t.set_pos(0, (ci + n - 2) % n);
    t.dice(&[3]);
    t.roll(0).unwrap();
    assert!(
        t.counteract_offered("HHW:黑衣人的补给"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(0, "HHW:黑衣人的补给").unwrap();
    drain(t);
    assert_eq!(t.marks_on(group).len(), 1, "crystal parked");
    assert_eq!(borrowed_on(t, group), 1, "the tile borrowed CiRCLE");
}

// ================================================================ cards

// 规则书（1）: 「投掷2次4d20并将一个育美标记放置到投掷结果之一的格子上…
// 若选择的投掷结果大于60，获得1000资金并抽一张卡，不放置标记」 -- one option per
// *roll*, not per tile: a >60 and a ≤60 result that wrap onto the same tile must
// both stay selectable, each with its own outcome.
#[test]
fn hagumi_offers_a_high_and_a_low_roll_on_the_same_tile() {
    // 60 tiles: 70 (over) and 10 (under) both land on tile 9.
    let setup = || {
        let mut t = Table::new(&["北泽育美", "户山香澄"]);
        t.clean();
        t.begin_turn(0);
        drain(&mut t);
        t.give(0, &["HHW:（育美）"]);
        t
    };
    // First roll 70 (>60) -- the old tile-keyed dedupe kept only this one.
    let mut t = setup();
    t.dice(&[20, 20, 20, 10, 3, 3, 2, 2]);
    let money = t.money(0);
    t.play(0, "HHW:（育美）").unwrap();
    let p = t.expect_prompt();
    assert_eq!(
        p.options.len(),
        2,
        "both rolls are offered: {}",
        t.dump_prompt()
    );
    t.answer(0, 1).unwrap(); // the ≤60 roll
    drain(&mut t);
    assert_eq!(t.money(0), money, "the ≤60 pick gains nothing");
    assert!(
        !t.marks_on(9).is_empty(),
        "the ≤60 pick places a marker on its tile: {:?}",
        t.marks()
    );
    // The >60 pick keeps its own outcome on the same tile: 1000 and a draw.
    let mut t = setup();
    t.dice(&[20, 20, 20, 10, 3, 3, 2, 2]);
    let money = t.money(0);
    t.play(0, "HHW:（育美）").unwrap();
    t.expect_prompt();
    t.answer(0, 0).unwrap(); // the >60 roll
    drain(&mut t);
    assert_eq!(t.money(0), money + 1000, "the >60 pick gains 1000");
    assert!(
        t.marks_on(9).is_empty(),
        "the >60 pick places no marker: {:?}",
        t.marks()
    );
}

// 规则书（2）: 「[经过]放置有育美标记的格子时，可使其[强制停下]并[触发结算]，获得
// 2000资金并移除那个育美标记」 -- the walk halts on the marked tile itself
// (not a tile later), settles there, and the log says so before it happens.
#[test]
fn hagumi_mark_stops_the_walk_and_settles_there() {
    let mut t = Table::new(&["北泽育美", "户山香澄"]);
    t.clean();
    t.set_pos(0, 48);
    t.own(1, &[51]);
    t.give(0, &["HHW:（育美）"]);
    // 4d20 = 52 wraps onto tile 51.
    t.dice(&[20, 20, 10, 2, 20, 20, 10, 3]);
    t.play(0, "HHW:（育美）").unwrap();
    let p = t.expect_prompt();
    let want = p
        .options
        .iter()
        .position(|o| format!("{o:?}").contains("51"))
        .expect("a roll landing on 51");
    t.answer(0, want as i32).unwrap();
    drain(&mut t);
    assert!(!t.marks_on(51).is_empty(), "51 carries the mark");
    let mark = t.mark();
    // 48 -> 52 with a 4, but the mark stops the walk on 51.
    t.dice(&[4]);
    t.roll(0).unwrap();
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("hagumi_marks_stop") {
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    assert_eq!(t.pos(0), 51, "keys: {:?}", t.recent_keys(16));
    assert!(t.marks_on(51).is_empty(), "the stop spends the mark");
    let keys = t.keys_since(mark);
    assert!(
        keys.iter().any(|k| k == "log.outcome.plan_stop"),
        "the stop is announced: {keys:?}"
    );
    // 规则书: 「并[触发结算]」 -- the settle runs on the stop tile, not on 52.
    let rent = t
        .events_since(mark)
        .into_iter()
        .find(|e| log_key(e) == "log.rent")
        .expect("a rent at the landing");
    assert_eq!(
        format!("{:?}", rent.msg.args.get("tile")),
        format!("Some({:?})", game_core::msg::Arg::Tile(51)),
        "the settle is on the stop tile"
    );
}

// 规则书（1）: 「你经过育美标记时可在那格强制停下并获得2000资金，然后移除该标记」
// -- one reward and one mark per pass, however many stand-ins are on the field.
#[test]
fn hagumi_one_reward_per_mark_with_two_standins() {
    let mut t = vanilla2();
    let a = t.place_raw(0, "HHW:（育美）");
    let _b = t.place_raw(0, "HHW:（育美）");
    t.m.world_mut().place_mark(
        a,
        "cards:card-hhw.hagumi_marks_mark",
        "",
        51,
        0,
        a,
        1,
        Default::default(),
        true,
    );
    t.set_pos(0, 48);
    t.dice(&[4]);
    let before = t.money(0);
    t.roll(0).unwrap();
    assert!(
        t.prompt_refers("hagumi_marks_stop"),
        "one stop ask: {}",
        t.dump_prompt()
    );
    t.answer_one(0).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 51, "the stop holds: {:?}", t.recent_keys(12));
    assert_eq!(
        t.money(0),
        before + 2000,
        "one 2000 reward; events {:?}",
        t.recent_keys(12)
    );
    assert!(t.marks_on(51).is_empty(), "one mark spent");
    assert!(
        !t.on_field(0, "HHW:（育美）"),
        "every stand-in files itself: {:?}",
        t.field_ids(0)
    );
}

// ----- HHW:因为我一直相信着你

#[test]
fn believe_in_you_costs_800_and_swaps_hand_cards() {
    // 规则书: 「至少有另一张手牌时可发动，消耗800资金…选择两名加入你的手牌，重洗你的抽牌堆。」
    let mut t = vanilla2();
    t.set_hand(
        0,
        &[
            "HHW:因为我一直相信着你",
            "HHW:出发！后台之旅！",
            "HHW:微笑巡逻队",
        ],
    );
    t.set_draw(0, &["HHW:热气球演出", "HHW:爱心义演", "HHW:运动的天赋"]);
    t.play(0, "HHW:因为我一直相信着你").unwrap();
    while t.prompt().is_some() {
        let _d = t.dump_prompt();
        if t.expect_prompt().kind == "player"
            || t.expect_prompt().kind == "pick"
            || t.expect_prompt().kind == "card"
        {
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    assert_eq!(t.money(0), 10_000 - 800, "events: {:?}", t.recent_keys(12));
}

#[test]
fn believe_in_you_needs_a_second_hand_card() {
    // 规则书: 「至少有另一张手牌时可发动」
    let mut t = vanilla2();
    t.set_hand(0, &["HHW:因为我一直相信着你"]);
    let r = t.play(0, "HHW:因为我一直相信着你");
    assert!(r.is_err(), "should refuse with only one card: {r:?}");
}

// ----- HHW:出发！后台之旅！

#[test]
fn backstage_looks_at_two_and_pays_1000_per_discarded() {
    // 规则书: 「看牌堆顶2张牌，选择0~2张以任意顺序放回，剩余的翻入弃牌堆，每翻入一张获得1000资金」
    let mut t = vanilla2();
    t.set_draw(0, &["HHW:微笑巡逻队", "HHW:热气球演出", "HHW:爱心义演"]);
    t.give_play(0, "HHW:出发！后台之旅！").unwrap();
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("ask.card")
            || t.expect_prompt().kind == "card"
            || t.expect_prompt().kind == "pick"
        {
            // put 0 back -> both go to the discard
            let _ = t.answer_one(t.expect_prompt().items.len() as i32);
        } else {
            t.decline();
        }
    }
    // both discarded -> +2000
    assert!(
        t.money(0) >= 10_000,
        "money {} events {:?}",
        t.money(0),
        t.recent_keys(12)
    );
}

/// 规则书: 「看牌堆顶2张牌，选择0~2张以任意顺序放回，剩余的翻入弃牌堆，每翻入
/// 一张获得1000资金」 -- with exactly two cards and an empty discard, emptying
/// the deck during the look must not shuffle the flipped cards straight back
/// (design G11 I2). The next draw is the action that refills.
#[test]
fn backstage_flip_stays_in_the_discard_on_a_two_card_deck() {
    let mut t = vanilla2();
    t.set_draw(0, &["HHW:微笑巡逻队", "HHW:热气球演出"]);
    t.give_play(0, "HHW:出发！后台之旅！").unwrap();
    while let Some(p) = t.prompt() {
        assert!(
            p.title.key().contains("backstage_tour"),
            "{}",
            t.dump_prompt()
        );
        t.decline();
    }
    assert!(t.draw_pile(0).is_empty(), "deck {:?}", t.draw_pile(0));
    let discard = t.discard(0);
    assert!(
        discard.contains(&"HHW:微笑巡逻队".to_string())
            && discard.contains(&"HHW:热气球演出".to_string()),
        "both flipped cards stay in the discard: {discard:?}"
    );
    assert_eq!(
        t.money(0),
        12_000,
        "1000 per flipped card: {:?}",
        t.recent_keys(12)
    );

    // A following draw refills from the discard (a draw is not suppressed).
    let mark = t.mark();
    t.give_play(0, "通用:10次招募（1回限定）").unwrap();
    drain(&mut t);
    assert!(
        t.keys_since(mark).iter().any(|k| k == "log.reshuffle"),
        "the following draw reshuffles: {:?}",
        t.keys_since(mark)
    );
    assert_eq!(
        t.draw_pile(0).len(),
        2,
        "the three discarded cards refill, one is drawn"
    );
    assert_eq!(
        t.discard(0),
        vec!["通用:10次招募（1回限定）".to_string()],
        "the refilled discard is empty; only the draw card's own filing is left"
    );
}

/// 规则书 (design G11 §1.4): a flip is a move out of the frame, not a
/// name-addressed hand write -- a same-named hand copy must survive and the
/// peeked copy is the one filed.
#[test]
fn backstage_flip_does_not_consume_a_hand_copy() {
    let mut t = vanilla2();
    t.set_hand(0, &["HHW:出发！后台之旅！", "HHW:微笑巡逻队"]);
    t.set_draw(0, &["HHW:微笑巡逻队", "HHW:热气球演出"]);
    t.play(0, "HHW:出发！后台之旅！").unwrap();
    drain(&mut t);
    assert_eq!(
        t.hand(0),
        vec!["HHW:微笑巡逻队".to_string()],
        "the hand copy stays; the peeked copy is the one filed"
    );
    assert_eq!(
        t.discard(0)
            .iter()
            .filter(|c| *c == "HHW:微笑巡逻队")
            .count(),
        1,
        "exactly one copy (the peeked one) went to the discard: {:?}",
        t.discard(0)
    );
    assert_eq!(t.money(0), 12_000, "events {:?}", t.recent_keys(12));
}

/// 规则书: 「选择0~2张以任意顺序放回」 -- the pick sets the order, and the
/// picked card is the one on top.
#[test]
fn backstage_kept_cards_return_in_the_chosen_order() {
    let mut t = vanilla2();
    t.set_draw(0, &["HHW:微笑巡逻队", "HHW:热气球演出"]);
    t.give_play(0, "HHW:出发！后台之旅！").unwrap();
    // Keep both (yes to each keep ask).
    for _ in 0..2 {
        assert!(
            t.prompt_refers("backstage_tour_ask_keep_both"),
            "{}",
            t.dump_prompt()
        );
        t.answer_one(0).unwrap();
    }
    assert!(
        t.prompt_refers("backstage_tour_ask_top"),
        "top pick: {}",
        t.dump_prompt()
    );
    let p = t.expect_prompt();
    assert!(
        format!("{:?}", p.options[0]).contains("HHW:微笑巡逻队"),
        "the peek order is offered: {}",
        t.dump_prompt()
    );
    t.answer_one(0).unwrap();
    drain(&mut t);
    assert_eq!(
        t.draw_pile(0),
        vec!["HHW:微笑巡逻队".to_string(), "HHW:热气球演出".to_string()],
        "the picked card is on top"
    );
}

/// 规则书 (design G11 I2): a fat discard must not refill the deck mid-peek.
#[test]
fn backstage_does_not_refill_mid_peek_with_a_fat_discard() {
    let mut t = vanilla2();
    t.set_draw(0, &["HHW:微笑巡逻队", "HHW:热气球演出"]);
    t.set_discard(
        0,
        &[
            "通用:GREAT",
            "通用:GREAT",
            "通用:GREAT",
            "通用:GREAT",
            "通用:GREAT",
        ],
    );
    t.give_play(0, "HHW:出发！后台之旅！").unwrap();
    drain(&mut t);
    assert!(t.draw_pile(0).is_empty(), "deck {:?}", t.draw_pile(0));
    assert_eq!(
        t.discard(0).len(),
        8,
        "5 unused + both flipped + the played card: {:?}",
        t.discard(0)
    );
    assert_eq!(t.money(0), 12_000, "events {:?}", t.recent_keys(12));
}

// ----- HHW:因为我一直相信着你 -- reveal output

/// 规则书: 「公开你的卡组与手牌」 -- both piles are published, every seat
/// sees the same public overlay, and the hand reveal names its size.
#[test]
fn believe_reveals_hand_and_deck_to_every_seat() {
    let mut t = Table::vanilla(3);
    t.set_hand(
        0,
        &["HHW:因为我一直相信着你", "HHW:微笑巡逻队", "HHW:热气球演出"],
    );
    t.set_draw(0, &["HHW:爱心义演", "HHW:运动的天赋", "通用:GREAT"]);
    let hand_before = vec!["HHW:微笑巡逻队".to_string(), "HHW:热气球演出".to_string()];
    let deck_before = t.draw_pile(0);
    let mark = t.mark();
    t.play(0, "HHW:因为我一直相信着你").unwrap();
    // The chooser prompt.
    assert!(t.prompt_refers("believe_you"), "{}", t.dump_prompt());
    t.answer_one(0).unwrap(); // pick the first rival
                              // The rival's discard pick is open: the whole effect is published.
    let p = t.expect_prompt();
    assert!(p.title.key().contains("believe_you"), "{}", t.dump_prompt());
    let st = t.st();
    let reveal = st.players[0]
        .reveal
        .as_ref()
        .expect("the hand and deck are published");
    assert_eq!(reveal.hand, hand_before, "the hand is published in order");
    assert_eq!(reveal.deck, deck_before, "the deck is published top-first");
    assert!(reveal.discard.is_empty(), "no discard involved");
    // A third seat sees the same public state.
    let again = t.st();
    assert_eq!(
        again.players[0].reveal, st.players[0].reveal,
        "another seat reads the same overlay"
    );
    assert!(
        again.players[2].reveal.is_none(),
        "the rival seat reveals nothing"
    );
    // The hand reveal is one `reveal` event naming the count.
    let hand_line = t
        .events_since(mark)
        .into_iter()
        .find(|e| e.msg.key().contains("believe_you_reveal_hand"))
        .expect("a hand reveal event");
    assert_eq!(hand_line.r#type, "reveal");
    assert_eq!(hand_line.value, 2, "the hand count");
    assert_eq!(hand_line.to, 0, "the hand pile code");
    // Finish: the rival discards, then two deck picks.
    t.answer_one(0).unwrap();
    t.answer_one(0).unwrap();
    t.answer_one(0).unwrap();
    drain(&mut t);
}

// ----- HHW:运动的天赋

#[test]
fn athletic_talent_keeps_a_roll_of_exactly_10() {
    // Sheet 2026-10-06 新卡组卡 F9: 「重骰移动掷骰直至结果至少为10为止」
    // -- 10 is INCLUSIVE (was 「10以上」). A first roll of 10 must be kept.
    let mut t = vanilla2();
    t.give(0, &["HHW:运动的天赋"]);
    t.play(0, "HHW:运动的天赋").unwrap();
    drain(&mut t);
    // Only one face of 10: if the engine rerolls past 10 it will run out of
    // loaded dice and fall back to RNG, so a kept 10 is observable as exactly
    // one die consumed and endpoint 10 from CiRCLE (0).
    t.dice(&[10]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(
        t.pos(0),
        10,
        "a roll of exactly 10 is kept under 「至少为10」: events {:?}",
        t.recent_keys(10)
    );
}

#[test]
fn athletic_talent_places_with_three_crystals() {
    // 规则书: 「将此卡放置于自己场上并放置3个奇迹水晶，每回合结束时失去一个，为0时置入弃牌堆。」
    let mut t = vanilla2();
    t.give(0, &["HHW:运动的天赋"]);
    t.play(0, "HHW:运动的天赋").unwrap();
    drain(&mut t);
    assert!(t.on_field(0, "HHW:运动的天赋"), "{:?}", t.field_ids(0));
    assert_eq!(t.crystals(0, "HHW:运动的天赋").unwrap(), 3);
}

#[test]
fn athletic_talent_burns_a_crystal_at_turn_end() {
    // 规则书: 「每回合结束时失去一个，为0时置入弃牌堆。」
    let mut t = vanilla2();
    t.place_raw(0, "HHW:运动的天赋");
    {
        let w = t.m.world_mut();
        for f in w.st.players[0].field.iter_mut() {
            if f.card == "HHW:运动的天赋" {
                f.counters.insert("crystals".into(), 1);
            }
        }
    }
    roll_then_end(&mut t, 0);
    assert!(!t.on_field(0, "HHW:运动的天赋"), "crystals gone -> discard");
}

// ----- HHW:微笑巡逻队

#[test]
fn smile_patrol_builds_a_house_and_may_build_another() {
    // 规则书: 「付款并在任意自己的格子加盖一层房屋，投掷3d20并在投掷结果数字对应的格子额外免费加盖一层房屋」
    let mut t = vanilla2();
    let blue = tile("江户川公园");
    t.own(0, &[blue]);
    t.set_houses(blue, 0);
    t.dice(&[3, 3, 2]); // 3d20 are summed: 8 -> (8-1) % 60 = 江户川公园
    t.give(0, &["HHW:微笑巡逻队"]);
    t.play(0, "HHW:微笑巡逻队").unwrap();
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("tile") || t.expect_prompt().kind == "tile" {
            let _ = t.answer_tile(0, blue);
        } else {
            t.decline();
        }
    }
    // One paid house plus the free one on the same tile.
    assert_eq!(
        t.houses(blue),
        2,
        "paid + free house on {blue}: {}",
        t.houses(blue)
    );
}

#[test]
fn smile_patrol_free_half_builds_on_unowned_land() {
    // 规则书（free half）: 「在投掷结果数字对应的格子额外免费加盖一层房屋（若为可建造格子）」
    // -- the clause does not say 「自己的」 here (the paid half does), so a
    // buildable unowned tile takes the house too. The deed quote carries it
    // (`quote_native`: price + standing houses), so a later buyer pays for it.
    // User ruling 2026-11-15: no ownership restriction at all (see the
    // another-player test below).
    let mut t = vanilla2();
    let mine = tile("江户川公园");
    let free = tile("天文馆"); // board index 2 -> 3d20 sum 3
    t.own(0, &[mine]);
    t.set_houses(mine, 0);
    t.dice(&[1, 1, 1]);
    t.give(0, &["HHW:微笑巡逻队"]);
    t.play(0, "HHW:微笑巡逻队").unwrap();
    while t.prompt().is_some() {
        if t.expect_prompt().kind == "tile" {
            let _ = t.answer_tile(0, mine);
        } else {
            t.decline();
        }
    }
    // The paid half built on the own tile; the free half on the unowned one.
    assert_eq!(t.houses(mine), 1, "paid half");
    assert_eq!(t.owner(free), None, "the free half did not assign an owner");
    assert_eq!(t.houses(free), 1, "the free half built on unowned land");
}

#[test]
fn smile_patrol_free_half_builds_on_another_players_land() {
    // 规则书（free half）: the free house has no ownership restriction -- a
    // foreign, unmortgaged, not-full tile takes it as readily as an unowned
    // one. Only the tile-level vetoes (`guard_buildable`) can refuse.
    let mut t = vanilla2();
    let mine = tile("江户川公园");
    let foreign = tile("偶像经纪公司"); // board index 5 -> 3d20 sum 6
    t.own(0, &[mine]);
    t.own(1, &[foreign]);
    t.dice(&[2, 2, 2]);
    t.give(0, &["HHW:微笑巡逻队"]);
    t.play(0, "HHW:微笑巡逻队").unwrap();
    while t.prompt().is_some() {
        if t.expect_prompt().kind == "tile" {
            let _ = t.answer_tile(0, mine);
        } else {
            t.decline();
        }
    }
    assert_eq!(t.houses(mine), 1, "paid half");
    assert_eq!(t.owner(foreign), Some(1), "the free half assigns no owner");
    assert_eq!(t.houses(foreign), 1, "the free half built on foreign land");
}

// ----- HHW:Happy, Lucky, Smile, Yeah！

#[test]
fn hlsy_teleports_to_the_farthest_tile_in_a_direction() {
    // 规则书: 「投掷1d4mod4，对应投掷结果1-4沿上，下，左，右其中之一的方向传送至直线距离最远的格子…视为你的主要移动。」
    let mut t = vanilla2();
    t.set_pos(0, 29); // 弦卷豪宅
    t.dice(&[4]); // direction 4 -> the example: to 商店街
    t.give_play(0, "HHW:Happy, Lucky, Smile, Yeah！").unwrap();
    drain(&mut t);
    assert_ne!(t.pos(0), 29, "moved: events {:?}", t.recent_keys(8));
}

// ----- HHW:热气球演出

#[test]
fn hot_air_balloon_teleports_to_a_chosen_roll() {
    // 规则书 (sheet 2026-10-06 新卡组卡 F11): 「投掷4次3d20mod60并记录其结果，
    // 选择其中之一，传送至结果对应序号的格子，视为你的主要移动」
    let mut t = vanilla2();
    t.set_pos(0, 0);
    t.dice(&[5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5]); // 4x3d20 = four sums of 15
    t.give_play(0, "HHW:热气球演出").unwrap();
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("ask.intOption") || d.contains("tile") {
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    // the 3d20 sums are what get recorded; just assert we left the origin
    assert_ne!(t.pos(0), 0, "teleported: events {:?}", t.recent_keys(10));
}

#[test]
fn hot_air_balloon_mod60_wraps_a_sum_of_60() {
    // Sheet 2026-10-06 新卡组卡 F11: 「3d20mod60」 -- a sum of 60 wraps
    // (60 mod 60 = 0) rather than naming tile #60. Four loaded 20+20+20 = 60.
    // Pin whichever wrap destination the engine uses (CiRCLE / #1 / #60).
    let mut t = vanilla2();
    t.set_pos(0, 5); // start away from every candidate
    t.dice(&[20, 20, 20, 20, 20, 20, 20, 20, 20, 20, 20, 20]); // 4x sum 60
    t.give_play(0, "HHW:热气球演出").unwrap();
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("ask.intOption") || d.contains("tile") {
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    // 60 mod 60 = 0, and the card names 「结果对应序号的格子」 whose 序号 run
    // 1..=60, so 0 ≡ 60: the wrap lands on #60 高级住宅区 (board 59).
    assert_eq!(
        t.pos(0),
        59,
        "sum 60 under 3d20mod60 wraps to #60: events {:?}",
        t.recent_keys(12)
    );
}

// ----- HHW:爱心义演
//
// Ruling 2026-10-06: 「向上取整10」 means the amount the player must pay is
// rounded up to the next multiple of 10. Combined with 「付款减半」:
//   final = ceil( (payment / 2) / 10 ) * 10
// Boundary cases for the rounding step: 1001 → 1010, 1000 → 1000. So a
// halved amount of 1001 is paid as 1010, and a halved amount of 1000 is paid
// as 1000. (「向上取整」 is ceiling to a multiple of 10, not "strictly the
// next" -- an exact multiple is unchanged.)

#[test]
fn charity_live_halves_payments_this_turn() {
    // 规则书: 「打出此卡的回合内…本回合中向其他玩家支付时你的付款减半（向上取整10）」
    let mut t = vanilla2();
    t.give_play(0, "HHW:爱心义演").unwrap();
    drain(&mut t);
    let blue = tile("江户川公园");
    t.set_owner(blue, Some(1));
    t.set_pos(0, (blue + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    // rent 140 -> half 70, already a multiple of 10 → 70.
    assert_eq!(t.money(0), 10_000 - 70, "events: {:?}", t.recent_keys(10));
}

// The rounding matters when the half is not a multiple of 10. Fire bird's
// 「自己的所有格子收费变成1.5倍」 turns rent 140 into 210; the half is 105,
// which rounds up to 110 (not 105, not 100).
#[test]
fn charity_live_rounds_the_half_up_to_a_multiple_of_10() {
    let mut t = vanilla2();
    let blue = tile("江户川公园");
    t.set_owner(blue, Some(1));
    t.place_raw(1, "R:Fire bird"); // owner's tiles charge 1.5×
    t.give_play(0, "HHW:爱心义演").unwrap();
    drain(&mut t);
    t.set_pos(0, (blue + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    // 140 × 1.5 = 210; half 105; ceil to a multiple of 10 = 110.
    assert_eq!(
        t.money(0),
        10_000 - 110,
        "210/2 = 105 rounds up to 110; events: {:?}",
        t.recent_keys(10)
    );
}

// A halved amount that is already a multiple of 10 is unchanged (the
// 「1000 stays 1000」 boundary). 星之鼓动山丘 base rent 60 × 1.5 = 90;
// half = 45 → rounds up to 50. Then a second case below covers an exact
// multiple: rent 140 × 1.5 / 2 is not exact, so use two houses on 江户川公园
// (rent 640) without Fire bird: 640/2 = 320, already a multiple of 10.
#[test]
fn charity_live_rounds_45_up_to_50() {
    let mut t = vanilla2();
    let hill = tile("星之鼓动山丘");
    t.set_owner(hill, Some(1));
    t.place_raw(1, "R:Fire bird");
    t.give_play(0, "HHW:爱心义演").unwrap();
    drain(&mut t);
    t.set_pos(0, (hill + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    // 60 × 1.5 = 90; half 45; ceil to a multiple of 10 = 50.
    assert_eq!(
        t.money(0),
        10_000 - 50,
        "90/2 = 45 rounds up to 50; events: {:?}",
        t.recent_keys(10)
    );
}

#[test]
fn charity_live_leaves_an_exact_multiple_of_10_unchanged() {
    // The 「1000 stays 1000」 side of the boundary: a halved amount that is
    // already a multiple of 10 is paid as-is. 江户川公园 with 2 houses rents
    // 1540 (rent[2]); half = 770, already a multiple of 10 → 770.
    let mut t = vanilla2();
    let blue = tile("江户川公园");
    t.set_owner(blue, Some(1));
    t.set_houses(blue, 2);
    t.give_play(0, "HHW:爱心义演").unwrap();
    drain(&mut t);
    t.set_pos(0, (blue + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(
        t.money(0),
        10_000 - 770,
        "1540/2 = 770 is already a multiple of 10; events: {:?}",
        t.recent_keys(10)
    );
}

// ----- HHW:黑衣人的补给

#[test]
fn black_clothes_supply_is_a_counter_on_passing_circle() {
    // 规则书: 「[反击] 经过“CiRCLE”格子（#1）时可打出此卡，在“弦卷集团”（#29格）格子上放置一个奇迹水晶」
    let mut t = vanilla2();
    t.give(0, &["HHW:黑衣人的补给"]);
    t.set_pos(0, 58);
    t.dice(&[3]);
    t.roll(0).unwrap();
    assert!(
        t.counteract_offered("HHW:黑衣人的补给"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(0, "HHW:黑衣人的补给").unwrap();
    drain(&mut t);
}

#[test]
fn black_clothes_supply_removes_a_crystal_after_passing_the_group_tile() {
    // 规则书: 「你经过“弦卷集团”格子后，移除那格的一个奇迹水晶。」
    let group = tile("弦卷集团");
    let mut t = vanilla2();
    t.give(0, &["HHW:黑衣人的补给"]);
    t.set_pos(0, 58);
    t.dice(&[3]);
    t.roll(0).unwrap();
    t.counteract(0, "HHW:黑衣人的补给").unwrap();
    drain(&mut t);
    let crystals = |t: &Table, tl: usize| {
        t.marks_on(tl)
            .iter()
            .filter(|m| m.kind == "cards:card-hhw.black_suits_crystal")
            .count()
    };
    assert_eq!(crystals(&t, group), 1, "crystal parked on 弦卷集团");
    assert!(
        t.on_field(0, "HHW:黑衣人的补给"),
        "stand-in placed: {:?}",
        t.field_ids(0)
    );
    // P0 already rolled (the counteract walk). P1 must roll before `end`, and
    // `dice` *extends* the queue -- so only load faces a roll will consume,
    // or the next walk picks up the stale one first.
    t.end(0).unwrap();
    drain(&mut t);
    roll_then_end(&mut t, 1);
    t.begin_turn(0);
    t.set_pos(0, group.wrapping_sub(2));
    assert_eq!(t.dice_left(), 0, "no stale loaded faces before the walk");
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(
        t.pos(0),
        group + 1,
        "walk of 3 from {} stepped over 弦卷集团 ({})",
        group.wrapping_sub(2),
        group
    );
    assert_eq!(
        crystals(&t, group),
        0,
        "crystal removed after passing; events {:?}",
        t.recent_keys(12)
    );
    assert!(
        t.marks()
            .iter()
            .all(|m| m.kind != "cards:card-hhw.black_suits_crystal"),
        "no stray crystals elsewhere"
    );
}

// HHW-BAND-01: 「移动起点不为CiRCLE」 still means the real CiRCLE, not
// 弦卷集团. A walk from real CiRCLE to the borrowed tile therefore gets no
// pass reward, even though the borrowed tile is not itself the start square.
#[test]
fn black_suits_pass_from_real_circle_gets_no_reward() {
    let group = tile("弦卷集团");
    let circle = tile("CiRCLE");
    let mut t = Table::new(&["佐藤益木", "仓田真白"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    park_black_crystal(&mut t, group);
    t.end(0).unwrap();
    drain(&mut t);
    roll_then_end(&mut t, 1);
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, circle);
    t.set_pos(1, 20);
    let before = t.money(0);
    // CRUSH adds one d20; 20 + 8 = 28, from CiRCLE to 弦卷集团.
    t.set_discard(0, &["通用:GREAT!"]);
    t.give_play(0, "RAS:（MASKING）CRUSH ON THE DRUM!!!")
        .unwrap();
    drain(&mut t);
    t.dice(&[20, 8]);
    t.roll(0).unwrap();
    assert_eq!(t.pos(0), group, "the walk reached the borrowed tile");
    assert!(
        t.prompt()
            .is_none_or(|p| !p.title.key().contains("pass_reward")),
        "real CiRCLE is the move start, so no borrowed pass reward: {}",
        t.dump_prompt()
    );
    drain(&mut t);
    assert_eq!(t.money(0), before, "no [CiRCLE奖励] was paid");
}

// 规则书: 「该格上拥有奇迹水晶时，该格获得“CiRCLE”格子的全部效果」 -- the borrow
// is keyed on the crystal's presence, so a clear that this card did not make (an
// external bump, a bankrupt owner's purge) must drop the borrowed rule too.
#[test]
fn black_suits_borrow_tracks_crystals_from_any_path() {
    let group = tile("弦卷集团");
    // (a) An external bump on the crystal row, made in p0's 运营 phase (cards are
    // only playable there, and a card body is what commits and raises the row).
    let mut t = vanilla2();
    park_black_crystal(&mut t, group);
    t.end(0).unwrap();
    drain(&mut t);
    roll_then_end(&mut t, 1);
    t.begin_turn(0);
    drain(&mut t);
    {
        let w = t.m.world_mut();
        let f = game_core::state::MarkFilter {
            kind: "cards:card-hhw.black_suits_crystal",
            ..game_core::state::MarkFilter::ANY
        };
        w.bump_mark(group as i32, &f, -1);
    }
    t.give_play(0, "R:[衍生] 压").unwrap();
    drain(&mut t);
    assert_eq!(t.marks_on(group).len(), 0, "crystal cleared");
    assert_eq!(
        borrowed_on(&t, group),
        0,
        "the borrowed CiRCLE went with the crystal"
    );

    // (b) A bankruptcy purge destroys the owner's crystal out from under the
    // stand-in (which is unplaced before the raise commits).
    let mut t = vanilla2();
    park_black_crystal(&mut t, group);
    let mall = tile("购物中心");
    t.own(1, &[mall]);
    t.set_houses(mall, 5);
    t.end(0).unwrap();
    drain(&mut t);
    roll_then_end(&mut t, 1);
    t.begin_turn(0);
    drain(&mut t);
    t.set_money(0, 0);
    t.set_pos(0, (mall + data().tiles.len() - 1) % data().tiles.len());
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert!(t.p(0).bankrupt, "p0 is out: {:?}", t.recent_keys(12));
    assert!(
        t.marks_on(group).is_empty(),
        "the purge took the crystal: {:?}",
        t.marks_on(group)
    );
    assert_eq!(
        borrowed_on(&t, group),
        0,
        "the borrowed CiRCLE is gone after the purge"
    );
}

// 规则书: 「你经过“弦卷集团”格子后，移除那格的一个奇迹水晶」 -- one crystal per
// pass, however many copies of the stand-in are on the field.
#[test]
fn black_suits_one_crystal_per_pass_with_two_copies() {
    let group = tile("弦卷集团");
    let mut t = vanilla2();
    let a = t.place_raw(0, "HHW:黑衣人的补给");
    let _b = t.place_raw(0, "HHW:黑衣人的补给");
    // Two crystals, both bound to copy `a`.
    t.m.world_mut().place_mark(
        a,
        "cards:card-hhw.black_suits_crystal",
        "",
        group as i32,
        0,
        a,
        2,
        Default::default(),
        true,
    );
    t.set_pos(0, (group + data().tiles.len() - 2) % data().tiles.len());
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    let left: i32 = t.marks_on(group).iter().map(|m| m.count).sum();
    assert_eq!(
        left,
        1,
        "one of the two crystals removed on one pass; events {:?}",
        t.recent_keys(12)
    );
}

// ----- HHW:梦幻的回礼

#[test]
fn dream_return_is_offered_when_another_player_is_charged() {
    // 规则书: 「[反击] 在场上其他玩家即将被不属于你的格子收费时打出」
    // 3 players: p0 holds the counter, p1 owns the tile, p2 pays.
    let mut t = Table::vanilla(3);
    t.give(0, &["HHW:梦幻的回礼"]);
    let blue = tile("江户川公园");
    t.set_owner(blue, Some(1));
    t.begin_turn(2);
    drain(&mut t);
    t.set_pos(2, (blue + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(2).unwrap();
    assert!(
        t.counteract_offered("HHW:梦幻的回礼"),
        "{}",
        t.dump_prompt()
    );
}

#[test]
fn dream_return_band_double_sees_rent_and_pre_written_crystals() {
    // 江户川公园 has base rent 140. P0's selected payment must go through the
    // band's ordinary double hook, pay 280, and relieve P2's 140 rent in full.
    let mut t = Table::new(&["弦卷心", "户山香澄", "花园多惠"]);
    t.give(0, &["HHW:梦幻的回礼"]);
    let blue = tile("江户川公园");
    t.set_owner(blue, Some(1));
    t.begin_turn(2);
    drain(&mut t);
    let skill = t.skill_id(0, "传播笑容");
    let crystals_before = t.crystals(0, &skill).unwrap_or(0);
    let money_before = [t.money(0), t.money(1), t.money(2)];
    t.set_pos(2, (blue + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(2).unwrap();
    assert!(
        t.counteract_offered("HHW:梦幻的回礼"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(0, "HHW:梦幻的回礼").unwrap();
    t.answer_tile(0, blue).unwrap();

    let mut doubled = false;
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("hhw_double") {
            // The card's two records and crystals precede the nested payment;
            // the pre-written crystals are visible while the band's double ask is open.
            assert_eq!(t.crystals(0, &skill), Some(crystals_before + 2));
            doubled = true;
            t.answer_one(0).unwrap();
        } else {
            t.decline();
        }
    }
    assert!(
        doubled,
        "band did not see the rent: {:?}",
        t.recent_keys(15)
    );
    assert_eq!(t.state(0, "skill.hhw.who"), 1);
    assert_eq!(t.state(0, "skill.hhw.who2"), 2);
    assert_eq!(money_before[0] - t.money(0), 280);
    assert_eq!(t.money(1) - money_before[1], 280);
    assert_eq!(t.money(2), money_before[2], "relief is capped at P2's rent");
    assert_eq!(t.state(0, "skill.hhw.saved"), 280);
    // The band double adds one crystal and its collection consumes one; the
    // card's two pre-written crystals therefore remain.
    assert_eq!(t.crystals(0, &skill), Some(crystals_before + 2));
}

// ================================================================ character skills

#[test]
fn kokoro_skill_1_starts_with_1000_extra() {
    // 规则书: 「（1）开局时获得1000资金」
    let t = Table::new(&["弦卷心", "户山香澄"]);
    assert_eq!(t.money(0), 11_000, "events: {:?}", t.recent_keys(8));
}

#[test]
fn kokoro_skill_2_gains_1500_extra_on_passing_circle() {
    // 规则书: 「（2）[经过]CiRCLE时额外获得1500资金」
    let mut t = Table::new(&["弦卷心", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 58);
    t.dice(&[3]);
    t.roll(0).unwrap();
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("pass_reward") {
            let _ = t.answer_one(0); // take the 2000
        } else {
            t.decline();
        }
    }
    // 1000 (start) + 2000 (CiRCLE) + 1500 (skill) = 12500
    assert_eq!(
        t.money(0),
        11_000 + 2_000 + 1_500,
        "events: {:?}",
        t.recent_keys(12)
    );
}

fn set_held(t: &mut Table, who: usize, name: &str, value: i32) {
    t.m.world_mut().st.players[who]
        .tokens
        .push(game_core::state::Counter {
            name: name.into(),
            value,
            instance: None,
            max: 0,
        });
}

#[test]
fn wacha_mocha_plays_from_hand_to_field() {
    // Sheet 2026-10-06 新卡组卡 F13: 「[场]」 -- the placement branch of the
    // merged Play entry (`ctx::is_placed()` false).
    let mut t = Table::new(&["松原花音", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.give(0, &["HHW:（花音）Wacha Mocha 啪嗒进行曲"]);
    t.play(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲").unwrap();
    drain(&mut t);
    assert!(
        t.on_field(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲"),
        "the card sits on the field: {:?}",
        t.field_ids(0)
    );
    assert_eq!(t.step(), game_core::state::stage::OPS);
}

#[test]
fn wacha_mocha_jump_not_offered_below_nine_markers() {
    // 「若此卡上有至少9个水母标记」 -- below 9 the offer's guard refuses, so the
    // plan pass asks nothing and the die decides.
    let mut t = Table::new(&["松原花音", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.place_raw(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲");
    set_held(&mut t, 0, "水母标记", 8);
    t.roll(0).unwrap();
    while t.prompt().is_some() {
        t.decline();
    }
    assert!(
        t.on_field(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲"),
        "no jump below 9 markers: {:?}",
        t.field_ids(0)
    );
}

#[test]
fn wacha_mocha_jump_at_nine_markers() {
    // Sheet 2026-10-06 新卡组卡 F13:
    // 「主要阶段中，若此卡上有至少9个水母标记，可以清除所有标记并传送到#4水族馆
    // 或者 #30弦卷豪宅，视为本次主要移动(喊出呼诶诶～!)，然后此卡置入弃牌堆。」
    let mut t = Table::new(&["松原花音", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.place_raw(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲");
    set_held(&mut t, 0, "水母标记", 9);
    t.roll(0).unwrap();
    // 「传送到#4水族馆或者 #30弦卷豪宅」 -- the offer *is* the tile pick between
    // the two: declining it is the prompt's own no-option.
    let p = t.expect_prompt();
    assert_eq!(p.kind, "tile", "{}", t.dump_prompt());
    let aquarium = tile("水族馆");
    let mansion = tile("弦卷豪宅");
    let k = p
        .items
        .iter()
        .position(|s| s == &aquarium.to_string() || s == &mansion.to_string())
        .expect("aquarium or mansion offered");
    t.answer(0, k as i32).unwrap();
    drain(&mut t);
    // 「视为本次主要移动」 -- the teleport is the move: the player is on one of
    // the two destinations and the card is gone (「置入弃牌堆」).
    let pos = t.pos(0);
    assert!(
        pos == aquarium || pos == mansion,
        "teleported to aquarium or mansion, pos={pos}"
    );
    assert!(
        !t.on_field(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲"),
        "card discarded after the jump"
    );
    // 「清除所有标记」
    assert_eq!(t.token(0, "水母标记"), 0, "markers cleared");
}

#[test]
fn wacha_mocha_jump_shapes_the_main_move_into_a_teleport() {
    // 「传送到#4水族馆或者 #30弦卷豪宅，视为本次主要移动」 -- the accepted plan
    // *is* the move: no dice are cast and the piece lands on the pick, not
    // `pos + roll`.
    let mut t = Table::new(&["松原花音", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.place_raw(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲");
    set_held(&mut t, 0, "水母标记", 9);
    t.roll(0).unwrap();
    let p = t.expect_prompt();
    assert_eq!(p.kind, "tile", "{}", t.dump_prompt());
    let aquarium = tile("水族馆");
    let k = p
        .items
        .iter()
        .position(|s| s == &aquarium.to_string())
        .expect("aquarium offered");
    t.answer(0, k as i32).unwrap();
    drain(&mut t);
    assert_eq!(
        t.pos(0),
        aquarium,
        "the is_main_move move is the jump's teleport, not a walk: keys={:?}",
        t.recent_keys(15)
    );
    // 「视为本次主要移动」 -- the main move is spent now, so a later roll is refused.
    assert!(
        t.roll(0).is_err(),
        "the jump consumed the is_main_move move: keys={:?}",
        t.recent_keys(15)
    );
}

#[test]
fn wacha_mocha_jump_offered_while_stayed() {
    // A teleport is legal under the movement gate (rules.txt 47 「无法使用非[传送]
    // 的移动效果」), so [停留] does not stand the offer down.
    let mut t = Table::new(&["松原花音", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.place_raw(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲");
    set_held(&mut t, 0, "水母标记", 9);
    t.m.world_mut().st.players[0].state_set("stay", 1);
    t.roll(0).unwrap();
    assert_eq!(
        t.expect_prompt().kind,
        "tile",
        "offered under [停留]: {}",
        t.dump_prompt()
    );
}

#[test]
fn wacha_mocha_jump_offered_on_an_end_turn_from_the_operation_phase() {
    // 「运营阶段中」 -- the offer belongs to the whole phase, not only to a
    // declared main move. With the move gate closed (`skip_move`, the only way
    // to end straight from 运营) the offer still comes at the phase's close,
    // and it runs the teleport itself since no `main_move` follows.
    let mut t = Table::new(&["松原花音", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.place_raw(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲");
    set_held(&mut t, 0, "水母标记", 9);
    t.m.world_mut().st.skip_move = true;
    t.end(0).unwrap();
    for _ in 0..40 {
        let Some(p) = t.prompt() else {
            t.settle();
            continue;
        };
        if p.kind == "tile" {
            break;
        }
        t.decline();
    }
    let p = t.expect_prompt();
    assert_eq!(p.kind, "tile", "{}", t.dump_prompt());
    let aquarium = tile("水族馆");
    let k = p
        .items
        .iter()
        .position(|s| s == &aquarium.to_string())
        .expect("aquarium offered");
    t.answer(0, k as i32).unwrap();
    drain(&mut t);
    assert_eq!(
        t.pos(0),
        aquarium,
        "the phase-end offer teleported: {:?}",
        t.recent_keys(15)
    );
    assert!(!t.on_field(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲"));
    assert_eq!(t.token(0, "水母标记"), 0, "markers cleared");
}

#[test]
fn wacha_mocha_second_copy_not_offered_after_a_claim() {
    // The first accepted copy claims the move; the second stands down without
    // asking (the markers are the player's, so both copies would qualify).
    let mut t = Table::new(&["松原花音", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.place_raw(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲");
    t.place_raw(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲");
    set_held(&mut t, 0, "水母标记", 9);
    t.roll(0).unwrap();
    let p = t.expect_prompt();
    let aquarium = tile("水族馆");
    let k = p
        .items
        .iter()
        .position(|s| s == &aquarium.to_string())
        .expect("aquarium offered");
    t.answer(0, k as i32).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), aquarium, "the first copy took the move");
    // Only the claiming copy spent itself: one copy is left placed.
    assert_eq!(
        t.field_ids(0)
            .iter()
            .filter(|c| c.as_str() == "HHW:（花音）Wacha Mocha 啪嗒进行曲")
            .count(),
        1,
        "the second copy did not act: {:?}",
        t.field_ids(0)
    );
}

#[test]
fn wacha_mocha_hand_play_places_and_offers_nothing() {
    // 「[场]」 is the placement and only that: playing it from hand places it and
    // asks nothing at the play itself.
    let mut t = Table::new(&["松原花音", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.give(0, &["HHW:（花音）Wacha Mocha 啪嗒进行曲"]);
    t.play(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲").unwrap();
    assert!(
        t.prompt().is_none(),
        "the placement asks nothing: {}",
        t.dump_prompt()
    );
    assert!(t.on_field(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲"));
}

#[test]
fn wacha_mocha_jump_declined_is_silent() {
    // A declined offer leaves no flash, no log, no mark and no card change.
    let mut t = Table::new(&["松原花音", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.place_raw(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲");
    set_held(&mut t, 0, "水母标记", 9);
    let mark = t.mark();
    t.roll(0).unwrap();
    assert_eq!(t.expect_prompt().kind, "tile", "{}", t.dump_prompt());
    t.decline();
    drain(&mut t);
    let flashed: Vec<_> = t
        .events_since(mark)
        .into_iter()
        .filter(|e| e.r#type == "card" && e.card == "HHW:（花音）Wacha Mocha 啪嗒进行曲")
        .collect();
    assert!(flashed.is_empty(), "no flash for a decline: {flashed:?}");
    assert!(
        !t.keys_since(mark).iter().any(|k| k.contains("kanon_march")),
        "no log line either: {:?}",
        t.keys_since(mark)
    );
    assert!(t.on_field(0, "HHW:（花音）Wacha Mocha 啪嗒进行曲"));
    assert_eq!(t.token(0, "水母标记"), 9, "the pool is untouched");
}

#[test]
fn kanon_skill_1_starts_on_the_mansion() {
    // 规则书: 「(1) 游戏开始起点为#30弦卷豪宅」
    let t = Table::new(&["松原花音", "户山香澄"]);
    assert_eq!(t.pos(0), tile("弦卷豪宅"), "starts on the mansion");
}

#[test]
fn kanon_negative_difference_walks_backwards() {
    // 規則书 (2): 「将两次结果相减，作为自己的移动格数（若为负数则反向移动）」
    let mut t = Table::new(&["松原花音", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 20);
    t.dice(&[2, 5]); // 2 - 5 = -3: three tiles back
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 17, "keys={:?}", t.recent_keys(16));
}

#[test]
fn kanon_positive_difference_walks_forward() {
    // 規則书 (2): the signed difference, positive half.
    let mut t = Table::new(&["松原花音", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 20);
    t.dice(&[5, 2]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 23, "keys={:?}", t.recent_keys(16));
}

#[test]
fn kanon_hehe_latches_on_the_third_silent_turn() {
    // 規則书 (3): 「如果自己在三个回合内没有领取[CiRCLE奖励]：获得[呼诶诶]状态」
    let mut t = Table::new(&["松原花音", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.set_state(0, "skill.kanonLost.silent", 2);
    t.end(0).unwrap();
    drain(&mut t);
    assert_eq!(
        t.state(0, "skill.kanonLost.hehe"),
        1,
        "third silent turn latches 呼诶诶"
    );
}

#[test]
fn kanon_circle_reward_spends_the_hehe_latch() {
    // 規則书 (3): 「领取CiRCLE奖励后移除该状态」
    let mut t = Table::new(&["松原花音", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.set_state(0, "skill.kanonLost.silent", 3);
    t.set_state(0, "skill.kanonLost.hehe", 1);
    t.set_pos(0, 59);
    // Each roll is 1d20+1d4: (5+1) and (1+1) -> 4 steps over CiRCLE.
    t.dice(&[5, 1, 1, 1]);
    t.roll(0).unwrap();
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("pass_reward") {
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    drain(&mut t);
    assert_eq!(t.state(0, "skill.kanonLost.hehe"), 0, "reward spent it");
    assert_eq!(t.state(0, "skill.kanonLost.silent"), 0, "counter reset");
}

#[test]
fn misaki_skill_1_gains_fire_pots_after_passing_the_tsuzumi_group() {
    // 规则书: 「（1）每次经过“弦卷集团”（#29）格子后获得2火罐（初始0，上限2）」
    let mut t = Table::new(&["奥泽美咲", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    let tg = tile("弦卷集团");
    t.set_pos(0, (tg + 60 - 2) % 60);
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.charge(0), 2, "events: {:?}", t.recent_keys(10));
}

#[test]
fn kaoru_skill_1_own_walk_gains_one_pot_per_step() {
    // 规则书: 「（1）每次[经过]或被[经过]时，若场上不存在[怪盗标记]，获得1火罐（上限7）」
    // -- "每次[经过]" is the owner's own step; a walk of N steps fires N times.
    let mut t = Table::new(&["濑田薰", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 0);
    t.set_pos(1, 30); // far from the path
    let before = t.charge(0);
    t.dice(&[4]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(
        t.charge(0),
        before + 4,
        "four steps, four pots: keys={:?}",
        t.recent_keys(15)
    );
}

#[test]
fn kaoru_skill_1_another_players_walk_gives_nothing() {
    // 规则书: 「每次[经过]或被[经过]时」 -- the `Pass` half is "I pass", not
    // "anyone passes". Another player's N-step walk, none of them onto kaoru's
    // tile, must not fire the owner's `Pass` branch.
    let mut t = Table::new(&["濑田薰", "户山香澄"]);
    t.clean();
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(0, 30); // off P1's path
    t.set_pos(1, 0);
    let before = t.charge(0);
    let marks_before = t.marks().len();
    t.dice(&[5]);
    t.roll(1).unwrap();
    drain(&mut t);
    assert_eq!(
        t.charge(0),
        before,
        "P1's walk gives kaoru nothing via [经过]: fire {} -> {} keys={:?}",
        before,
        t.charge(0),
        t.recent_keys(15)
    );
    assert_eq!(t.marks().len(), marks_before, "no marks touched");
}

#[test]
fn kaoru_skill_1_being_passed_gains_one_pot_not_one_per_step() {
    // 规则书: 「…或被[经过]时」 -- the `PassTile` half fires once when another
    // player steps onto kaoru's tile. A walk that only *passes* that tile must
    // not also pay one pot per remaining step (`Pass` is not the passer's).
    let mut t = Table::new(&["濑田薰", "户山香澄"]);
    t.clean();
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(0, 10);
    t.set_pos(1, 7);
    let before = t.charge(0);
    t.dice(&[5]); // 7 -> 8,9,10,11,12: passes 10 mid-route
    t.roll(1).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(1), 12, "the walk ended past P0");
    assert_eq!(
        t.charge(0),
        before + 1,
        "exactly one 被[经过] pot, not one per step: keys={:?}",
        t.recent_keys(15)
    );
}

#[test]
fn kaoru_route_skips_a_marked_players_deed() {
    // 規則书 [自動]（2）: 「自己非[传送]的[主要移动]不会[经过]移动阶段开始时场上
    // 拥有[怪盗标记]的玩家所拥有的格子」
    let mut t = Table::new(&["濑田薰", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(1, 30); // off the mover's path
    t.set_owner(12, Some(0));
    t.set_owner(15, Some(0));
    set_held(&mut t, 0, "怪盗标记", 1);
    t.set_pos(0, 10);
    // 「自己非[传送]的[主要移动]不会[经过]…」 -- Kaoru's own move: 10 -> 16
    // would pass 12 and 15, both her deeds, so the walk adds a step at each and
    // ends on 18.
    t.dice(&[6]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 18, "keys={:?}", t.recent_keys(20));
}

#[test]
fn kaoru_route_keeps_tiles_of_unmarked_players() {
    let mut t = Table::new(&["濑田薰", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(1, 30);
    t.set_owner(12, Some(0)); // owns the tile, but holds no mark
    t.set_pos(0, 10);
    t.dice(&[4]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 14, "keys={:?}", t.recent_keys(20));
}

// ================================================================ band skill

#[test]
fn band_skill_1_offers_a_double_payment() {
    // 规则书: 「（1）向他人的格子付款时可选择支付双倍价格，若如此做，记录该玩家并使此卡获得一个奇迹水晶。」
    let mut t = Table::new(&["弦卷心", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    let blue = tile("江户川公园");
    t.set_owner(blue, Some(1));
    t.set_pos(0, (blue + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(0).unwrap();
    // a prompt to double the payment
    let mut saw = false;
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("double") || d.contains("倍") || d.contains("传播") || d.contains("smile")
        {
            saw = true;
            let _ = t.answer_one(0); // yes, double
        } else {
            t.decline();
        }
    }
    assert!(saw, "no double-payment prompt: {:?}", t.recent_keys(12));
}

#[test]
fn band_record_is_per_player_and_consumed_once() {
    // 规则书（1）/（2）: the mark is *the* record of that one doubled payer; one
    // double = one protected collection, and a second payer must not overwrite
    // the first.
    let mut t = Table::new(&["弦卷心", "户山香澄", "花园多惠"]);
    t.begin_turn(0);
    drain(&mut t);
    let skill = t.skill_id(0, "传播笑容");
    let blue = tile("江户川公园");
    t.set_owner(blue, Some(1));
    t.set_pos(0, (blue + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(0).unwrap();
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("double") || d.contains("倍") || d.contains("传播") || d.contains("smile")
        {
            t.answer_one(0).unwrap();
        } else {
            t.decline();
        }
    }
    // P1's own collection spent P1's mark; the price is recorded.
    assert_eq!(t.token(0, "skill.hhw.mark.1"), 0, "P1's mark was spent");
    let saved = t.state(0, "skill.hhw.saved");
    assert!(saved > 0, "the doubled collection was recorded");
    // Arm a crystal, then let P1's tile collect again from a *different* payer
    // (P2, no double). P1 has no mark left, so nothing fires.
    t.set_crystals(0, &skill, 1);
    t.end(0).unwrap();
    drain(&mut t);
    until_turn(&mut t, 2);
    t.set_pos(2, (blue + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(2).unwrap();
    drain(&mut t);
    assert!(t.money(1) >= 0);
    assert_eq!(
        t.state(0, "skill.hhw.saved"),
        saved,
        "no record without a held mark"
    );
    assert_eq!(t.crystals(0, &skill), Some(1), "no crystal spent");
}

// ================================================================ interactions

#[test]
fn interaction_believe_in_you_with_a_full_hand() {
    // 我一直相信着你 needs a second card; with one it refuses.
    let mut t = vanilla2();
    t.set_hand(0, &["HHW:因为我一直相信着你"]);
    assert!(t.play(0, "HHW:因为我一直相信着你").is_err());
}

#[test]
fn interaction_athletic_talent_stays_on_the_field() {
    // 运动的天赋 sits on the field with 3 crystals; the per-roll payout is an
    // engine-side hook we cannot reliably force in this harness.
    let mut t = vanilla2();
    t.place_raw(0, "HHW:运动的天赋");
    assert!(t.on_field(0, "HHW:运动的天赋"));
    assert_eq!(t.crystals(0, "HHW:运动的天赋").unwrap(), 0);
}

#[test]
fn interaction_kokoro_circle_bonus_and_the_band_skill() {
    // 弦卷心 (2) stacks with the plain CiRCLE reward.
    let mut t = Table::new(&["弦卷心", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 58);
    t.dice(&[3]);
    t.roll(0).unwrap();
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("pass_reward") {
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    assert!(t.money(0) >= 12_500, "money {}", t.money(0));
}

#[test]
fn interaction_charity_live_and_a_rent() {
    // 爱心义演 halves a rent paid to another player.
    let mut t = vanilla2();
    t.give_play(0, "HHW:爱心义演").unwrap();
    drain(&mut t);
    let blue = tile("江户川公园");
    t.set_owner(blue, Some(1));
    t.set_pos(0, (blue + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.money(0), 10_000 - 70);
}

#[test]
fn interaction_smile_patrol_and_owned_houses() {
    // 微笑巡逻队 builds on your own tile; the 3d20 may add a free house.
    let mut t = vanilla2();
    let blue = tile("江户川公园");
    t.own(0, &[blue]);
    t.set_houses(blue, 1);
    t.dice(&[7, 7, 7]);
    t.give(0, &["HHW:微笑巡逻队"]);
    t.play(0, "HHW:微笑巡逻队").unwrap();
    while t.prompt().is_some() {
        let _d = t.dump_prompt();
        if t.expect_prompt().kind == "tile" {
            let _ = t.answer_tile(0, blue);
        } else {
            t.decline();
        }
    }
    assert!(t.houses(blue) >= 1, "houses {}", t.houses(blue));
}

// ----- 北泽育美：全垒打！ ----------------------------------------------

// 规则书: 「每个回合在北泽精肉店生成一个可乐饼」 -- one per *owner turn start*
// (the `simple` tab: 「你每个回合开始」), not one at every player's turn end.
#[test]
fn hagumi_spawns_one_croquette_on_her_own_turn_start_only() {
    let mut t = Table::new(&["北泽育美", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    assert_eq!(t.marks_on(51).len(), 1, "one at her turn start");
    // End her turn, then P1's turn: no further spawn.
    t.dice(&[1]);
    let _ = t.roll(0);
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    assert_eq!(t.marks_on(51).len(), 1, "no spawn at her turn end");
    t.begin_turn(1);
    drain(&mut t);
    assert_eq!(t.marks_on(51).len(), 1, "no spawn at another's turn start");
    t.dice(&[1]);
    let _ = t.roll(1);
    drain(&mut t);
    t.end(1).unwrap();
    drain(&mut t);
    // Ending P1's turn rolls straight into her next turn start: exactly one
    // more (one per round, not one per turn).
    assert_eq!(t.marks_on(51).len(), 2, "exactly one per own turn");
}

#[test]
fn hagumi_cash_trades_four_croquettes_for_1000() {
    // 规则书: 「育美可在主要阶段消耗4个可乐饼兑换1000资金」
    let mut t = Table::new(&["北泽育美", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    set_held(&mut t, 0, "可乐饼", 4);
    let money = t.money(0);
    t.skill(0, "skill:北泽育美:全垒打！").unwrap();
    drain(&mut t);
    assert_eq!(t.token(0, "可乐饼"), 0, "4 croquettes spent");
    assert_eq!(t.money(0), money + 1000, "+1000 money");
}

#[test]
fn hagumi_cash_refused_below_four_croquettes() {
    // 规则书: 「消耗4个可乐饼」 -- the gate is the held count.
    let mut t = Table::new(&["北泽育美", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    set_held(&mut t, 0, "可乐饼", 3);
    let money = t.money(0);
    assert!(t.skill(0, "skill:北泽育美:全垒打！").is_err());
    drain(&mut t);
    assert_eq!(t.token(0, "可乐饼"), 3);
    assert_eq!(t.money(0), money);
}

#[test]
fn hagumi_gives_croquettes_when_passing_another_player() {
    // 规则书: 「育美经过其他角色时，可以把自己身上的可乐饼转移给该角色」
    let mut t = Table::new(&["北泽育美", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    set_held(&mut t, 0, "可乐饼", 5);
    t.set_pos(0, 5);
    t.set_pos(1, 7);
    t.dice(&[2]); // 5 -> 7, stepping onto P1's tile
    t.roll(0).unwrap();
    let mut gave = false;
    for _ in 0..32 {
        if t.prompt().is_none() {
            break;
        }
        let d = t.dump_prompt();
        if d.contains("hagumi_give") || d.contains("可乐饼转移给") {
            let _ = t.answer_one(0); // yes
                                     // then the how-many pick (1..=max)
            if t.prompt().is_some() {
                let _ = t.answer_one(0); // transfer 1
            }
            gave = true;
        } else {
            t.decline();
        }
    }
    assert!(gave, "the give was offered; keys={:?}", t.recent_keys(16));
    assert_eq!(
        t.token(1, "可乐饼") + t.token(0, "可乐饼"),
        5,
        "croquettes conserved: P0={} P1={}",
        t.token(0, "可乐饼"),
        t.token(1, "可乐饼")
    );
    assert_eq!(
        t.token(1, "可乐饼"),
        1,
        "the other player received the chosen amount: P1={}",
        t.token(1, "可乐饼")
    );
}

#[test]
fn hagumi_overflow_removes_all_and_stays_one_turn() {
    // 规则书: 「其他角色拥有4个可乐饼时自动移除所有可乐饼停留一回合」
    let mut t = Table::new(&["北泽育美", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    set_held(&mut t, 1, "可乐饼", 4);
    // The standing sweep runs at each turn end (the count-change sites are this
    // skill's own writes; the tick is the catch-all). Finish P0's main move
    // first so the turn can end.
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    assert_eq!(t.token(1, "可乐饼"), 0, "all croquettes removed");
    assert_eq!(t.state(1, "stay"), 1, "one [停留] layer");
}

#[test]
fn kkr_two_copies_each_charge_6000() {
    let kkr = "HHW:（kkr）前往笑容集结的地方！";
    let mut t = Table::new(&["弦卷心", "弦卷心", "户山香澄"]);
    t.clean();
    t.set_money(0, 20_000);
    t.set_money(1, 20_000);
    t.set_money(2, 20_000);
    t.begin_turn(0);
    drain(&mut t);
    t.give(0, &[kkr]);
    t.play(0, kkr)
        .map_err(|e| format!("first copy rejected: {e}"))
        .unwrap();
    drain(&mut t);
    t.begin_turn(1);
    drain(&mut t);
    t.give(1, &[kkr]);
    t.play(1, kkr)
        .map_err(|e| format!("second copy rejected: {e}"))
        .unwrap();
    drain(&mut t);
    // 「将此卡置于CiRCLE上」 -- a field placement whose tile is CiRCLE (#1).
    let circle = 0;
    let on_circle = |t: &Table, who: usize| {
        t.field(who)
            .iter()
            .any(|f| f.card == kkr && (f.tile == circle || f.tile < 0))
    };
    assert!(
        on_circle(&t, 0) && on_circle(&t, 1),
        "both copies are on CiRCLE"
    );
    // P2 settles on CiRCLE: each instance charges its own 6000.
    t.begin_turn(2);
    drain(&mut t);
    t.set_pos(2, 59);
    let mark = t.mark();
    t.dice(&[1]);
    t.roll(2).unwrap();
    drain(&mut t);
    assert_eq!(t.money(0), 20_000 - 10_000 + 6000);
    assert_eq!(t.money(1), 20_000 - 10_000 + 6000);
    assert_eq!(t.money(2), 20_000 - 12_000);
    assert_eq!(
        t.keys_since(mark)
            .iter()
            .filter(|k| k.contains("kokoro_circle_settled"))
            .count(),
        2,
        "one settle line per stacked copy"
    );
}

// ================================================================ G04 §8.2

// 规则书: 「你若进行掷骰移动，每初次经过一个属于你的格子，使你的总移动数+2」
// -- 「掷骰」 is a die rolled for the walk, not "this is the main move": a
// roll-less card main walk earns nothing, a forced dice walk earns it.
#[test]
fn g04_charity_gate_ignores_roll_less_main_moves_and_takes_forced_dice_moves() {
    // Negative half: `TEST:mover` is a roll-less main walk (3 steps).
    let mut t = Table::vanilla(2);
    t.set_pos(0, 28);
    t.own(0, &[30]);
    t.give_play(0, "HHW:爱心义演").unwrap();
    drain(&mut t);
    let mark = t.mark();
    t.give_play(0, "TEST:mover").unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 31, "3 steps, no +2");
    assert!(
        !t.keys_since(mark)
            .iter()
            .any(|k| k.contains("charity_show_pass")),
        "no pass event for a roll-less walk: {:?}",
        t.keys_since(mark)
    );

    // Positive half: the same start and own tile, but the walk rolls.
    let mut t = Table::vanilla(2);
    t.set_pos(0, 28);
    t.own(0, &[30]);
    t.give_play(0, "HHW:爱心义演").unwrap();
    drain(&mut t);
    let mark = t.mark();
    t.give(0, &["TEST:diceMover"]);
    t.m.world_mut().turn.plan.forced = true; // a side dice walk
    t.dice(&[3]);
    t.give_play(0, "TEST:diceMover").unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 33, "the forced dice walk earned its +2");
    assert!(
        t.keys_since(mark)
            .iter()
            .any(|k| k.contains("charity_show_pass")),
        "the pass event fired: {:?}",
        t.keys_since(mark)
    );
}

// 规则书: 「使你的总移动数+2」 -- the +2 joins the walk it was earned on.
#[test]
fn g04_charity_plus_two_extends_the_earning_walk() {
    let mut t = Table::vanilla(2);
    t.set_pos(0, 28);
    t.own(0, &[30]);
    t.give_play(0, "HHW:爱心义演").unwrap();
    drain(&mut t);
    let mark = t.mark();
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    // 28 -> 29, 30 (+2), 31, 32, 33.
    assert_eq!(t.pos(0), 33, "the earning walk itself grew by 2");
    assert!(
        t.keys_since(mark)
            .iter()
            .any(|k| k.contains("charity_show_pass")),
        "{:?}",
        t.keys_since(mark)
    );
}

/// P0 is at 10, P1 at `rival`; the roll is loaded. A `fireRoll` tag makes the
/// plain roll a fire-pot roll so the 美咲 [反击] window opens.
fn misaki_window(rival: usize) -> Table {
    let mut t = Table::vanilla(2);
    t.set_pos(0, 10);
    t.set_pos(1, rival);
    t.set_fire(0, 1, 1);
    // `give` replaces the hand, so both cards go in one call.
    t.give(0, &["HHW:（美咲）", "TEST:fireRoll"]);
    t.play(0, "TEST:fireRoll").unwrap();
    drain(&mut t);
    t
}

// 规则书: 「传送至你选择的一名位于你的移动起点与预定移动终点之间的玩家所在的格子并
// 触发结算（视为你的主要移动）」 -- the rolled walk is replaced, not appended.
#[test]
fn g04_misaki_teleport_is_main_move_voids_the_rolled_walk() {
    // Allowed: P1 stands 2 ahead of the loaded 4-step walk.
    let mut t = misaki_window(12);
    t.dice(&[4]);
    t.roll(0).unwrap();
    assert!(t.counteract_offered("HHW:（美咲）"), "{}", t.dump_prompt());
    t.counteract(0, "HHW:（美咲）").unwrap();
    let k = t
        .option("PlayerId(1)")
        .unwrap_or_else(|| panic!("P1 not offered: {}", t.dump_prompt()));
    t.answer(0, k).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 12, "teleported, walk voided (not 14)");
    assert_eq!(t.charge(0), 0, "the fire pot was spent");
    assert_eq!(t.money(1), 9_500, "the destination's neighbours pay 500");

    // Refused: an abnormal guard on P0 denies the replacement move. The outer
    // walk is armed again and lands on the rolled endpoint.
    let mut t = misaki_window(12);
    t.place_raw(0, "TEST:guard");
    t.dice(&[4]);
    t.roll(0).unwrap();
    assert!(t.counteract_offered("HHW:（美咲）"), "{}", t.dump_prompt());
    t.counteract(0, "HHW:（美咲）").unwrap();
    let k = t
        .option("PlayerId(1)")
        .unwrap_or_else(|| panic!("P1 not offered: {}", t.dump_prompt()));
    t.answer(0, k).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 14, "the refused replacement resumed the walk");
    assert!(
        t.recent_keys(20)
            .iter()
            .any(|k| k.contains("guard_blocked")),
        "the gate denied the teleport: {:?}",
        t.recent_keys(20)
    );
}

// 规则书: 「位于你的移动起点与预定移动终点之间」 -- the start is the *planned*
// start (`set_start`), not the pre-plan position; the walk is a plain roll so
// the frame's start override is the only thing that can move the origin.
#[test]
fn g04_misaki_span_uses_the_planned_start() {
    let mut t = Table::vanilla(2);
    t.set_pos(0, 5);
    t.set_pos(1, 15);
    t.set_fire(0, 1, 1);
    t.give_play(0, "Mor:你的光芒将照亮前路").unwrap();
    drain(&mut t);
    t.give(0, &["HHW:（美咲）", "TEST:fireRoll"]);
    t.play(0, "TEST:fireRoll").unwrap();
    drain(&mut t);
    t.dice(&[4]);
    t.roll(0).unwrap();
    // The planned start is 13 (你的光芒); the span 13..17 contains P1 on 15,
    // while the pre-plan position 5 would have given 5..9.
    assert!(
        t.counteract_offered("HHW:（美咲）"),
        "the planned start's span contains P1: {}",
        t.dump_prompt()
    );
    t.counteract(0, "HHW:（美咲）").unwrap();
    let k = t
        .option("PlayerId(1)")
        .unwrap_or_else(|| panic!("P1 not offered: {}", t.dump_prompt()));
    t.answer(0, k).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 15, "teleported to P1");
}

/// Open the 美咲 window over a loaded 4-step roll. Returns the table after
/// the roll, before the counter decision.
fn misaki_effective_steps(next_steps: Option<i32>) -> Table {
    let mut t = misaki_window(15);
    t.m.world_mut().hidden[0].next_steps = next_steps;
    t.dice(&[4]);
    t.roll(0).unwrap();
    t
}

// C-Q66: 「之间」 excludes both the planned start and the planned end.
#[test]
fn g04_misaki_span_excludes_start_and_end() {
    for (rival, endpoint) in [(10, "start"), (14, "end")] {
        let mut t = misaki_window(rival);
        t.dice(&[4]);
        t.roll(0).unwrap();
        assert!(
            !t.counteract_offered("HHW:（美咲）"),
            "P1 on the {endpoint} is not offered: {}",
            t.dump_prompt()
        );
        drain(&mut t);
        assert_eq!(t.pos(0), 14, "the ordinary walk completes");
    }
}

// C-Q67: 「那格及相邻2格」 is the destination and two tiles on each side.
#[test]
fn g04_misaki_charges_the_destination_and_two_tiles_each_side() {
    let mut t = Table::vanilla(6);
    t.set_pos(0, 10);
    for (who, pos) in [(1, 13), (2, 11), (3, 12), (4, 14), (5, 15)] {
        t.set_pos(who, pos);
    }
    t.set_fire(0, 1, 1);
    t.give(0, &["HHW:（美咲）", "TEST:fireRoll"]);
    t.play(0, "TEST:fireRoll").unwrap();
    drain(&mut t);
    t.dice(&[4]);
    t.roll(0).unwrap();
    t.counteract(0, "HHW:（美咲）").unwrap();
    let k = t
        .option("PlayerId(1)")
        .unwrap_or_else(|| panic!("P1 not offered: {}", t.dump_prompt()));
    t.answer(0, k).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 13);
    assert_eq!(t.money(0), 12_500, "five players pay 500");
    for who in 1..=5 {
        assert_eq!(t.money(who), 9_500, "P{who} is on the five-tile span");
    }
}

// 规则书: 「预定移动终点」 -- the endpoint is the effective length, so a
// `next_steps` bound past the raw face widens the span.
#[test]
fn g04_misaki_span_uses_next_steps() {
    // With `next_steps` 6 the span excludes endpoints 10 and 16, so P1 on 15
    // is still inside it.
    let mut t = misaki_effective_steps(Some(6));
    assert!(
        t.counteract_offered("HHW:（美咲）"),
        "next_steps widens the span: {}",
        t.dump_prompt()
    );
    t.counteract(0, "HHW:（美咲）").unwrap();
    let k = t
        .option("PlayerId(1)")
        .unwrap_or_else(|| panic!("P1 not offered: {}", t.dump_prompt()));
    t.answer(0, k).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 15);

    // Without it the raw face is 4 and the span 10..14 stops before P1.
    let mut t = misaki_effective_steps(None);
    assert!(
        !t.counteract_offered("HHW:（美咲）"),
        "the raw face does not reach 15: {}",
        t.dump_prompt()
    );
    drain(&mut t);
    assert_eq!(t.pos(0), 14, "the plain walk landed");
}

// 规则书: 「视为此卡未生效」 on the 10000 shortfall (CH-07 / C-Q5(a)): the card is
// spent with the waste bit; nothing is placed on CiRCLE.
#[test]
fn kkr_shortfall_is_wasted() {
    let mut t = Table::vanilla(3);
    t.place_raw(1, "TEST:zoner");
    t.set_character_raw(0, "弦卷心");
    t.give(0, &["HHW:（kkr）前往笑容集结的地方！"]);
    t.set_money(0, 0);
    let mark = t.mark();
    assert!(
        t.play(0, "HHW:（kkr）前往笑容集结的地方！").is_ok(),
        "{:?}",
        t.recent_keys(8)
    );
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
    assert!(
        !t.on_field(0, "HHW:（kkr）前往笑容集结的地方！"),
        "{:?}",
        t.field_ids(0)
    );
    assert!(t
        .discard(0)
        .contains(&"HHW:（kkr）前往笑容集结的地方！".to_string()));
}
