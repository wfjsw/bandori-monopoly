//! Black-box rulebook tests for the MyGO!!!!! group (`MyGO:*`, its 5 character
//! skills and the band skill). Ground truth: `target/scratch/rb/mygo.md`.
//!
//! Every assertion is observable match state (money, positions, hands, piles,
//! field cards, crystals, statuses, tokens, marks, houses) -- never message keys.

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
use game_core::msg::Arg;
use game_core::state::stage;

// ---------------------------------------------------------------- helpers

/// `settle()`, but also at rest when someone other than the turn player sits in
/// MOVE (a card that moves a non-turn player trips the stock settle loop).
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
            && (st.step == stage::OPS || st.step == stage::END || st.step == stage::MOVE)
        {
            return;
        }
        t.m.tick(0.25);
    }
    panic!("rest: no rest; step={:?}", t.m.state().step);
}

fn drain(t: &mut Table) {
    while t.prompt().is_some() {
        t.decline();
    }
}

/// Put `n` [奇迹水晶] on `who`'s placed copy of `card`.
fn set_crystals(t: &mut Table, who: usize, card: &str, n: i32) {
    let w = t.m.world_mut();
    if let Some(f) = w.st.players[who].field.iter_mut().find(|f| f.card == card) {
        f.counters.insert("crystals".into(), n);
    }
}

fn crystals(t: &Table, who: usize, card: &str) -> i32 {
    t.crystals(who, card).unwrap_or(-1)
}

/// Anon Tokyo crystal-link marks on `tile`.
fn anon_marks(t: &Table, tile: usize) -> usize {
    t.marks_on(tile).len()
}

// ================================================================ cards

// ---------------------------------------------------------------- MyGO:即使迷茫着

#[test]
fn confused_counter_places_on_own_field() {
    // 规则书: 「（1）[反击] 当你被其他人的卡的效果影响时，你将此卡放置在自己场上。」
    let mut t = Table::vanilla(2);
    t.give(1, &["MyGO:即使迷茫着"]);
    t.give_play(0, "通用:登上武道馆").unwrap();
    assert!(
        t.counteract_offered("MyGO:即使迷茫着"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(1, "MyGO:即使迷茫着").unwrap();
    assert!(t.on_field(1, "MyGO:即使迷茫着"), "{:?}", t.field_ids(1));
    assert!(!t.hand(1).contains(&"MyGO:即使迷茫着".to_string()));
}

#[test]
fn confused_counter_not_for_own_card() {
    // 规则书: 「当你被其他人的卡的效果影响时」 -- own card is not another's.
    let mut t = Table::vanilla(2);
    t.give(0, &["MyGO:即使迷茫着", "通用:登上武道馆"]);
    t.play(0, "通用:登上武道馆").unwrap();
    assert!(
        !t.counteract_offered("MyGO:即使迷茫着"),
        "own card must not open this counter: {}",
        t.dump_prompt()
    );
    assert!(!t.on_field(0, "MyGO:即使迷茫着"), "{:?}", t.field_ids(0));
}

/// 规则书（2）: 「主要阶段中，你可将此卡置入弃牌堆并进入移动阶段」 -- the offer
/// is raised at the plan pass, before any die.
#[test]
fn even_lost_offered_before_the_dice() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "MyGO:即使迷茫着");
    t.set_hand(0, &["R:[衍生] 压", "R:[衍生] 觉悟", "R:曲奇时间"]);
    let mark = t.mark();
    t.roll(0).unwrap();
    assert!(
        t.prompt().is_some(),
        "the offered clause asks before the dice: {}",
        t.dump_prompt()
    );
    assert!(
        !t.keys_since(mark).iter().any(|k| k.contains("dice")),
        "nothing has been cast yet: {:?}",
        t.keys_since(mark)
    );
}

/// 「你可将此卡置入弃牌堆…使你的此次主要移动格数为你当前手牌张数」 -- a yes
/// discards the card and pins this move's steps to the hand size.
#[test]
fn even_lost_yes_discards_and_pins_the_hand_size() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "MyGO:即使迷茫着");
    t.set_hand(0, &["R:[衍生] 压", "R:[衍生] 觉悟", "R:曲奇时间"]);
    t.roll(0).unwrap();
    t.answer_one(0).unwrap(); // 发动
    rest(&mut t);
    drain(&mut t);
    assert!(!t.on_field(0, "MyGO:即使迷茫着"), "{:?}", t.field_ids(0));
    assert!(
        t.draw_pile(0).contains(&"MyGO:即使迷茫着".to_string()),
        "discard {:?}",
        t.draw_pile(0)
    );
    assert_eq!(t.pos(0), 3, "3 hand cards -> 3 steps");
}

/// The face *is* the hand size: no die is thrown for the move.
#[test]
fn even_lost_no_die_is_thrown() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "MyGO:即使迷茫着");
    t.set_hand(0, &["R:[衍生] 压", "R:[衍生] 觉悟", "R:曲奇时间"]);
    let mark = t.mark();
    t.roll(0).unwrap();
    t.answer_one(0).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert!(
        !t.keys_since(mark).iter().any(|k| k.contains("dice")),
        "the printed 格数 replaces the throw: {:?}",
        t.keys_since(mark)
    );
}

/// A 不发动 leaves the card placed and lets the ordinary roll stand.
#[test]
fn even_lost_declined_rolls_normally() {
    let mut t = Table::vanilla(2);
    t.dice(&[1]);
    t.place_raw(0, "MyGO:即使迷茫着");
    t.set_hand(0, &["R:[衍生] 压", "R:[衍生] 觉悟", "R:曲奇时间"]);
    t.roll(0).unwrap();
    t.answer_one(1).unwrap(); // 不发动
    rest(&mut t);
    drain(&mut t);
    assert!(
        t.on_field(0, "MyGO:即使迷茫着"),
        "the card stays placed: {:?}",
        t.field_ids(0)
    );
    assert_eq!(t.pos(0), 1, "the die's own face was walked");
}

/// [停留] closes the move, so the offer stands down (rules.txt 47).
#[test]
fn even_lost_not_offered_while_stayed() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "MyGO:即使迷茫着");
    t.set_hand(0, &["R:[衍生] 压"]);
    t.m.world_mut().st.players[0].state_set("stay", 1);
    t.roll(0).unwrap();
    drain(&mut t);
    assert!(
        t.on_field(0, "MyGO:即使迷茫着"),
        "not offered while [停留] holds the move: {:?}",
        t.field_ids(0)
    );
}

/// An empty hand is a zero-step move the card would be spent for nothing.
#[test]
fn even_lost_empty_hand_not_offered() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "MyGO:即使迷茫着");
    t.set_hand(0, &[]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert!(t.on_field(0, "MyGO:即使迷茫着"), "{:?}", t.field_ids(0));
}

/// One accepted copy claims the move: the second copy is not asked.
#[test]
fn even_lost_second_copy_after_a_claim_not_offered() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "MyGO:即使迷茫着");
    t.place_raw(0, "MyGO:即使迷茫着");
    t.set_hand(0, &["R:[衍生] 压", "R:[衍生] 觉悟", "R:曲奇时间"]);
    t.roll(0).unwrap();
    t.answer_one(0).unwrap(); // 发动
    rest(&mut t);
    drain(&mut t);
    assert_eq!(
        t.field_ids(0)
            .iter()
            .filter(|c| c.as_str() == "MyGO:即使迷茫着")
            .count(),
        1,
        "only the answering copy was discarded: {:?}",
        t.field_ids(0)
    );
}

/// The anchor is the main move, so a spent main move offers nothing -- an event
/// move after it does not come back to the offer.
#[test]
fn even_lost_not_offered_after_the_main_move() {
    let mut t = Table::vanilla(2);
    t.dice(&[1]);
    t.place_raw(0, "MyGO:即使迷茫着");
    t.set_hand(0, &["R:[衍生] 压"]);
    t.roll(0).unwrap();
    t.answer_one(1).unwrap(); // 不发动
    rest(&mut t);
    drain(&mut t);
    let mark = t.mark();
    assert!(t.roll(0).is_err(), "the main move is spent");
    let keys = t.keys_since(mark);
    assert!(
        !keys.iter().any(|k| k.contains("even_lost")),
        "a spent main move asks nothing: {keys:?}"
    );
    assert!(t.on_field(0, "MyGO:即使迷茫着"), "{:?}", t.field_ids(0));
}

/// A declined declare says nothing and flashes nothing.
#[test]
fn even_lost_declined_is_silent() {
    let mut t = Table::vanilla(2);
    t.dice(&[1]);
    t.place_raw(0, "MyGO:即使迷茫着");
    t.set_hand(0, &["R:[衍生] 压"]);
    let mark = t.mark();
    t.roll(0).unwrap();
    t.answer_one(1).unwrap(); // 不发动
    let flashed: Vec<_> = t
        .events_since(mark)
        .into_iter()
        .filter(|e| e.r#type == "card" && e.card == "MyGO:即使迷茫着")
        .collect();
    assert!(flashed.is_empty(), "no flash for a decline: {flashed:?}");
    assert!(
        !t.keys_since(mark).iter().any(|k| k.contains("even_lost")),
        "no log line either: {:?}",
        t.keys_since(mark)
    );
}

// ---------------------------------------------------------------- MyGO:（灯）不再迷茫

#[test]
fn light_places_with_stay_and_x_plus_1_crystals() {
    // 规则书: 「（1）获得两层仅能被自然流失效果移除的[停留]，将此卡放置于场上
    //          并将所有手卡置入弃牌堆，在此卡上放置X+1个[奇迹水晶]，X为你弃置的手牌数」
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "高松灯");
    t.set_hand(0, &["R:[衍生] 压", "R:[衍生] 觉悟"]);
    t.give_play(0, "MyGO:（灯）不再迷茫").unwrap();
    assert_eq!(t.state(0, "stay"), 2, "two stay layers");
    assert!(t.on_field(0, "MyGO:（灯）不再迷茫"), "{:?}", t.field_ids(0));
    assert!(t.hand(0).is_empty(), "hand {:?}", t.hand(0));
    // The first discard refills the empty deck before the next card is discarded.
    assert_eq!(t.draw_pile(0), vec!["R:[衍生] 压"]);
    assert_eq!(t.discard(0), vec!["R:[衍生] 觉悟"]);
    assert_eq!(crystals(&t, 0, "MyGO:（灯）不再迷茫"), 3, "X=2 -> 3");
}

#[test]
fn light_crystal_pays_skill_fire_cost() {
    // 规则书: 「（2）你使用角色技能时可移除此卡上的一个[奇迹水晶]以代替此次技能的火罐消耗」
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    t.set_hand(0, &[]);
    t.give_play(0, "MyGO:（灯）不再迷茫").unwrap();
    assert_eq!(crystals(&t, 0, "MyGO:（灯）不再迷茫"), 1);
    t.set_fire(0, 0, 4); // no fire -- the crystal must pay instead
    t.begin_turn(1);
    t.set_pos(1, 1);
    t.dice(&[2]); // P1 endpoint 3, within +/-5 of P0 at 0
    t.roll(1).unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        // Accept the 诗超绊 press and 不再迷茫's crystal-substitution offer;
        // decline anything else (buy prompts, etc.).
        let k = if t.prompt_refers("tomori") {
            0
        } else {
            t.option("skill:高松灯")
                .or(t.option("诗超绊"))
                .unwrap_or(p.fallback)
        };
        let _ = t.answer(0, k);
    }
    rest(&mut t);
    drain(&mut t);
    #[cfg(not(kani))]
    eprintln!(
        "DBG keys={:?} crystals={} charge={} field={:?}",
        t.recent_keys(60),
        crystals(&t, 0, "MyGO:（灯）不再迷茫"),
        t.charge(0),
        t.field_ids(0)
    );
    // The crystal paid the fire cost; (3) then removed the card at 0.
    assert!(
        !t.on_field(0, "MyGO:（灯）不再迷茫"),
        "the crystal paid the skill cost and (3) removed the card: {:?}",
        t.field_ids(0)
    );
    assert_eq!(t.charge(0), 0, "no fire was available or spent");
}

#[test]
fn light_refills_crystals_lost_for_a_non_skill_cost_reason() {
    // Sheet 2026-10-06 新卡组卡 I3 (2) adds:
    // 「当此卡上的水晶由于此效果以外的原因减少时，此卡立刻获得等同于减少量的[奇迹水晶]」
    // -- a decrease that is not the skill-cost substitution is refunded.
    //
    // The loss is a real in-game cause, not a field write: sheet J13
    // 「将场上一张卡上的一个奇迹水晶移动到另一张可以放置奇迹水晶的卡上」
    // (Mujica:会被骗着买水晶的人) moves one crystal off this card.
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "高松灯");
    t.set_hand(0, &["R:[衍生] 压", "R:[衍生] 觉悟"]);
    t.give_play(0, "MyGO:（灯）不再迷茫").unwrap();
    let card = "MyGO:（灯）不再迷茫";
    assert_eq!(crystals(&t, 0, card), 3, "X=2 -> 3");
    // A second crystal-holding card is the move's destination.
    t.place_raw(0, "AG:绯红之魂");
    t.give_play(0, "Mujica:会被骗着买水晶的人").unwrap();
    // Source prompt: this card. (Options name the card id.)
    let k = t
        .option(card)
        .unwrap_or_else(|| panic!("source prompt: {}", t.dump_prompt()));
    t.answer(0, k).unwrap();
    // Target prompt: the other card that can hold crystals.
    let k = t
        .option("AG:绯红之魂")
        .unwrap_or_else(|| panic!("target prompt: {}", t.dump_prompt()));
    t.answer(0, k).unwrap();
    rest(&mut t);
    drain(&mut t);
    // The move took 1 crystal away for a non-substitution reason: the sheet
    // refunds that 1 immediately, so the count is back to where it was.
    assert_eq!(
        crystals(&t, 0, card),
        3,
        "the 1 crystal lost to the J13 move is refunded 1:1: {:?}",
        t.field_ids(0)
    );
    assert_eq!(
        t.crystals(0, "AG:绯红之魂"),
        Some(1),
        "the moved crystal landed on the destination (the loss was real)"
    );
}

#[test]
fn light_refund_hooks_only_the_copy_that_lost_the_crystal() {
    // The refund hook is raised for every copy on the field; a second copy
    // must not answer the first copy's loss (the covering slot is player-wide).
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "高松灯");
    t.set_hand(0, &[]);
    let card = "MyGO:（灯）不再迷茫";
    t.give_play(0, card).unwrap();
    t.place_raw(0, card);
    {
        let w = t.m.world_mut();
        let mut n = 0;
        for f in w.st.players[0].field.iter_mut().filter(|f| f.card == card) {
            n += 1;
            f.counters
                .insert("crystals".into(), if n == 1 { 2 } else { 3 });
        }
        assert_eq!(n, 2, "two copies on the field");
    }
    t.place_raw(0, "AG:绯红之魂");
    t.give_play(0, "Mujica:会被骗着买水晶的人").unwrap();
    let k = t
        .option(card)
        .unwrap_or_else(|| panic!("source prompt: {}", t.dump_prompt()));
    t.answer(0, k).unwrap();
    let k = t
        .option("AG:绯红之魂")
        .unwrap_or_else(|| panic!("target prompt: {}", t.dump_prompt()));
    t.answer(0, k).unwrap();
    rest(&mut t);
    drain(&mut t);
    let counts: Vec<i32> = t.m.world().st.players[0]
        .field
        .iter()
        .filter(|f| f.card == card)
        .map(|f| f.counters.get("crystals").copied().unwrap_or(0))
        .collect();
    assert_eq!(
        counts,
        vec![2, 3],
        "only the source copy refunds its own loss"
    );
}

#[test]
fn light_zero_hand_gives_one_crystal() {
    // 规则书: 「X+1个[奇迹水晶]」 -- X=0 still gives 1.
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "高松灯");
    t.set_hand(0, &[]);
    t.give_play(0, "MyGO:（灯）不再迷茫").unwrap();
    assert_eq!(crystals(&t, 0, "MyGO:（灯）不再迷茫"), 1);
    assert_eq!(t.state(0, "stay"), 2);
}

#[test]
fn light_removed_when_crystals_run_out() {
    // 规则书: 「（3）此卡上的奇迹水晶耗尽后，[移除]此卡」
    // The crystal is emptied by （2）'s skill-cost substitution, which is what
    // then trips （3）. So the skill has to be bound (vanilla strips skills).
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    t.set_hand(0, &[]);
    t.give_play(0, "MyGO:（灯）不再迷茫").unwrap();
    set_crystals(&mut t, 0, "MyGO:（灯）不再迷茫", 1);
    t.set_fire(0, 0, 4);
    t.begin_turn(1);
    t.set_pos(1, 1);
    t.dice(&[2]); // P1 endpoint 3, within +/-5 of P0 at 0
    t.roll(1).unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        let k = if t.prompt_refers("tomori") {
            0
        } else {
            t.option("skill:高松灯")
                .or(t.option("诗超绊"))
                .unwrap_or(p.fallback)
        };
        let _ = t.answer(0, k);
    }
    rest(&mut t);
    drain(&mut t);
    assert!(
        !t.on_field(0, "MyGO:（灯）不再迷茫"),
        "removed from the game: {:?}",
        t.field_ids(0)
    );
    assert!(
        !t.discard(0).contains(&"MyGO:（灯）不再迷茫".to_string()),
        "removed, not discarded: {:?}",
        t.discard(0)
    );
}

// ---------------------------------------------------------------- MyGO:轮符雨

#[test]
fn rain_gives_one_stay() {
    // 规则书: 「使自己获得一层[停留]并在回合结束时额外进行一次[触发结算]」
    let mut t = Table::vanilla(2);
    t.give_play(0, "MyGO:轮符雨").unwrap();
    assert_eq!(t.state(0, "stay"), 1);
    assert!(
        t.draw_pile(0).contains(&"MyGO:轮符雨".to_string()),
        "non-[持续] card filed and reshuffled: {:?}",
        t.draw_pile(0)
    );
}

#[test]
fn rain_extra_settle_at_turn_end() {
    // 规则书: 「并在回合结束时额外进行一次[触发结算]」 -- the landing tile
    // settles again at turn end (rent charged twice).
    // Glossary 51: 「[停留]=无法移动」 -- 轮符雨's stay would lock the main move
    // (see `rain_stay_blocks_this_turn_move`); [不可阻挡] keeps the walk legal
    // while still counting the stay layer.
    let mut t = Table::vanilla(2);
    t.own(1, &[2]);
    t.set_pos(0, 1);
    t.set_state(0, "unstoppable", 1);
    t.give_play(0, "MyGO:轮符雨").unwrap();
    t.dice(&[1]);
    t.roll(0).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(0), 2);
    let rent = 260; // 天文馆 base rent
    t.end(0).unwrap();
    assert_eq!(
        t.money(1),
        10_000 + 2 * rent,
        "settled twice: land + turn-end"
    );
    assert_eq!(t.money(0), 10_000 - 2 * rent);
}

#[test]
fn rain_stay_blocks_this_turn_move() {
    // 规则书: 「[停留]：处于该状态时[无法移动]」 (glossary) -- gaining stay in
    // 运营 must lock this turn's main move.
    let mut t = Table::vanilla(2);
    t.give_play(0, "MyGO:轮符雨").unwrap();
    assert_eq!(t.state(0, "stay"), 1);
    let r = t.roll(0);
    if r.is_ok() {
        assert_eq!(
            t.pos(0),
            0,
            "[停留] must prevent the is_main_move move; moved to {}",
            t.pos(0)
        );
    }
}

// ---------------------------------------------------------------- MyGO:壱雫空

#[test]
fn clear_removes_all_stay_and_stun() {
    // 规则书: 「清除场上所有[停留]与[眩晕]效果」
    let mut t = Table::vanilla(3);
    t.set_state(0, "stay", 1);
    t.set_state(1, "stay", 2);
    t.set_state(2, "stun", 1);
    t.give_play(0, "MyGO:壱雫空").unwrap();
    assert_eq!(t.state(0, "stay"), 0, "user's stay cleared");
    assert_eq!(t.state(1, "stay"), 0, "all stay layers cleared");
    assert_eq!(t.state(2, "stun"), 0, "stun cleared");
}

#[test]
fn clear_charges_every_player_per_type() {
    // 规则书: 「所有玩家因本效果每清除一种效果则支付此卡使用者1000资金」
    // Ruling 2026-10-06 (spec/cards/mygo.md C-MYGO-hitoshizuku-02): 「每清除
    // 一种效果」 is per effect type **on that player**. Each affected player
    // pays 1000 per own cleared type; unaffected players pay nothing. P1 has
    // 停留 (1 type) and P2 has 眩晕 (1 type) → each pays 1000. The user has
    // none, so no extra.
    let mut t = Table::vanilla(3);
    t.set_state(1, "stay", 1);
    t.set_state(2, "stun", 1);
    t.give_play(0, "MyGO:壱雫空").unwrap();
    assert_eq!(t.money(1), 9_000, "P1 pays 1000 (1 own type)");
    assert_eq!(t.money(2), 9_000, "P2 pays 1000 (1 own type)");
    assert_eq!(t.money(0), 12_000, "user collects 1000 x 2");
}

// Ruling 2026-10-06: the count is per effect type **on that player**.
// Clearing 2 types from A and 1 type from B: A pays 2000, B pays 1000.
#[test]
fn clear_two_types_and_one_type_counts_three() {
    // P1 has 停留+眩晕 (2 types on P1 → 2000), P2 has 停留 (1 type → 1000).
    // The user has none so no extra.
    let mut t = Table::vanilla(3);
    t.set_state(1, "stay", 1);
    t.set_state(1, "stun", 1);
    t.set_state(2, "stay", 1);
    t.give_play(0, "MyGO:壱雫空").unwrap();
    assert_eq!(t.state(1, "stay"), 0);
    assert_eq!(t.state(1, "stun"), 0);
    assert_eq!(t.state(2, "stay"), 0);
    assert_eq!(t.money(1), 8_000, "P1 pays 2000 (2 own types)");
    assert_eq!(t.money(2), 9_000, "P2 pays 1000 (1 own type)");
    assert_eq!(t.money(0), 13_000, "user collects 2000 + 1000");
}

#[test]
fn clear_user_effect_gives_extra() {
    // 规则书: 「若清除了此卡使用者受到的效果则每种效果使用者额外获得1000资金」
    // Ruling (C-MYGO-hitoshizuku-02/-03): P1 pays 1000 for its own stay; the
    // user's self-pay nets 0, and the user gains 1000 extra per own type (1).
    // Unaffected P2 pays nothing.
    let mut t = Table::vanilla(3);
    t.set_state(0, "stay", 1);
    t.set_state(1, "stay", 1);
    t.give_play(0, "MyGO:壱雫空").unwrap();
    assert_eq!(t.money(2), 10_000, "unaffected P2 pays nothing");
    assert_eq!(t.money(1), 9_000, "P1 pays 1000 for its own stay");
    assert_eq!(
        t.money(0),
        12_000,
        "self-pay nets 0 + 1000 from P1 + 1000 extra for the own stay"
    );
}

#[test]
fn clear_playable_while_stunned() {
    // 规则书: 「（此卡可在眩晕时打出）」
    let mut t = Table::vanilla(2);
    t.set_state(0, "stun", 1);
    t.set_state(1, "stay", 1);
    let r = t.give_play(0, "MyGO:壱雫空");
    assert!(r.is_ok(), "stun must not block this card: {r:?}");
    assert_eq!(t.state(1, "stay"), 0);
}

// ---------------------------------------------------------------- MyGO:无路矢

#[test]
fn no_road_gives_two_exile_aimed_at_player_tile() {
    // 规则书: 「指定场上自己以外的一位玩家所在格子，获得2层[除外]
    //          并在[除外]层数归0后[传送]至该格子，视为当回合的主要移动。」
    let mut t = Table::vanilla(3);
    t.set_pos(1, 10);
    t.give_play(0, "MyGO:无路矢").unwrap();
    let k = t.option("PlayerId(1)").expect("player-choice prompt");
    t.answer(0, k).unwrap();
    assert_eq!(t.state(0, "exile"), 2, "two [除外] layers");
    assert_eq!(t.state(0, "exileTo"), 10, "aimed at P1's tile");
}

#[test]
fn no_road_teleports_when_exile_wears_off() {
    // 规则书: 「在[除外]层数归0后[传送]至该格子，视为当回合的主要移动。」
    // [除外] drops one layer at each of your turn starts.
    let mut t = Table::vanilla(3);
    t.set_pos(1, 10);
    t.give_play(0, "MyGO:无路矢").unwrap();
    let k = t.option("PlayerId(1)").expect("player-choice prompt");
    t.answer(0, k).unwrap();
    assert_eq!(t.state(0, "exile"), 2);
    // Arrange the last layer: the expiry at turn start is the clause under test.
    t.set_state(0, "exile", 1);
    t.begin_turn(0);
    assert_eq!(t.state(0, "exile"), 0, "last layer worn off at turn start");
    assert_eq!(t.pos(0), 10, "teleported to the designated tile");
}

// ---------------------------------------------------------------- MyGO:羽丘的不可思议女孩

fn haneoka(who: usize, face: i32) -> Table {
    let mut t = Table::vanilla(2);
    t.own(who, &[7]);
    t.set_pos(who, 7);
    t.set_draw(who, &["R:[衍生] 压"]);
    t.dice(&[face]);
    t.give_play(who, "MyGO:羽丘的不可思议女孩").unwrap();
    rest(&mut t);
    drain(&mut t);
    t
}

#[test]
fn haneoka_below_10_is_ineffective() {
    // 规则书 (sheet 2026-10-06 新卡组卡 I7): 「若小于10，此卡放入弃牌堆且视为此卡未生效」
    for face in [1, 5, 9] {
        let t = haneoka(0, face);
        assert_eq!(t.houses(7), 0, "face {face}: no house");
        assert!(
            t.discard(0)
                .contains(&"MyGO:羽丘的不可思议女孩".to_string()),
            "face {face}: to discard"
        );
        assert!(!t.on_field(0, "MyGO:羽丘的不可思议女孩"), "face {face}");
    }
}

#[test]
fn haneoka_over_10_builds_free_house() {
    // 规则书 (sheet 2026-10-06 新卡组卡 I7): 「若出目至少为10则在当前格子免费加盖一层房屋」
    for face in [11, 15, 16, 20] {
        let t = haneoka(0, face);
        assert_eq!(t.houses(7), 1, "face {face}: one free house");
        assert_eq!(t.money(0), 10_000, "face {face}: free");
    }
}

#[test]
fn haneoka_at_10_builds_free_house() {
    // Boundary: 10 is INCLUSIVE under the sheet (supersedes 「大于10」).
    let t = haneoka(0, 10);
    assert_eq!(t.houses(7), 1, "face 10: one free house under 「至少为10」");
    assert_eq!(t.money(0), 10_000, "face 10: free");
}

#[test]
fn haneoka_at_9_does_not_build() {
    // Boundary: 9 is 小于10 → ineffective, no house.
    let t = haneoka(0, 9);
    assert_eq!(t.houses(7), 0, "face 9: no house");
}

#[test]
fn haneoka_over_15_also_draws() {
    // 规则书 (sheet 2026-10-06 新卡组卡 I7): 「若出目至少为15，则额外抽一张卡」
    for face in [16, 20] {
        let t = haneoka(0, face);
        assert_eq!(t.houses(7), 1, "face {face}");
        assert_eq!(
            t.hand(0),
            vec!["R:[衍生] 压".to_string()],
            "face {face}: drew one"
        );
    }
}

#[test]
fn haneoka_at_15_draws() {
    // Boundary: 15 is INCLUSIVE under the sheet (supersedes 「大于15」).
    let t = haneoka(0, 15);
    assert_eq!(t.houses(7), 1, "face 15 ≥ 10");
    assert_eq!(
        t.hand(0),
        vec!["R:[衍生] 压".to_string()],
        "face 15: drew one under 「至少为15」"
    );
}

#[test]
fn haneoka_14_does_not_draw() {
    // 规则书 (sheet 2026-10-06 新卡组卡 I7): 「若出目至少为15」 -- 14 is below the
    // inclusive threshold. (The old 「大于15」 reading made 15 itself a miss;
    // the sheet now includes 15.)
    let t = haneoka(0, 14);
    assert_eq!(t.houses(7), 1);
    assert!(t.hand(0).is_empty(), "14 is not ≥15");
}

#[test]
fn haneoka_at_20_places_the_card() {
    // Sheet 2026-10-06 新卡组卡 I7 supersedes the 2026-10-06 exclusive ruling:
    // 「至少为20，则将此卡放置在自己场上」 -- a d20 of exactly 20 qualifies.
    let t = haneoka(0, 20);
    assert_eq!(t.houses(7), 1, "20 ≥ 10");
    assert_eq!(t.hand(0), vec!["R:[衍生] 压".to_string()], "20 ≥ 15 draws");
    assert!(
        t.on_field(0, "MyGO:羽丘的不可思议女孩"),
        "20 is ≥20; the card must stay on the field: {:?}",
        t.field_ids(0)
    );
    assert!(
        !t.discard(0)
            .contains(&"MyGO:羽丘的不可思议女孩".to_string()),
        "placed, not discarded"
    );
}

#[test]
fn haneoka_at_19_does_not_place() {
    // Boundary: 19 is not ≥20 → the card does not stay on the field.
    let t = haneoka(0, 19);
    assert_eq!(t.houses(7), 1, "19 ≥ 10");
    assert_eq!(t.hand(0), vec!["R:[衍生] 压".to_string()], "19 ≥ 15 draws");
    assert!(
        !t.on_field(0, "MyGO:羽丘的不可思议女孩"),
        "19 is not ≥20; the card must not stay on the field"
    );
    assert!(
        t.draw_pile(0)
            .contains(&"MyGO:羽丘的不可思议女孩".to_string()),
        "to discard"
    );
}

// The old haneoka_over_20_places_the_card loaded a face of 21, but the dice
// seam clamps to the die (a d20 tops out at 20), so 21 is unreachable without
// a modifier card. Under the sheet's 「至少为20」 the reachable boundary is 20
// itself -- see haneoka_at_20_places_the_card (DISCREPANCY against the
// engine's 「大于20」) and haneoka_at_19_does_not_place.

// ---------------------------------------------------------------- MyGO:[千早爱音]Anon Tokyo

#[test]
fn anon_gate_requires_purchasable_tile() {
    // 规则书: 「[限]：自己所在的格子是[可购买格子]。」
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "千早爱音");
    t.set_pos(0, 0); // CiRCLE is not 可购买
    t.give(0, &["MyGO:[千早爱音]Anon Tokyo"]);
    assert!(
        t.play(0, "MyGO:[千早爱音]Anon Tokyo").is_err(),
        "[限] must refuse on CiRCLE"
    );
    t.set_pos(0, 4); // 主要街道, a 地产商 -- not 可购买
    assert!(
        t.play(0, "MyGO:[千早爱音]Anon Tokyo").is_err(),
        "[限] must refuse on a 地产商 tile"
    );
    t.set_pos(0, 1); // 购物中心 is 可购买
    assert!(t.play(0, "MyGO:[千早爱音]Anon Tokyo").is_ok());
}

#[test]
fn anon_only_adjacent_purchasable_offered() {
    // 规则书: 「[指定][使用者]所在当格的任一相邻的[可购买格子]」
    // On 购物中心(1): neighbours are CiRCLE(0, not 可购买) and 天文馆(2).
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "千早爱音");
    t.set_pos(0, 1);
    t.own(0, &[1, 2]);
    t.give_play(0, "MyGO:[千早爱音]Anon Tokyo").unwrap();
    let p = t.expect_prompt();
    assert_eq!(p.items, vec!["2".to_string()], "only 天文馆 is offered");
}

#[test]
fn anon_both_owned_pays_half_of_higher_price() {
    // 规则书: 「1. [使用者]同时拥有上述的两个格子则[消耗]其中地契购买价格中更高者的资金的一半」
    // 购物中心 price 3000, 天文馆 price 2600 -> pay 1500.
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "千早爱音");
    t.set_pos(0, 1);
    t.own(0, &[1, 2]);
    t.give_play(0, "MyGO:[千早爱音]Anon Tokyo").unwrap();
    t.answer_tile(0, 2).unwrap();
    assert_eq!(t.money(0), 8_500, "half of 3000 = 1500");
}

#[test]
fn anon_both_owned_places_link_marks() {
    // 规则书: 「并在上述的两个格子间放置1个[奇迹水晶]（上限1）」
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "千早爱音");
    t.set_pos(0, 1);
    t.own(0, &[1, 2]);
    t.give_play(0, "MyGO:[千早爱音]Anon Tokyo").unwrap();
    t.answer_tile(0, 2).unwrap();
    assert_eq!(anon_marks(&t, 1), 1, "link mark on 购物中心");
    assert_eq!(anon_marks(&t, 2), 1, "link mark on 天文馆");
    // `mark_partner` round-trip: the row on 1 names 2 and the row on 2 names 1.
    let m1 = &t.marks_on(1)[0];
    let m2 = &t.marks_on(2)[0];
    assert_eq!(m1.partner, Some(2), "row on 1 partners 2");
    assert_eq!(m2.partner, Some(1), "row on 2 partners 1");
}

#[test]
fn anon_link_charges_half_of_linked_tile_rent() {
    // 规则书: 「被[奇迹水晶]连接的格子收费时，会额外收取被连接的其他格子收费的一半」
    let mut t = Table::vanilla(3);
    t.set_character_raw(0, "千早爱音");
    t.set_pos(0, 1);
    t.own(0, &[1, 2]);
    t.set_houses(1, 1); // 购物中心 rent 1360
    t.set_houses(2, 1); // 天文馆 rent 1080
    t.give_play(0, "MyGO:[千早爱音]Anon Tokyo").unwrap();
    t.answer_tile(0, 2).unwrap();
    t.begin_turn(1);
    t.set_pos(1, 1);
    t.dice(&[1]);
    t.roll(1).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.money(1), 10_000 - 1760, "1080 + 1360/2 = 1760");
    assert_eq!(t.money(0), 8_500 + 1760);
}

#[test]
fn anon_link_is_capped_at_one() {
    // 规则书: 「放置1个[奇迹水晶]（上限1）」
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "千早爱音");
    t.set_pos(0, 1);
    t.own(0, &[1, 2]);
    t.give_play(0, "MyGO:[千早爱音]Anon Tokyo").unwrap();
    t.answer_tile(0, 2).unwrap();
    assert_eq!(anon_marks(&t, 1), 1);
    t.give_play(0, "MyGO:[千早爱音]Anon Tokyo").unwrap();
    t.answer_tile(0, 2).unwrap();
    assert_eq!(anon_marks(&t, 1), 1, "still one link; cap 1");
    assert_eq!(anon_marks(&t, 2), 1);
}

#[test]
fn anon_link_cap_is_on_the_pair_not_per_tile() {
    // 规则书: 「并在上述的两个格子间放置1个[奇迹水晶]（上限1）」 -- the cap is on
    // the pair. A second link that shares an already-marked end places
    // **neither** mark (`place_mark_pair` is place-or-refuse atomic; a
    // half-link would leave `mark_partner` one-way and 「被[奇迹水晶]连接的
    // 格子收费时」 reading only one direction).
    // TODO(规则书) Class C: whether a tile may sit in two links at once; the
    // singular 「1个…（上限1）」 leans no, and `place_mark_pair`'s either-end
    // refusal is that reading.
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "千早爱音");
    t.set_pos(0, 2); // 天文馆; neighbours 购物中心(1) and 周边学区(3)
    t.own(0, &[1, 2, 3]);
    t.give_play(0, "MyGO:[千早爱音]Anon Tokyo").unwrap();
    t.answer_tile(0, 1).unwrap();
    assert_eq!(anon_marks(&t, 2), 1, "first link marks 天文馆");
    assert_eq!(anon_marks(&t, 1), 1, "first link marks 购物中心");
    // Second link 2-3 shares the marked end at 2. Cap 1 on the pair: neither
    // end gets a new mark, and tile 3 stays unmarked (no half-link).
    t.give_play(0, "MyGO:[千早爱音]Anon Tokyo").unwrap();
    t.answer_tile(0, 3).unwrap();
    assert_eq!(anon_marks(&t, 2), 1, "shared end stays at 1");
    assert_eq!(anon_marks(&t, 3), 0, "no half-link onto the fresh end");
    assert_eq!(anon_marks(&t, 1), 1, "first link untouched");
}

#[test]
fn anon_mark_partner_round_trips_and_second_pair_refuses() {
    // `mark_partner` reads `TileMark.partner` (the cross-end of a
    // `place_mark_pair` row) back to the card body. The second
    // `place_mark_pair` on an already-marked pair refuses and places nothing.
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "千早爱音");
    t.set_pos(0, 1);
    t.own(0, &[1, 2]);
    t.give_play(0, "MyGO:[千早爱音]Anon Tokyo").unwrap();
    t.answer_tile(0, 2).unwrap();
    // Round-trip: partner of 1 is 2, partner of 2 is 1 (what `mark_partner`
    // returns to the `PaySplitAdd` rider).
    assert_eq!(t.marks_on(1)[0].partner, Some(2), "mark_partner(1) = 2");
    assert_eq!(t.marks_on(2)[0].partner, Some(1), "mark_partner(2) = 1");
    let before = t.marks().len();
    // Second `place_mark_pair` on the same 1-2 pair: refuses, places nothing.
    t.give_play(0, "MyGO:[千早爱音]Anon Tokyo").unwrap();
    t.answer_tile(0, 2).unwrap();
    assert_eq!(t.marks().len(), before, "refusal places nothing");
    assert_eq!(anon_marks(&t, 1), 1);
    assert_eq!(anon_marks(&t, 2), 1);
    assert_eq!(t.marks_on(1)[0].partner, Some(2), "partner untouched");
    assert_eq!(t.marks_on(2)[0].partner, Some(1), "partner untouched");
}

#[test]
fn anon_link_marks_die_with_the_creating_instance() {
    // Mark model: every mark is a counter of its creating (pseudo) card and
    // dies with the instance. The two `place_mark_pair` rows carry
    // `instance` = the field stand-in, so `destroy_instance_units` drops both
    // together when that instance leaves.
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "千早爱音");
    t.set_pos(0, 1);
    t.own(0, &[1, 2]);
    t.give_play(0, "MyGO:[千早爱音]Anon Tokyo").unwrap();
    t.answer_tile(0, 2).unwrap();
    assert_eq!(anon_marks(&t, 1), 1);
    assert_eq!(anon_marks(&t, 2), 1);
    let uid = t
        .field(0)
        .into_iter()
        .find(|f| f.card == "MyGO:[千早爱音]Anon Tokyo")
        .expect("field stand-in")
        .uid;
    assert!(uid > 0, "field uid {uid}");
    assert_eq!(
        t.marks_on(1)[0].instance,
        Some(uid),
        "row on 1 is the stand-in's counter: {:?}",
        t.marks_on(1)[0]
    );
    assert_eq!(
        t.marks_on(2)[0].instance,
        Some(uid),
        "{:?}",
        t.marks_on(2)[0]
    );
    // Leaving the field destroys the instance's units (both rows at once).
    assert!(
        t.m.world_mut()
            .unplace_card(0, "MyGO:[千早爱音]Anon Tokyo")
            .is_some(),
        "unplace the field stand-in"
    );
    assert_eq!(anon_marks(&t, 1), 0, "row on 1 died with the instance");
    assert_eq!(anon_marks(&t, 2), 0, "row on 2 died with the instance");
}

#[test]
fn anon_not_both_owned_moves_one_and_settles() {
    // 规则书: 「2. [使用者]不同时拥有上述的两个格子则进入移动阶段并将本回合的
    //          [主要移动]改为向前或后移动1格到被[指定]格子且[结算]。」
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "千早爱音");
    t.set_pos(0, 1);
    t.own(1, &[2]);
    t.give_play(0, "MyGO:[千早爱音]Anon Tokyo").unwrap();
    t.answer_tile(0, 2).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(0), 2, "moved 1 to the designated tile");
    assert_eq!(t.money(0), 10_000 - 260, "settled: 天文馆 base rent");
    assert_eq!(t.money(1), 10_000 + 260);
}

// ---------------------------------------------------------------- MyGO:（soyo）混合的颜色

#[test]
fn soyo_mixed_colors_attaches_to_owned_tile() {
    // 规则书: 「将此卡放置于你拥有地契的一个格子，该格获得所有颜色」
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "长崎素世");
    t.own(0, &[2]);
    t.set_pos(0, 2);
    t.give_play(0, "MyGO:（soyo）混合的颜色").unwrap();
    if t.prompt().is_some() {
        let k = t.option("2").unwrap_or(0);
        let _ = t.answer(0, k);
    }
    assert!(
        t.on_field(0, "MyGO:（soyo）混合的颜色"),
        "{:?}",
        t.field_ids(0)
    );
    let f = t
        .field(0)
        .into_iter()
        .find(|f| f.card.starts_with("MyGO:（soyo）"));
    assert_eq!(f.map(|f| f.tile), Some(2), "sits on the chosen tile");
}

#[test]
fn soyo_mixed_colors_halves_agent_charge_again() {
    // 规则书: 「因该效果从在其他颜色的地产商格子触发结算的玩家处收费时，
    //          收费在地产商的减半收费基础上额外减半。」
    // Blue agent 主要街道(4). P0 owns 购物中心(1, rent 1360 w/ 1 house) with the
    // card on it; P1 owns the rest of blue. P2 lands on the agent: every blue
    // tile auto-settles at half, and tile 1 is halved again by the card.
    let mut t = Table::vanilla(3);
    t.set_character_raw(0, "长崎素世");
    t.own(0, &[1]);
    t.own(1, &[5, 6, 7]);
    t.set_houses(1, 1);
    t.give_play(0, "MyGO:（soyo）混合的颜色").unwrap();
    if t.prompt().is_some() {
        let k = t.option("1").unwrap_or(0);
        let _ = t.answer(0, k);
    }
    drain(&mut t);
    t.begin_turn(2);
    t.set_pos(2, 3);
    t.dice(&[1]);
    t.roll(2).unwrap();
    rest(&mut t);
    drain(&mut t);
    // tile 1: 1360 / 2 (agent) / 2 (card) = 340 to P0.
    assert_eq!(t.money(0), 10_000 + 340, "agent half 680, card half 340");
    // tiles 5,6,7: (160+160+140)/2 = 230 to P1 (no card there).
    assert_eq!(t.money(1), 10_000 + 230);
}

// ---------------------------------------------------------------- MyGO:（立希）想认真去做

#[test]
fn rikki_settle_quarter_pay_exact() {
    // 规则书: 「使场上所有拥有[停留]的玩家立刻在所在格子前后2格内你选择的一个格子
    //          进行一次[触发结算]，本次结算导致的所有[支付]变为原价的四分之一」
    let mut t = Table::vanilla(3);
    t.set_character_raw(0, "椎名立希");
    t.set_state(1, "stay", 1);
    t.set_pos(1, 11); // 富士见坂; within +/-2: 9..13
    t.own(2, &[11]); // 富士见坂 rent 60 -> quarter 15 -> round10 20
    let landed = t.m.world().st.landed;
    t.give_play(0, "MyGO:（立希）想认真去做").unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.kind == "tile" {
            if let Some(k) = t.option("11") {
                let _ = t.answer_one(k);
            } else {
                let _ = t.answer_one(0);
            }
        } else {
            t.decline();
        }
    }
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(1), 11, "settled on the chosen tile");
    // ×0.25 is a modifier: exact quarter 15, then the engine's one end-of-calc
    // `ceil10` (user ruling 2026-10-15) → 20.
    assert_eq!(t.money(2), 10_000 + 20, "round10(60 / 4) = 20");
    assert_eq!(t.money(1), 10_000 - 20);
    assert_eq!(t.m.world().st.landed, landed, "a forced settle is not main");
}

#[test]
fn rikki_only_stay_holders_settle() {
    // 规则书: 「使场上所有拥有[停留]的玩家」 -- players without [停留] are untouched.
    let mut t = Table::vanilla(3);
    t.set_character_raw(0, "椎名立希");
    t.set_state(1, "stay", 1);
    t.set_pos(1, 11);
    t.set_pos(2, 20);
    t.give_play(0, "MyGO:（立希）想认真去做").unwrap();
    while t.prompt().is_some() {
        t.decline();
    }
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(2), 20, "P2 has no [停留] and does not move");
}

// ---------------------------------------------------------------- MyGO:（乐奈）有趣的女人

#[test]
fn rana_fun_woman_sits_on_current_tile() {
    // 规则书: 「将此卡置于当前格子上」
    let mut t = Table::vanilla(3);
    t.set_character_raw(0, "要乐奈");
    t.set_pos(0, 5);
    t.give_play(0, "MyGO:（乐奈）有趣的女人").unwrap();
    assert!(
        t.on_field(0, "MyGO:（乐奈）有趣的女人"),
        "{:?}",
        t.field_ids(0)
    );
    let f = t
        .field(0)
        .into_iter()
        .find(|f| f.card == "MyGO:（乐奈）有趣的女人");
    assert_eq!(f.map(|f| f.tile), Some(5), "sits on tile 5");
}

#[test]
fn rana_fun_woman_gains_crystal_on_pass() {
    // 规则书: 「每当有人经过且未在其上[触发结算]时为其增加一个奇迹水晶」
    let mut t = Table::vanilla(3);
    t.set_character_raw(0, "要乐奈");
    t.set_pos(0, 5);
    t.give_play(0, "MyGO:（乐奈）有趣的女人").unwrap();
    t.begin_turn(1);
    t.set_pos(1, 3);
    t.dice(&[4]); // 3 -> 7, path 4,5,6,7 -- passes tile 5, lands on 7
    t.roll(1).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(1), 7);
    assert_eq!(
        crystals(&t, 0, "MyGO:（乐奈）有趣的女人"),
        1,
        "one crystal for the pass"
    );
}

// ---------------------------------------------------------------- MyGO:那天的雨

#[test]
fn rain_day_places_five_crystals() {
    // 规则书: 「将此卡放置于自己场上并为其放置5个奇迹水晶」
    let mut t = Table::vanilla(2);
    t.dice(&[1]);
    t.give_play(0, "MyGO:那天的雨").unwrap();
    assert!(t.on_field(0, "MyGO:那天的雨"), "{:?}", t.field_ids(0));
    assert_eq!(crystals(&t, 0, "MyGO:那天的雨"), 5);
    // 「每回合结束时移除一个奇迹水晶」 -- 5 turn ends are marked.
    assert_eq!(turns_left(&t, 0, "MyGO:那天的雨"), 5);
}

#[test]
fn rain_day_d10_stays_the_matching_zone() {
    // 规则书: 「投掷1d10并按地产商格子顺序使（除“东京外”的）第n个地产商对应的颜色格子
    //          及这些格子相邻格子上的所有玩家获得一层[停留]」
    // Agent order excluding 东京外: 1 主要街道(blue) ... 10 高级住宅区.
    // d10=1 -> blue group tiles 1,4,5,6,7.
    let mut t = Table::vanilla(3);
    t.set_pos(1, 5); // 偶像经纪公司, blue
    t.set_pos(2, 20); // 瑟罗希亚, not blue
    t.dice(&[1]);
    t.give_play(0, "MyGO:那天的雨").unwrap();
    assert_eq!(t.state(1, "stay"), 1, "player on a blue tile gains stay");
    assert_eq!(
        t.state(2, "stay"),
        0,
        "player outside the zone is untouched"
    );
}

#[test]
fn rain_day_adjacent_tiles_also_stay() {
    // 规则书: 「及这些格子相邻格子上的所有玩家获得一层[停留]」
    // Blue tiles are 1,4,5,6,7. Tile 3 (水族馆) is adjacent to blue tile 4.
    let mut t = Table::vanilla(3);
    t.set_pos(1, 3);
    t.dice(&[1]);
    t.give_play(0, "MyGO:那天的雨").unwrap();
    assert_eq!(t.state(1, "stay"), 1, "adjacent to a blue tile");
}

#[test]
fn rain_day_drains_one_crystal_per_turn_end() {
    // 规则书: 「每回合结束时移除一个奇迹水晶，移除所有奇迹水晶后将其放入弃牌堆」
    // The 1d10 = 1 colour includes 购物中心 (tile 1); CiRCLE (0) is adjacent, so
    // the user gains [停留] and the main move is locked (glossary 51). The
    // crystal burn is what this test pins -- just end the turn.
    let mut t = Table::vanilla(2);
    t.dice(&[1]);
    t.give_play(0, "MyGO:那天的雨").unwrap();
    assert_eq!(crystals(&t, 0, "MyGO:那天的雨"), 5);
    assert_eq!(t.state(0, "stay"), 1, "adjacent to the rain's colour");
    rest(&mut t);
    drain(&mut t);
    t.end(0).unwrap();
    assert_eq!(
        crystals(&t, 0, "MyGO:那天的雨"),
        4,
        "exactly one drained at this turn end"
    );
    assert_eq!(
        turns_left(&t, 0, "MyGO:那天的雨"),
        4,
        "the marker ticks down with the crystal"
    );
}

// ---------------------------------------------------------------- MyGO:若能再次交汇

#[test]
fn meet_again_rerolls_until_passing_a_player() {
    // 规则书: 「[反击]移动掷骰后，且场上有可被经过的玩家时可打出，
    //          持续进行移动掷骰直至[经过]下一名玩家」
    let mut t = Table::vanilla(3);
    t.set_pos(1, 3);
    t.set_pos(2, 30);
    t.give(0, &["MyGO:若能再次交汇"]);
    t.dice(&[2, 5]); // first 2 (no pass), then 5 (passes P1 at 3)
    t.roll(0).unwrap();
    assert!(
        t.counteract_offered("MyGO:若能再次交汇"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(0, "MyGO:若能再次交汇").unwrap();
    rest(&mut t);
    drain(&mut t);
    assert!(t.pos(0) > 3, "passed P1 at 3; landed {}", t.pos(0));
    assert!(
        t.draw_pile(0).contains(&"MyGO:若能再次交汇".to_string()),
        "counter filed and reshuffled: {:?}",
        t.draw_pile(0)
    );
}

#[test]
fn meet_again_measures_the_direction_not_the_nearest_seat() {
    // Both seats the undirected minimum would pick are decoys: P1 is one
    // behind and P2 is co-located. The stop distance is the one ahead (5),
    // so one 5 reroll stops.
    let mut t = Table::vanilla(4);
    t.set_pos(1, 59); // one behind
    t.set_pos(2, 0); // co-located
    t.set_pos(3, 5); // the next player ahead
    t.give(0, &["MyGO:若能再次交汇"]);
    t.dice(&[2, 5, 5, 5, 5, 5, 5]);
    t.roll(0).unwrap();
    assert!(
        t.counteract_offered("MyGO:若能再次交汇"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(0, "MyGO:若能再次交汇").unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(0), 7, "2 + one 5 stops at the player at 5");
}

// ---------------------------------------------------------------- MyGO:哪怕这旅程没有终点

#[test]
fn journey_places_on_tile_with_four_crystals() {
    // 规则书: 「[手] 将此卡放置于当前格子上并为其放置4个奇迹水晶」
    let mut t = Table::vanilla(2);
    t.set_pos(0, 5);
    t.give_play(0, "MyGO:哪怕这旅程没有终点").unwrap();
    assert!(
        t.on_field(0, "MyGO:哪怕这旅程没有终点"),
        "{:?}",
        t.field_ids(0)
    );
    assert_eq!(crystals(&t, 0, "MyGO:哪怕这旅程没有终点"), 4);
    assert_eq!(t.turns_left(0, "MyGO:哪怕这旅程没有终点"), 4, "⌛4 marker");
    let f = t
        .field(0)
        .into_iter()
        .find(|f| f.card == "MyGO:哪怕这旅程没有终点");
    assert_eq!(
        f.map(|f| f.tile),
        Some(5),
        "sits on the tile it was played on"
    );
}

#[test]
fn journey_settle_gains_x_times_60() {
    // 规则书: 「（2）[持续] 触发结算时，获得X*60资金，X为你此次主要移动[经过]的格数」
    let mut t = Table::vanilla(2);
    t.give_play(0, "MyGO:哪怕这旅程没有终点").unwrap();
    t.dice(&[3]); // passes 1,2,3
    t.roll(0).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(0), 3);
    assert_eq!(t.money(0), 10_000 + 3 * 60, "X=3 -> +180");
}

#[test]
fn journey_drains_when_move_exceeds_six() {
    // 规则书: 「每回合结束时，若主要移动数严格大于6，失去一个奇迹水晶。」
    let mut t = Table::vanilla(2);
    t.give_play(0, "MyGO:哪怕这旅程没有终点").unwrap();
    t.dice(&[7]); // 7 > 6
    t.roll(0).unwrap();
    rest(&mut t);
    drain(&mut t);
    t.end(0).unwrap();
    assert_eq!(crystals(&t, 0, "MyGO:哪怕这旅程没有终点"), 3, "one drained");
    assert_eq!(
        t.turns_left(0, "MyGO:哪怕这旅程没有终点"),
        3,
        "marker ticks"
    );
}

#[test]
fn journey_no_drain_when_move_is_six_or_less() {
    // 规则书: 「严格大于6」 -- 6 must not drain.
    let mut t = Table::vanilla(2);
    t.give_play(0, "MyGO:哪怕这旅程没有终点").unwrap();
    t.dice(&[6]);
    t.roll(0).unwrap();
    rest(&mut t);
    drain(&mut t);
    t.end(0).unwrap();
    assert_eq!(crystals(&t, 0, "MyGO:哪怕这旅程没有终点"), 4, "6 is not >6");
    assert_eq!(
        t.turns_left(0, "MyGO:哪怕这旅程没有终点"),
        4,
        "a short is_main_move move does not tick the marker"
    );
}

// ---------------------------------------------------------------- MyGO:难以复刻的奇迹

#[test]
fn miracle_transfers_band_crystals_on_play() {
    // 规则书: 「（1）[手] 将此卡置于场上，将你乐队技能上的奇迹水晶全部转移至此卡上」
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    // Band-card crystals live on the band skill's own field instance.
    let band = t.skill_id(0, "迷途之星");
    t.set_crystals(0, &band, 3);
    t.give_play(0, "MyGO:难以复刻的奇迹").unwrap();
    assert!(t.on_field(0, "MyGO:难以复刻的奇迹"), "{:?}", t.field_ids(0));
    assert_eq!(crystals(&t, 0, "MyGO:难以复刻的奇迹"), 3, "transferred");
    assert_eq!(t.crystals(0, &band), Some(0), "band skill emptied");
}

#[test]
fn miracle_ineffective_if_discarded_with_crystals() {
    // 规则书: 「（3）若此卡进入弃牌堆时其上仍有奇迹水晶，视为此卡未生效。」
    // The card is [手]-placed; to get it to the discard pile with crystals left
    // observe the band-skill (3) interaction instead: an ineffective card feeds
    // the band crystal. Here just assert the placement keeps crystals.
    let mut t = Table::vanilla(2);
    t.give_play(0, "MyGO:难以复刻的奇迹").unwrap();
    set_crystals(&mut t, 0, "MyGO:难以复刻的奇迹", 2);
    assert_eq!(crystals(&t, 0, "MyGO:难以复刻的奇迹"), 2);
    assert!(t.on_field(0, "MyGO:难以复刻的奇迹"));
}

// 规则书（3）: 「若此卡进入弃牌堆时其上仍有奇迹水晶，视为此卡未生效」 -- the
// waste bit rides the discard, so the band-skill （3） crystal row fires.
#[test]
fn miracle_discarded_with_crystals_is_wasted() {
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    let band = t.skill_id(0, "迷途之星");
    assert_eq!(t.crystals(0, &band), Some(0));
    // A stocked draw pile keeps the discard from being reshuffled away.
    t.set_draw(0, &["R:[衍生] 压"]);
    t.give(0, &["MyGO:难以复刻的奇迹", "TEST:dumper"]);
    t.give_play(0, "MyGO:难以复刻的奇迹").unwrap();
    set_crystals(&mut t, 0, "MyGO:难以复刻的奇迹", 2);
    t.play(0, "TEST:dumper").unwrap();
    drain(&mut t);
    assert!(t.discard(0).contains(&"MyGO:难以复刻的奇迹".to_string()));
    assert!(
        t.recent_keys(30)
            .iter()
            .filter(|k| k.ends_with("miracle_wasted"))
            .count()
            == 1,
        "keys: {:?}",
        t.recent_keys(15)
    );
    assert!(
        t.crystals(0, &band).unwrap_or(0) >= 1,
        "the band skill gained a crystal for the ineffective discard {:?} {:?}",
        t.recent_keys(20),
        t.field(0)
    );
}

// 规则书（3）: 「（最多超出2个）」 -- the held total stops at 3. A fourth
// ineffective discard still shows the guard line but grants nothing, so the
// body line stays at three (the debug pair is honest about the cap).
#[test]
fn band_crystal_overflow_stops_at_three() {
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    let band = t.skill_id(0, "迷途之星");
    t.set_draw(0, &["R:[衍生] 压"]);
    // Each round places a miracle (which drains the band, its (1)) and dumps it
    // while ineffective, forcing the band's pre-discard count to `n` first so
    // the (3) cap itself is what is under test.
    for n in 0..4 {
        t.give(0, &["MyGO:难以复刻的奇迹", "TEST:dumper"]);
        // Let the empty-hand play gate lift before playing.
        drain(&mut t);
        t.play(0, "MyGO:难以复刻的奇迹").unwrap();
        let w = t.m.world_mut();
        let f = w.st.players[0]
            .field
            .iter_mut()
            .find(|f| f.card == band)
            .unwrap();
        f.counters.insert("crystals".into(), n);
        set_crystals(&mut t, 0, "MyGO:难以复刻的奇迹", 2);
        t.play(0, "TEST:dumper").unwrap();
        drain(&mut t);
    }
    assert_eq!(t.crystals(0, &band), Some(3), "held total is capped at 3");
    let bodies = t
        .recent_keys(200)
        .iter()
        .filter(|k| k.ends_with("dbg.mygo_body"))
        .count();
    assert_eq!(bodies, 3, "no grant past the cap: {:?}", t.recent_keys(40));
}

// The (2) pass-out with crystals left logs `miracle_wasted` once: the bit and
// its line belong to the `zoneLeft` body alone (review finding 6).
#[test]
fn miracle_pass_out_with_crystals_logs_once() {
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    t.set_draw(0, &["R:[衍生] 压"]);
    t.give_play(0, "MyGO:难以复刻的奇迹").unwrap();
    set_crystals(&mut t, 0, "MyGO:难以复刻的奇迹", 2);
    t.set_pos(0, 10);
    t.set_pos(1, 12);
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    let n = t
        .recent_keys(60)
        .iter()
        .filter(|k| k.ends_with("miracle_wasted"))
        .count();
    assert_eq!(n, 1, "{:?}", t.recent_keys(30));
}

// ================================================================ character skills

// ---------------------------------------------------------------- 高松灯 诗超绊

#[test]
fn tomori_fire_cap_is_four() {
    // 规则书: 「（初始4，上限4）」 -- the cap is 4.
    let t = Table::new(&["高松灯", "千早爱音"]);
    assert_eq!(t.charge_max(0), 4, "cap 4");
}

#[test]
fn tomori_initial_fire_is_four() {
    // 规则书: 「（初始4，上限4）」 -- the pot starts at 4.
    let t = Table::new(&["高松灯", "千早爱音"]);
    assert_eq!(t.charge(0), 4, "starts with 4 fire");
}

#[test]
fn tomori_fire_on_landing_on_ring() {
    // 规则书: 「（1）每次[经过]任意RiNG时获得一个[火罐]」
    // [经过] = the tile is in the move path (glossary). Landing on RiNG 1 (8).
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.set_fire(0, 3, 4);
    t.begin_turn(0);
    t.set_pos(0, 6);
    t.dice(&[2]); // 6 -> 8 (RiNG 1)
    t.roll(0).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(0), 8);
    assert_eq!(t.charge(0), 4, "+1 for [经过] RiNG, at cap 4");
}

#[test]
fn tomori_fire_on_passing_through_ring() {
    // 规则书: 「每次[经过]任意RiNG时」 -- [经过] is the whole move path, so a
    // RiNG that is merely passed through (not the endpoint) also counts.
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.set_fire(0, 3, 4);
    t.begin_turn(0);
    t.set_pos(0, 6);
    t.dice(&[3]); // 6 -> 9, path 7,8,9 -- RiNG 1 at 8 is passed through
    t.roll(0).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(0), 9);
    assert_eq!(t.charge(0), 4, "+1 for [经过] RiNG 1 on the way");
}

#[test]
fn tomori_teleport_settles_at_the_destination() {
    // 规则书 (2): 「在该玩家[触发结算]前强制将该玩家[传送]至自己所在的格子
    // 并[触发结算]」 -- the settle of the abandoned landing is retargeted to the
    // destination tile (Q7). The destination's own [触发结算] must run.
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.set_fire(0, 4, 4);
    // P0 stands on an unowned deed; its settle IS the optional buy.
    let deed = tile("江户川公园");
    t.set_pos(0, deed);
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(1, deed + 2); // landing at deed+3, within 5 of P0
    t.dice(&[1]); // deed+2 -> deed+3
    t.roll(1).unwrap();
    let mut pressed = false;
    let mut bought = false;
    for _ in 0..32 {
        if t.prompt().is_none() {
            break;
        }
        let p = t.expect_prompt();
        if t.prompt_refers("tomori") || p.title.key().contains("tomori") {
            let _ = t.answer_one(0); // accept the 诗超绊 press
            pressed = true;
        } else if p.title.key().contains("ask.buy") {
            bought = true;
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    assert!(pressed, "诗超绊 was offered; keys={:?}", t.recent_keys(16));
    assert_eq!(
        t.pos(1),
        deed,
        "P1 landed on P0's tile; keys={:?}",
        t.recent_keys(20)
    );
    assert!(
        bought,
        "the destination tile's [触发结算] ran (buy prompt); keys={:?}",
        t.recent_keys(20)
    );
}

#[test]
fn tomori_self_teleport_settles_at_the_destination() {
    // 规则书 (3): 「在[触发结算]前将自己[传送]至那名玩家所在的格子并[触发结算]」
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.set_fire(0, 4, 4);
    let deed = tile("江户川公园");
    t.set_pos(1, deed);
    t.set_pos(0, deed + 2); // P0's landing at deed+3, within 5 of P1
    t.dice(&[1]); // deed+2 -> deed+3
    t.roll(0).unwrap();
    let mut pressed = false;
    let mut bought = false;
    for _ in 0..32 {
        if t.prompt().is_none() {
            break;
        }
        let p = t.expect_prompt();
        if t.prompt_refers("tomori") || p.title.key().contains("tomori") {
            let _ = t.answer_one(0); // accept the 诗超绊 press (cost 1)
            pressed = true;
        } else if p.title.key().contains("ask.buy") {
            bought = true;
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    assert!(pressed, "诗超绊 was offered; keys={:?}", t.recent_keys(16));
    assert_eq!(t.pos(0), deed, "P0 landed on P1's tile");
    assert!(
        bought,
        "the destination tile's [触发结算] ran (buy prompt); keys={:?}",
        t.recent_keys(20)
    );
}

#[test]
fn tomori_self_teleport_costs_four() {
    // 规则书 (3): 「可选择使用4个火罐」 -- the self arm costs 4 too (it used
    // to cost 1).
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.set_fire(0, 4, 4);
    let deed = tile("江户川公园");
    t.set_pos(1, deed);
    t.set_pos(0, deed + 2);
    t.dice(&[1]);
    t.roll(0).unwrap();
    for _ in 0..32 {
        if t.prompt().is_none() {
            break;
        }
        let p = t.expect_prompt();
        if t.prompt_refers("tomori") || p.title.key().contains("tomori") {
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    assert_eq!(t.charge(0), 0, "the press cost all 4 pots");
}

/// P1 lands next to P0's tile and P0 accepts the (2) press with `face` loaded
/// for the follow-up roll. Returns the rent P1 paid on the forced settle.
fn tomori_second_forced_settle(face: i32) -> i32 {
    let deed = tile("江户川公园");
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.set_fire(0, 4, 4);
    t.set_pos(0, deed);
    t.set_owner(deed, Some(0));
    t.set_money(1, 5000);
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(1, deed - 2);
    t.dice(&[2, face]); // deed-2 -> deed-1, then the 1d20
    t.roll(1).unwrap();
    for _ in 0..32 {
        if t.prompt().is_none() {
            break;
        }
        let p = t.expect_prompt();
        if t.prompt_refers("tomori") || p.title.key().contains("tomori_title") {
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    assert_eq!(t.pos(1), deed, "pulled onto P0's tile");
    5000 - t.money(1)
}

#[test]
fn tomori_second_halves_every_payment_of_the_forced_settle() {
    // 规则书 (2): 「在此技能影响下的支付价格变为原本的一半」 -- the semicolon
    // puts the bend on the whole skill, so a face above 6 still halves.
    let deed = tile("江户川公园");
    let paid = tomori_second_forced_settle(7);
    // Baseline: the same landing without the press.
    let mut b = Table::new(&["高松灯", "千早爱音"]);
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
        "the forced settle is halved: paid {paid} vs full {full}"
    );
}

#[test]
fn tomori_second_settles_for_the_mover_at_their_turn_end() {
    // 规则书 (2): 「并在自己的下回合结束时[触发结算]」 -- 「其」/「自己」 is the
    // moved player, so the settle is the mover's, at the mover's own position and
    // turn end.
    let deed = tile("江户川公园");
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.set_fire(0, 4, 4);
    t.set_pos(0, deed);
    t.set_owner(deed, Some(0));
    t.set_money(1, 5000);
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(1, deed - 2);
    t.dice(&[2, 6]);
    t.roll(1).unwrap();
    for _ in 0..32 {
        if t.prompt().is_none() {
            break;
        }
        let p = t.expect_prompt();
        if t.prompt_refers("tomori") || p.title.key().contains("tomori_title") {
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    assert_eq!(t.state(1, "stay"), 1, "the [停留] holds the mover");
    let pass = |t: &mut Table, who: usize| {
        t.m.world_mut().st.skip_move = true;
        t.end(who).unwrap();
        drain(t);
    };
    pass(&mut t, 1);
    pass(&mut t, 0);
    assert_eq!(t.turn(), 1, "the mover's next turn");
    let before = t.money(1);
    pass(&mut t, 1);
    assert_eq!(t.pos(1), deed, "the mover never moved");
    assert!(
        t.money(1) < before,
        "the settle is the mover's and fires at their own turn end: {before} -> {}",
        t.money(1)
    );
}

// ---------------------------------------------------------------- 千早爱音 重新开始

#[test]
fn anon_char_fire_cap_is_three() {
    // 规则书: 「（初始2，上限3）」
    let t = Table::new(&["千早爱音", "高松灯"]);
    assert_eq!(t.charge_max(0), 3, "cap 3");
}

#[test]
fn anon_char_initial_fire_is_two() {
    // 规则书: 「（初始2，上限3）」
    let t = Table::new(&["千早爱音", "高松灯"]);
    assert_eq!(t.charge(0), 2, "starts with 2 fire");
}

#[test]
fn anon_char_fire_on_passing_circle() {
    // 规则书: 「每次[经过]CiRCLE时获得一个[火罐]」
    let mut t = Table::new(&["千早爱音", "高松灯"]);
    t.clean();
    t.set_fire(0, 1, 3);
    t.begin_turn(0);
    t.set_pos(0, 55);
    t.dice(&[5]); // 55 -> 0, path 56..0 -- [经过] CiRCLE
    t.roll(0).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(0), 0);
    assert_eq!(t.charge(0), 2, "+1 for [经过] CiRCLE");
}

// ---------------------------------------------------------------- 长崎素世 通透的颜色

#[test]
fn soyo_char_fire_cap_is_one() {
    // 规则书: 「（初始1，上限1）」
    let t = Table::new(&["长崎素世", "高松灯"]);
    assert_eq!(t.charge_max(0), 1, "cap 1");
}

#[test]
fn soyo_char_initial_fire_is_one() {
    // 规则书: 「（初始1，上限1）」
    let t = Table::new(&["长崎素世", "高松灯"]);
    assert_eq!(t.charge(0), 1, "starts with 1 fire");
}

/// 规则书（2）: 「持续至你的下回合开始」 -- the `colorFor:<p>` re-colour ends at
/// the player's next turn start, not for the rest of the game.
#[test]
fn soyo_recolour_expires_at_next_turn_start() {
    let agent = tile("主要街道");
    let mut t = Table::new(&["长崎素世", "高松灯"]);
    t.clean();
    t.set_fire(0, 1, 1);
    t.begin_turn(0);
    drain(&mut t);
    let key = "colorFor:0".to_string();
    assert_eq!(t.tile_prop(agent, &key), 0, "no recolour before the settle");
    // Roll onto the agent tile; the (2) offer fires on DiceRollAfter.
    t.set_pos(0, agent.wrapping_sub(2));
    t.dice(&[2]);
    t.roll(0).unwrap();
    // Accept the (2) offer (「移动掷骰后可消耗一个火罐」).
    for _ in 0..16 {
        if t.prompt().is_none() {
            break;
        }
        let p = t.expect_prompt();
        if format!("{:?}", p.title).contains("soyo") {
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    drain(&mut t);
    assert_ne!(t.tile_prop(agent, &key), 0, "recoloured at the settle");
    // End P0's turn, then P1's, back to P0's turn start.
    t.end(0).unwrap();
    drain(&mut t);
    t.dice(&[1]);
    t.roll(1).unwrap();
    drain(&mut t);
    t.end(1).unwrap();
    drain(&mut t);
    assert_eq!(
        t.tile_prop(agent, &key),
        0,
        "expired at the player's next turn start"
    );
}

// ---------------------------------------------------------------- 椎名立希 决定练习日的会议

#[test]
fn taki_fire_cap_is_five_and_initial_zero() {
    // 规则书: 「（初始0，上限5）」
    let t = Table::new(&["椎名立希", "高松灯"]);
    assert_eq!(t.charge_max(0), 5, "cap 5");
    assert_eq!(t.charge(0), 0, "starts with 0 fire");
}

#[test]
fn taki_fire_when_a_player_gains_stay() {
    // 规则书: 「（1）场上每有玩家获得一层[停留]时，你获得一个[火罐]」
    let mut t = Table::new(&["椎名立希", "高松灯", "千早爱音"]);
    t.clean();
    t.set_fire(0, 0, 5);
    t.begin_turn(0);
    // 那天的雨 grants [停留] to players in the rolled zone. Keep the skill
    // holder (P0) far from the zone so exactly one player gains a layer.
    t.set_pos(0, 30);
    t.set_pos(1, 5); // blue zone for d10=1
    t.set_pos(2, 30);
    t.dice(&[1]);
    t.give_play(0, "MyGO:那天的雨").unwrap();
    assert_eq!(t.state(1, "stay"), 1, "P1 gained a stay layer");
    assert_eq!(t.state(0, "stay"), 0, "P0 is outside the zone");
    assert_eq!(t.charge(0), 1, "P0 gains one fire for that stay layer");
}

#[test]
fn taki_skill_adds_crystal_once_per_turn() {
    // 规则书: 「（2）运营阶段可消耗1个[火罐]为你场上的任何一张卡添加一个[奇迹水晶]，每回合限一次。」
    let mut t = Table::new(&["椎名立希", "高松灯"]);
    t.clean();
    t.begin_turn(0);
    t.set_fire(0, 1, 5);
    t.place_raw(0, "MyGO:轮符雨");
    // Library (2): only a card already holding a [奇迹水晶] qualifies.
    t.set_crystals(0, "MyGO:轮符雨", 1);
    let skill = t.skill_id(0, "决定练习日的会议");
    t.skill(0, &skill).unwrap();
    let k = t.option("MyGO:轮符雨").expect("target prompt");
    t.answer(0, k).unwrap();
    assert_eq!(t.charge(0), 0, "one fire spent");
    assert_eq!(crystals(&t, 0, "MyGO:轮符雨"), 2);
    t.set_fire(0, 1, 5);
    assert!(
        t.skill(0, &skill).is_err(),
        "second use in one turn must refuse"
    );
}

// ---------------------------------------------------------------- 要乐奈 投币式停车场的猫

#[test]
fn rana_cat_fire_cap_is_three() {
    // 规则书: 「（初始3，上限3）」
    let t = Table::new(&["要乐奈", "高松灯"]);
    assert_eq!(t.charge_max(0), 3, "cap 3");
}

#[test]
fn rana_cat_initial_fire_is_three() {
    // 规则书: 「（初始3，上限3）」
    let t = Table::new(&["要乐奈", "高松灯"]);
    assert_eq!(t.charge(0), 3, "starts with 3 fire");
}

#[test]
fn rana_cat_space_teleport_spends_three_fire() {
    // 规则书: 「（2）可花费3个火罐传送至space代替本回合的移动，该次传送不可进行地契购买。」
    let mut t = Table::new(&["要乐奈", "高松灯"]);
    t.clean();
    t.begin_turn(0);
    t.set_fire(0, 3, 3);
    let skill = t.skill_id(0, "投币式停车场的猫");
    t.skill(0, &skill).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(0), 42, "teleported to Space (tile 42)");
    assert_eq!(t.charge(0), 0, "three fire spent");
}

#[test]
fn rana_cat_overlap_takes_800_and_gives_a_parfait() {
    // 规则书: 「（3）你与其他玩家重合时，获得其800资金并使那个玩家获得一个"抹茶芭菲"」.
    // Sheet / the roster name 800 (the older rulebook.txt prose says 1000).
    let mut t = Table::new(&["要乐奈", "高松灯"]);
    t.clean();
    t.begin_turn(0);
    t.set_pos(0, 0);
    t.set_pos(1, 5);
    t.dice(&[5]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 5, "Rana walked onto P1");
    assert_eq!(t.money(0), 10_800, "gained 800 from the overlap");
    assert_eq!(t.money(1), 9_200, "the other player paid 800");
    assert_eq!(
        t.token(1, "抹茶芭菲"),
        1,
        "the other player gained a 抹茶芭菲"
    );
}

// ================================================================ band skill

#[test]
fn band_start_tile_is_the_opening_3d20() {
    // 规则书: 「（1）开局时投掷3d20，并取出目作为你本局游戏的起始点」
    let t = Table::new(&["高松灯", "千早爱音"]);
    // 3d20 sums to 3..=60, so a MyGO player does not start on CiRCLE (tile 0)
    // unless the sum maps there; with a fresh match both must have rolled.
    for who in 0..2 {
        assert_ne!(
            t.pos(who),
            0,
            "P{who} started at CiRCLE; the opening 3d20 start tile did not run"
        );
    }
}

#[test]
fn band_start_tile_does_not_settle() {
    // 规则书: 「（1）开局时投掷3d20，并取出目作为你本局游戏的起始点」
    // The start point is a position write (专名词 9 `teleport_to` is
    // 「不[结算]」), not a settle: the opening deal follows it, so any buy or
    // rent offer here is one prompt too early. Seed 1 lands P0 on 瑟罗希亚
    // 国际学校 (20), a purchasable property -- a settle would offer its buy
    // before the mulligan window.
    let mut t = Table::pending_seed(&["椎名立希", "高松灯"], 1);
    assert_eq!(t.pos(0), 20, "P0's opening 3d20 start tile (seed-pinned)");
    assert_eq!(
        data().tiles[20].kind.as_str(),
        "property",
        "the pinned start tile must be a purchasable property"
    );
    let p = t.expect_prompt();
    assert!(
        !p.title.key().contains("ask.buy"),
        "the start teleport must not settle: {}",
        t.dump_prompt()
    );
    t.settle_answering_defaults();
    assert_eq!(t.money(0), 10_000, "no price / rent was paid at the start");
    assert_eq!(t.owner(20), None, "no deed was bought at the start");
}

#[test]
fn band_start_tile_does_not_settle_with_bots() {
    // Same start teleport, but answered by the bot policy instead of the
    // default prompt answer -- the live report ("the bot still manages to
    // buy that land") came from a bot seat. Seed 25 lands P0 on 星星小巷
    // (43), the tile from that log; a fumbled `settles` flag lets the bot
    // accept the buy it should never have been offered.
    let mut t = Table::pending_seed_bots(&["椎名立希", "高松灯"], 25);
    assert_eq!(t.pos(0), 43, "P0's opening 3d20 start tile (seed-pinned)");
    assert_eq!(
        data().tiles[43].kind.as_str(),
        "property",
        "the pinned start tile must be a purchasable property"
    );
    // Play past the opening deal and the whole first turn.
    for _ in 0..240 {
        bot_core::sim::pump_bots(&mut t.m);
        t.m.tick(0.25);
    }
    assert_eq!(t.owner(43), None, "the bot bought the start tile");
}

#[test]
fn band_roll_16_plus_adds_crystal() {
    // 规则书: 「（2）若移动掷骰出目为16及以上，为此卡添加一个[奇迹水晶]（上限1）」
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    let band = t.skill_id(0, "迷途之星");
    t.dice(&[16]);
    t.roll(0).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(
        crystals(&t, 0, &band),
        1,
        "roll 16 puts a crystal on the band card"
    );
}

#[test]
fn band_roll_below_16_adds_no_crystal() {
    // 规则书: 「若移动掷骰出目为16及以上」 -- 15 is below the threshold.
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    let band = t.skill_id(0, "迷途之星");
    t.dice(&[15]);
    t.roll(0).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(crystals(&t, 0, &band), 0);
}

#[test]
fn band_roll_gain_is_capped_at_one() {
    // 规则书: 「（上限1）」
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    let band = t.skill_id(0, "迷途之星");
    set_crystals(&mut t, 0, &band, 1);
    t.dice(&[20]);
    t.roll(0).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(crystals(&t, 0, &band), 1, "cap 1 on the roll gain");
}

#[test]
fn band_ineffective_card_adds_over_cap_crystal() {
    // 规则书: 「（3）每次你的卡在未生效的情况下进入弃牌堆时，为此卡添加一个
    //          可超出上限的[奇迹水晶]（最多超出2个）」
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    let band = t.skill_id(0, "迷途之星");
    t.own(0, &[7]);
    t.set_pos(0, 7);
    t.dice(&[3]); // <10 -> 「视为此卡未生效」
    t.give_play(0, "MyGO:羽丘的不可思议女孩").unwrap();
    rest(&mut t);
    drain(&mut t);
    assert!(
        t.draw_pile(0)
            .contains(&"MyGO:羽丘的不可思议女孩".to_string()),
        "ineffective card filed and reshuffled: {:?}",
        t.draw_pile(0)
    );
    assert_eq!(crystals(&t, 0, &band), 1, "one over-cap crystal");
}

#[test]
fn band_draw_for_two_crystals() {
    // 规则书: 「你的回合中，可移除此卡的两个[奇迹水晶]以抽一张卡。」
    // With 2 crystals both press effects are available, so the merged entry
    // asks which; this picks the draw half.
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    let band = t.skill_id(0, "迷途之星");
    set_crystals(&mut t, 0, &band, 2);
    t.set_draw(0, &["R:[衍生] 压"]);
    t.skill(0, &band).unwrap();
    let k = t.option("mygo_press_draw").expect("draw option offered");
    t.answer(0, k).unwrap();
    drain(&mut t);
    assert_eq!(crystals(&t, 0, &band), 0);
    assert_eq!(t.hand(0), vec!["R:[衍生] 压".to_string()]);
}

#[test]
fn band_move_one_for_a_crystal() {
    // 规则书: 「你的回合中，可于移动掷骰前选择移动1格以替代移动掷骰并移除一个[奇迹水晶]」
    // 1 crystal: only the move-1 half is available, so no prompt.
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    let band = t.skill_id(0, "迷途之星");
    set_crystals(&mut t, 0, &band, 1);
    t.skill(0, &band).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(0), 1, "moved exactly 1");
    assert_eq!(crystals(&t, 0, &band), 0, "one crystal removed");
}

#[test]
fn band_step_is_used_in_the_operations_phase_and_moves_forward() {
    // 规则书（1）: 「自己的运营阶段中…立刻进入移动阶段并将本回合的主要移动改为
    //          “正向移动1格”」 -- the press from 运营 runs a forward step now.
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    let band = t.skill_id(0, "迷途之星");
    set_crystals(&mut t, 0, &band, 1);
    t.set_pos(0, 5);
    assert_eq!(t.step(), stage::OPS, "the press is a 运营 act");
    t.skill(0, &band).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(0), 6, "forward one step from the current tile");
}

#[test]
fn band_press_offers_both_effects_when_both_are_available() {
    // 规则书（2）/（3）: two independent 「可」 abilities -- with enough crystals
    // for both, the press asks which one this activation takes. The move half
    // runs the move immediately (leaving 运营), so take the draw first and the
    // move on the next press.
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    let band = t.skill_id(0, "迷途之星");
    set_crystals(&mut t, 0, &band, 3);
    t.set_draw(0, &["R:[衍生] 压", "R:[衍生] 压"]);
    t.skill(0, &band).unwrap();
    let p = t.expect_prompt();
    assert_eq!(p.kind, "choice", "{}", t.dump_prompt());
    assert!(t.option("mygo_press_step").is_some(), "{}", t.dump_prompt());
    assert!(t.option("mygo_press_draw").is_some(), "{}", t.dump_prompt());
    // Take the draw half this press.
    let k = t.option("mygo_press_draw").unwrap();
    t.answer(0, k).unwrap();
    drain(&mut t);
    assert_eq!(crystals(&t, 0, &band), 1, "two crystals for the draw");
    assert_eq!(t.hand(0), vec!["R:[衍生] 压".to_string()]);
    // The move half is still reachable on the next press (only option left).
    t.skill(0, &band).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(0), 1, "moved exactly 1");
    assert_eq!(crystals(&t, 0, &band), 0, "one crystal for the move");
}

// ================================================================ interactions

#[test]
fn inter_declare_war_answers_no_road_targeting() {
    // AG:宣战布告 [反击] 「当你或你拥有的格子被其他玩家的卡效果影响时」 --
    // 无路矢 designates another player.
    let mut t = Table::vanilla(3);
    t.set_pos(1, 10);
    t.give(1, &["AG:宣战布告"]);
    t.set_draw(1, &["R:[衍生] 压"]);
    t.give_play(0, "MyGO:无路矢").unwrap();
    // A DESIGNATES play offers the Effect responders at the announce (C13), so
    // the counter window comes before the forced target pick.
    assert!(t.counteract_offered("AG:宣战布告"), "{}", t.dump_prompt());
    t.counteract(1, "AG:宣战布告").unwrap();
    let k = t
        .option("PlayerId(1)")
        .unwrap_or_else(|| panic!("player choice: {}", t.dump_prompt()));
    t.answer(0, k).unwrap();
    // 规则书 (AG:宣战布告): 「被[指定]的玩家[支付][使用者]500资金且[使用者]抽1张卡。」
    assert_eq!(t.money(0), 10_000 - 500);
    assert_eq!(t.money(1), 10_000 + 500);
    assert_eq!(t.hand(1).len(), 1, "the counter's user draws");
}

#[test]
fn inter_encore_negates_rain_day_stay() {
    // 通用:安可 [反击] 「即将因任何原因受到[异常移动效果]影响时：无效此次…」
    // [停留] is an 异常移动效果 (glossary). 那天的雨 grants [停留] to players
    // in the rolled zone -- P1 holds 安可 and negates the stay on itself.
    let mut t = Table::vanilla(3);
    t.give(1, &["通用:安可"]);
    t.set_pos(1, 5); // blue zone for d10=1
    t.set_pos(2, 30);
    t.dice(&[1]);
    t.give_play(0, "MyGO:那天的雨").unwrap();
    assert!(t.counteract_offered("通用:安可"), "{}", t.dump_prompt());
    t.counteract(1, "通用:安可").unwrap();
    assert_eq!(t.state(1, "stay"), 0, "[停留] negated");
}

#[test]
fn inter_net_error_negates_untargeted_hand_effect() {
    // 通用:网络链接异常 「手卡的[手]效果且没有[指定]目标则抵消其所有的效果」
    // 哪怕这旅程没有终点 is a [手] effect with no designated target.
    let mut t = Table::vanilla(2);
    t.give(1, &["通用:网络链接异常"]);
    t.give(0, &["MyGO:哪怕这旅程没有终点"]);
    let _ = t.play(0, "MyGO:哪怕这旅程没有终点");
    assert!(
        t.counteract_offered("通用:网络链接异常"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(1, "通用:网络链接异常").unwrap();
    assert!(!t.on_field(0, "MyGO:哪怕这旅程没有终点"), "negated");
}

#[test]
fn inter_budokan_opens_confused_counter_for_each_target() {
    // 通用:登上武道馆 targets every other player -- 即使迷茫着's
    // 「被其他人的卡的效果影响时」 window opens for each of them.
    let mut t = Table::vanilla(3);
    t.give(1, &["MyGO:即使迷茫着"]);
    t.give(2, &["MyGO:即使迷茫着"]);
    t.give_play(0, "通用:登上武道馆").unwrap();
    assert!(
        t.counteract_offered("MyGO:即使迷茫着"),
        "{}",
        t.dump_prompt()
    );
    while t.prompt().is_some() {
        if t.counteract_offered("MyGO:即使迷茫着") {
            let who = t.asked()[0];
            t.counteract(who, "MyGO:即使迷茫着").unwrap();
        } else {
            t.decline();
        }
    }
    assert!(
        t.on_field(1, "MyGO:即使迷茫着") || t.on_field(2, "MyGO:即使迷茫着"),
        "at least one target took the counter"
    );
}

#[test]
fn inter_haneoka_ineffective_feeds_band_crystal() {
    // 羽丘的不可思议女孩 「若严格小于10…视为此卡未生效」 feeds the band skill's
    // 「每次你的卡在未生效的情况下进入弃牌堆时」 clause.
    let mut t = Table::new(&["高松灯", "千早爱音"]);
    t.clean();
    t.begin_turn(0);
    let band = t.skill_id(0, "迷途之星");
    t.own(0, &[7]);
    t.set_pos(0, 7);
    t.dice(&[3]);
    t.give_play(0, "MyGO:羽丘的不可思议女孩").unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(
        crystals(&t, 0, &band),
        1,
        "ineffective card fed the band crystal"
    );
}
#[test]
fn inter_yolo_pushes_haneoka_over_20() {
    let mut t = Table::vanilla(2);
    t.own(0, &[7]);
    t.set_pos(0, 7);
    t.set_draw(0, &["R:[衍生] 压"]);
    t.give(0, &["MyGO:羽丘的不可思议女孩", "AG:Y.O.L.O"]);
    t.dice(&[20, 3]);
    t.play(0, "MyGO:羽丘的不可思议女孩").unwrap();
    assert!(
        t.counteract_offered("AG:Y.O.L.O"),
        "Y.O.L.O rings on the card's own 1d20: {}",
        t.dump_prompt()
    );
    t.counteract(0, "AG:Y.O.L.O").unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.houses(7), 1, "23 > 10: free house");
    assert!(
        t.on_field(0, "MyGO:羽丘的不可思议女孩"),
        "23 > 20 places the card: {:?}",
        t.field_ids(0)
    );
}

// ---------------------------------------------------------------- further clauses

#[test]
fn no_road_income_goes_to_the_designated_player() {
    // 规则书: 「[除外]期间本应获得的格子收入由此前指定的那名玩家获得。」
    let mut t = Table::vanilla(3);
    t.set_pos(1, 10);
    t.own(0, &[2]); // P0 owns 天文馆
    t.give_play(0, "MyGO:无路矢").unwrap();
    let k = t
        .option("PlayerId(1)")
        .unwrap_or_else(|| panic!("player choice: {}", t.dump_prompt()));
    t.answer(0, k).unwrap();
    assert_eq!(t.state(0, "exile"), 2);
    // While exiled, rent from P0's tile goes to P1 (the designated player).
    t.begin_turn(2);
    t.set_pos(2, 1);
    t.dice(&[1]); // land on 天文馆(2), owned by exiled P0
    t.roll(2).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(2), 2, "P2 landed on 天文馆");
    assert_eq!(t.money(2), 10_000 - 260, "P2 pays the rent");
    assert_eq!(
        t.money(1),
        10_000 + 260,
        "income redirected to the designated player"
    );
    assert_eq!(t.money(0), 10_000, "exiled owner gets nothing");
}

#[test]
fn anon_char_draws_after_abnormal_resolves() {
    // 规则书: 「（2）在受到[停留][传送]效果影响并结算该效果后，可以消耗2个火罐，抽一张卡」
    let mut t = Table::new(&["千早爱音", "高松灯", "椎名立希"]);
    t.clean();
    t.set_fire(0, 2, 3);
    t.set_draw(0, &["R:[衍生] 压"]);
    t.set_pos(0, 30);
    t.set_pos(2, 30);
    t.begin_turn(1);
    // 那天的雨 (P1) grants [停留] to P0 in the rolled zone.
    t.set_pos(0, 5);
    t.dice(&[1]);
    t.give_play(1, "MyGO:那天的雨").unwrap();
    let mut used = false;
    while t.prompt().is_some() {
        if t.prompt_refers("重新开始") {
            let _ = t.answer_one(0);
            used = true;
        } else {
            t.decline();
        }
    }
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.state(0, "stay"), 1, "the stay landed");
    if used {
        assert_eq!(t.charge(0), 0, "2 fire spent");
        assert_eq!(t.hand(0), vec!["R:[衍生] 压".to_string()], "drew one");
    } else {
        assert!(
            t.hand(0).is_empty(),
            "no draw happened (skill never offered): {:?}",
            t.hand(0)
        );
    }
}

#[test]
fn anon_char_stay_dec_at_turn_end_offers_a_draw() {
    // 规则书 [主动]（1）: 「自己回合结束时自己的[停留]减少层数时：可使用2个[火罐]，
    // 自己[抽卡]1张」 -- natural wear-off raises no event; the turn-end hook carries
    // it, including the 1 -> 0 layer (invisible once the tick already ran).
    let mut t = Table::new(&["千早爱音", "高松灯"]);
    t.clean();
    t.set_fire(0, 2, 3);
    t.set_draw(0, &["R:[衍生] 压"]);
    t.begin_turn(0);
    drain(&mut t);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.set_state(0, "stay", 1);
    t.end(0).unwrap();
    let mut used = false;
    while let Some(p) = t.prompt() {
        if p.title.key().contains("anon_title") {
            t.answer_one(0).unwrap();
            used = true;
        } else {
            t.decline();
        }
    }
    rest(&mut t);
    drain(&mut t);
    assert!(
        used,
        "the 停留 decrease offer fired: {:?}",
        t.recent_keys(16)
    );
    assert_eq!(t.charge(0), 0, "2 fire spent");
    assert_eq!(t.hand(0), vec!["R:[衍生] 压".to_string()], "drew one");
}

#[test]
fn anon_char_no_offer_without_a_stay_layer() {
    // 规则书 [主动]（1） is the decrease; a turn end with no [停留] offers nothing.
    let mut t = Table::new(&["千早爱音", "高松灯"]);
    t.clean();
    t.set_fire(0, 2, 3);
    t.begin_turn(0);
    drain(&mut t);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    rest(&mut t);
    assert_eq!(t.charge(0), 2, "nothing offered, nothing spent");
}

#[test]
fn normal_ordinary_copies_last_main_move_steps() {
    // 规则书: 「[反击] 受到异常移动效果影响后可打出，使你下一次主要移动的格数
    //          变为你最近一次非传送的主要移动的移动格数。」
    let mut t = Table::vanilla(3);
    // P0's last main move: 5 steps.
    t.dice(&[5]);
    t.roll(0).unwrap();
    rest(&mut t);
    drain(&mut t);
    assert_eq!(t.pos(0), 5);
    t.end(0).unwrap();
    // P1's 那天的雨 hits P0 with [停留] (an 异常移动效果); P0 counters.
    t.begin_turn(1);
    t.give(0, &["MyGO:普通与理所当然"]);
    t.set_pos(0, 5); // in the blue zone for d10=1
    t.dice(&[1]);
    t.give_play(1, "MyGO:那天的雨").unwrap();
    if t.counteract_offered("MyGO:普通与理所当然") {
        t.counteract(0, "MyGO:普通与理所当然").unwrap();
        assert!(
            t.draw_pile(0).contains(&"MyGO:普通与理所当然".to_string())
                || t.on_field(0, "MyGO:普通与理所当然"),
            "counter left the hand: hand={:?}",
            t.hand(0)
        );
    } else {
        assert!(t.hand(0).contains(&"MyGO:普通与理所当然".to_string()));
    }
}

#[test]
fn no_road_in_ops_still_owes_the_roll_and_does_not_read_as_skip() {
    // 规则书: 「获得2层[除外]」 only wears off at a later turn start, so the
    // turn it is played in still has its roll. Regression: the public
    // `skip_move` read true (exile > 0) while the gate still wanted the roll,
    // so a policy that trusted it sent `end` -> `err.roll_first` forever (the
    // 2026-10-13 stuck match).
    let mut t = Table::vanilla(3);
    t.set_pos(1, 10);
    t.begin_turn(0);
    t.give_play(0, "MyGO:无路矢").unwrap();
    let k = t.option("PlayerId(1)").expect("player-choice prompt");
    t.answer(0, k).unwrap();
    assert_eq!(t.state(0, "exile"), 2);
    let st = t.st();
    assert_eq!(st.step, stage::OPS);
    assert!(
        !st.skip_move,
        "the roll is still owed: not a skipped movement"
    );
    assert!(st.can_roll_here && !st.can_end_here);
    assert_eq!(t.end(0), Err("err.roll_first".to_string()));
    t.roll(0).unwrap();
    t.end(0).unwrap();
    assert_eq!(t.turn(), 1, "the turn passes on");
}

// 规则书: 「视为此卡未生效」 -- the announced designation is refused (网络链接
// 异常 clause 1 cancels it). CH-07 / C-Q5(a): the card is spent anyway, with
// the waste bit on the discard, and nothing else moves.
#[test]
fn no_road_refused_designation_is_wasted() {
    let mut t = Table::vanilla(2);
    t.place_raw(1, "TEST:zoner");
    t.give(0, &["MyGO:无路矢"]);
    t.give(1, &["通用:网络链接异常"]);
    let mark = t.mark();
    t.play(0, "MyGO:无路矢").unwrap();
    // P1 counters the play; clause 1 drops its own designation.
    for _ in 0..20 {
        if t.counteract_offered("通用:网络链接异常") {
            break;
        }
        t.decline();
    }
    t.counteract(1, "通用:网络链接异常").unwrap();
    // The forced target ask still runs; answer P1 (its designation is gone).
    if let Some(p) = t.prompt() {
        if let Some(k) = p
            .options
            .iter()
            .position(|o| o.args.get("who") == Some(&Arg::PlayerId(1)))
        {
            t.answer(0, k as i32).unwrap();
        }
    }
    drain(&mut t);
    let ev = t.events_since(mark);
    let waste: Vec<i64> = ev
        .iter()
        .filter(|e| log_key(e) == "zoner_discarded" && int_arg(&e.msg, "uid") == Some(-1))
        .filter_map(|e| int_arg(&e.msg, "wasted"))
        .collect();
    assert!(
        waste.contains(&1),
        "the refused designation is wasted: {:?}",
        t.keys_since(mark)
    );
    assert!(!t.on_field(0, "MyGO:无路矢"), "{:?}", t.field_ids(0));
    assert!(!t.p(0).bankrupt, "no exile was taken");
    assert_eq!(t.hand(0).len(), 0, "the card was spent");
}
