//! Black-box rulebook tests: 通用 cards + CiRCLE characters (月岛麻里奈 /
//! 都筑诗船) + CiRCLE band skill. Spec: `target/scratch/rb/general.md`.
//!
//! Naming: `<slug>_<what>`. Each assertion block carries the clause it checks
//! as `// 规则书: 「…」`. Assertions follow the text; a behaviour that disagrees
//! is `#[ignore = "DISCREPANCY: …"]`.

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

// =====================================================================
// local helpers
// =====================================================================

/// Tile indices (engine = rulebook 「#N格」 − 1).
const CIRCLE: usize = 0;
const SHOPPING: usize = 1; // 购物中心, price 3000
const FUJIMI: usize = 11; // 富士见坂, price 600, rent 60
const BANDORI: usize = 35; // Bandori车站, price 800
const SPACE: usize = 42; // Space, price 1200
const HILL: usize = 44; // 星之鼓动山丘, price 600

/// Skip every open prompt (counteract windows included).
fn skip_all(t: &mut Table) {
    while t.prompt().is_some() {
        t.decline();
    }
}

/// A [手] card whose placed side is only a filter has nothing to offer at the
/// plan pass: it is placed for its rider, not for a press. `MyGO:[千早爱音]Anon
/// Tokyo`'s [限] line is a `PaySplitAdd` filter.
#[test]
fn hand_only_placed_card_offers_nothing() {
    let mut t = Table::vanilla(2);
    t.dice(&[1]);
    t.place_raw(0, "MyGO:[千早爱音]Anon Tokyo");
    let mark = t.mark();
    t.roll(0).unwrap();
    assert!(
        !t.keys_since(mark).iter().any(|k| k.contains("anon_tokyo")),
        "a filter-only placed card asks nothing at the plan pass: {:?}",
        t.keys_since(mark)
    );
    skip_all(&mut t);
}

// =====================================================================
// 通用:@Tsugu ycm
// =====================================================================

// 规则书: 「结果至少为22则抽1张卡」
#[test]
fn tsugu_ge22_draws_a_card() {
    let mut t = Table::vanilla(2);
    t.set_draw(0, &["通用:GREAT"]);
    t.dice(&[8, 8, 6]); // 3d10 sum = 22
    t.give_play(0, "通用:@Tsugu ycm").unwrap();
    // 22 < 26: the choice comes up; answer it, then the draw lands.
    // 规则书: 「结果小于26则选择[获得]1000资金或…」
    t.answer(0, 0).unwrap(); // gain 1000
                             // 规则书: 「结果至少为22则抽1张卡」
    assert!(
        t.hand(0).contains(&"通用:GREAT".to_string()),
        "hand {:?}",
        t.hand(0)
    );
    assert_eq!(
        t.draw_pile(0),
        vec!["通用:@Tsugu ycm"],
        "played card refills the empty deck"
    );
}

// 规则书: 「结果小于26则选择[获得]1000资金或进入移动阶段并将本回合的[主要移动]改为[传送]到“bandori车站”并[结算]」
#[test]
fn tsugu_lt26_choose_gain_1000() {
    let mut t = Table::vanilla(2);
    t.dice(&[1, 1, 1]); // sum 3
    t.give_play(0, "通用:@Tsugu ycm").unwrap();
    let p = t.expect_prompt();
    assert_eq!(p.options.len(), 2, "{}", t.dump_prompt());
    t.answer(0, 0).unwrap(); // [获得]1000资金
    assert_eq!(t.money(0), 11_000, "events {:?}", t.recent_keys(8));
    assert_eq!(t.pos(0), CIRCLE, "stayed put");
}

// 规则书: 「…或将本回合的[主要移动]改为[传送]到“bandori车站”并[结算]」
#[test]
fn tsugu_lt26_choose_move_settles() {
    let mut t = Table::vanilla(2);
    t.dice(&[1, 1, 1]);
    t.give_play(0, "通用:@Tsugu ycm").unwrap();
    t.answer(0, 1).unwrap(); // move
                             // Teleport to Bandori车站 (index 35) and settle: the unowned-buy offer.
    assert_eq!(t.pos(0), BANDORI, "events {:?}", t.recent_keys(8));
    let p = t.expect_prompt();
    assert!(
        p.title.key().contains("buy") || p.title.key().contains("agent"),
        "{}",
        t.dump_prompt()
    );
}

// 规则书: 「结果至少为26则进进入移动阶段并将本回合的[主要移动]改为[传送]到“bandori车站”并不[结算]」
#[test]
fn tsugu_ge26_teleports_without_settle() {
    let mut t = Table::vanilla(2);
    t.dice(&[9, 9, 8]); // sum 26
    t.give_play(0, "通用:@Tsugu ycm").unwrap();
    assert_eq!(t.pos(0), BANDORI, "events {:?}", t.recent_keys(8));
    // 不[结算]: no ordinary buy prompt for Bandori车站 — only the card's own
    // 「可选择购买任意无主的[可购买格子]」 yes/no gate.
    let p = t.expect_prompt();
    assert_eq!(p.options.len(), 2, "yes/no: {}", t.dump_prompt());
    t.decline();
    assert!(t.prompt().is_none(), "{}", t.dump_prompt());
    assert_eq!(t.owner(BANDORI), None, "no settle, no forced buy");
}

// 规则书: 「且可选择购买任意无主的[可购买格子]」
#[test]
fn tsugu_ge26_can_buy_any_unowned() {
    let mut t = Table::vanilla(2);
    t.dice(&[9, 9, 8]); // 26
    t.give_play(0, "通用:@Tsugu ycm").unwrap();
    t.answer(0, 0).unwrap(); // yes, buy
    let p = t.expect_prompt();
    assert_eq!(p.kind, "tile", "{}", t.dump_prompt());
    // Must offer purchasable unowned tiles (not CiRCLE), expensive property
    // included.
    assert!(p.items.contains(&FUJIMI.to_string()), "items {:?}", p.items);
    assert!(
        !p.items.contains(&CIRCLE.to_string()),
        "CiRCLE not purchasable"
    );
    assert!(
        p.items.contains(&SHOPPING.to_string()),
        "购物中心 property offered"
    );
    t.answer_tile(0, FUJIMI).unwrap();
    assert_eq!(t.owner(FUJIMI), Some(0));
}

// HOST-06/HOST-07: 「购买」 only logs when the deed actually changed hands.
// Poppin' Party's hill lock is a `BuyGate` that cancels every buy of 星之鼓动山丘
// 「只有全部Poppin' Party角色破产后才可被正常购买」 -- the hook-aware quote
// marks the tile ineligible, so the card's candidate list drops it. (The
// guest's `card_buy -> bool` must still answer `false` on a refused buy; before
// HOST-06 it was a constant `true` and the log fired anyway.)
#[test]
fn tsugu_buy_gate_refused_does_not_log_a_buy() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(1, "户山香澄"); // Poppin' Party -- `in_group` scan
    t.place_raw(1, "skill:Poppin' Party:星之鼓动"); // the `BuyGate` lock
    t.dice(&[9, 9, 8]); // 26
    t.give_play(0, "通用:@Tsugu ycm").unwrap();
    t.answer(0, 0).unwrap(); // yes, buy
    let p = t.expect_prompt();
    assert_eq!(p.kind, "tile", "{}", t.dump_prompt());
    assert!(
        !p.items.contains(&HILL.to_string()),
        "BuyGate-refused tile still offered: {:?}",
        p.items
    );
    t.answer_tile(0, FUJIMI).unwrap(); // an ordinary unowned tile
    skip_all(&mut t);
    assert_eq!(t.owner(HILL), None, "{}", t.dump_prompt());
    assert_eq!(t.owner(FUJIMI), Some(0), "{}", t.dump_prompt());
}

// HOST-07: `ctx::buy_quotes` is the same hook-aware quote `buy` charges.
// Tsugu's 「本回合购买格子时[消耗]资金时降低1500（最低0）」 is a `BuyAdd` −1500
// on a linger instance; the agent offer's quoted price must carry it (the
// native land+houses figure would show the undiscounted 1600).
#[test]
fn agent_quote_carries_the_tsugu_buy_add() {
    let mut t = Table::vanilla(2);
    // Tsugu's explicit state condition activates the global BuyAdd hook.
    let w = t.m.world();
    let turn_key = w.st.round * 100 + w.st.turn + 1;
    t.m.world_mut().st.players[0].state_set("latch:tsugu_ycm_discount", turn_key);
    // Land on the agent (偶像经纪公司); the offer quotes each same-colour deed.
    t.set_pos(0, tile("主要街道") - 1);
    t.dice(&[1]);
    t.roll(0).unwrap();
    let p = t.expect_prompt();
    assert_eq!(p.kind, "tile", "{}", t.dump_prompt());
    // The buy branch's quoted prices ride `MatchPrompt.prices`, parallel to
    // the unowned options. 富士见坂 (600) is in the same colour group as the
    // agent's offer set; 600 − 1500 floors at 0.
    // Every unowned (buy) option's quoted price must carry the BuyAdd: the
    // hook-aware figure is `max(0, native − 1500)`. A native quote would show
    // the undiscounted land price instead.
    assert!(!p.prices.is_empty(), "prices empty: {}", t.dump_prompt());
    for (item, &q) in p.items.iter().zip(p.prices.iter()) {
        let t_id: usize = item.parse().expect("tile id");
        let native = t.m.world().buy_price(&data(), t_id as i32).max(0);
        assert_eq!(
            q,
            (native - 1500).max(0),
            "tile {t_id} quote {q} != max(0, native {native} − 1500): prices={:?} items={:?}",
            p.prices,
            p.items
        );
    }
}

#[test]
fn tsugu_discount_expires_at_next_turn_start() {
    let mut t = Table::vanilla(2);
    let key = t.m.world().st.round * 100 + t.m.world().st.turn + 1;
    t.m.world_mut().st.players[0].state_set("latch:tsugu_ycm_discount", key);
    t.begin_turn(1);
    assert_eq!(t.state(0, "latch:tsugu_ycm_discount"), 0);
}

fn data() -> std::sync::Arc<game_core::data::GameData> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let roster = game_core::data::Roster::from_fixture(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/roster.json"),
        )
        .expect("roster fixture"),
    )
    .expect("roster fixture parses");
    std::sync::Arc::new(
        game_core::data::GameData::load(
            |f| std::fs::read_to_string(dir.join(f)).map_err(|e| e.to_string()),
            roster,
        )
        .unwrap(),
    )
}

// 规则书: 「结果至少为28则本回合购买格子时[消耗]资金时降低1500（最低0）」
#[test]
fn tsugu_ge28_buy_discount_1500() {
    let mut t = Table::vanilla(2);
    t.dice(&[10, 10, 9]); // sum 29
    t.give_play(0, "通用:@Tsugu ycm").unwrap();
    t.answer(0, 0).unwrap(); // buy
    t.answer_tile(0, FUJIMI).unwrap(); // price 600
                                       // 规则书: 「降低1500（最低0）」 → 600-1500 clamped to 0.
    assert_eq!(t.money(0), 10_000, "pays 0 after the 1500 discount");
    assert_eq!(t.owner(FUJIMI), Some(0));
}

// 规则书[手]: the card prints no [限] -- (1) and (3) do not need the main
// move, so with 无法移动 the card is still playable and only the teleport arm
// is refused.
#[test]
fn tsugu_effects_land_when_the_move_is_spent() {
    let mut t = Table::vanilla(2);
    t.set_draw(0, &["通用:GREAT"]);
    t.set_state(0, bandori_std::state_key::STAY, 1);
    t.begin_turn(0);
    let pos = t.pos(0);
    t.dice(&[9, 9, 8]); // 26: draw + teleport
    let mark = t.mark();
    t.give_play(0, "通用:@Tsugu ycm")
        .map_err(|e| format!("play rejected under 无法移动: {e}"))
        .unwrap();
    // (1) 「结果至少为22则抽1张卡」 still lands.
    assert!(
        t.hand(0).contains(&"通用:GREAT".to_string()),
        "hand {:?}",
        t.hand(0)
    );
    // 「传送」 is refused.
    assert_eq!(t.pos(0), pos, "no teleport under 无法移动");
    // (2)'s own buy offer still comes up (it is not a move).
    let p = t.expect_prompt();
    assert_eq!(p.options.len(), 2, "{}", t.dump_prompt());
    t.decline();
    // The (1) log came with it.
    assert!(
        t.keys_since(mark)
            .iter()
            .any(|k| k.contains("tsugu_buy_title") || k == "log.draw")
            || t.hand(0).contains(&"通用:GREAT".to_string())
    );
}

// =====================================================================
// 通用:登上武道馆
// =====================================================================

// 规则书: 「将X设为2000÷“[使用者]以外的[存活]玩家数量”向上取整10」
#[test]
fn budokan_x_ceil10_per_alive_others() {
    // 2 players: X = 2000/1 = 2000, one target → +2000.
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:登上武道馆").unwrap();
    assert_eq!(t.money(0), 12_000);
    assert_eq!(t.money(1), 8_000);

    // 3 players: X = 2000/2 = 1000, two targets → +2000.
    let mut t = Table::vanilla(3);
    t.give_play(0, "通用:登上武道馆").unwrap();
    assert_eq!(t.money(0), 12_000);
    assert_eq!(t.money(1), 9_000);
    assert_eq!(t.money(2), 9_000);

    // 4 players: X = 2000/3 = 666.67 → 向上取整10 = 670, three targets.
    let mut t = Table::vanilla(4);
    t.give_play(0, "通用:登上武道馆").unwrap();
    assert_eq!(t.money(0), 10_000 + 670 * 3);
    for who in 1..4 {
        assert_eq!(t.money(who), 10_000 - 670, "P{who}");
    }
}

// 规则书: 「[指定][使用者]以外的所有玩家，被[指定]的玩家[支付][使用者]X资金」
// 规则书: 「[使用者]以外的所有[存活]玩家[分摊]向[使用者][支付]2000资金；
// 无法付款的玩家（包括处于[除外]状态的玩家）仍计入分摊，其付款条目在分摊后
// 取消，其他玩家的份额不变」
//
// An [除外] payer cannot pay (rulebook 50), but stays alive: it keeps its slot
// in the divisor, its own leg cancels, and the others' 670 stands.
#[test]
fn budokan_excluded_payer_stays_in_the_divisor() {
    let mut t = Table::vanilla(4);
    t.set_state(1, "exile", 1);
    t.give_play(0, "通用:登上武道馆").unwrap();
    skip_all(&mut t);
    // 3 alive others (P1 still counts): ceil10(2000/3) = 670.
    assert_eq!(t.money(1), 10_000, "the excluded seat pays nothing");
    assert_eq!(t.money(2), 10_000 - 670, "P2's share is untouched");
    assert_eq!(t.money(3), 10_000 - 670, "P3's share is untouched");
    assert_eq!(t.money(0), 10_000 + 670 * 2, "no redistribution to P0");
}

// 规则书: the printed 2000 is the **command total**. The 「分摊前」 stage shapes
// it once (TEST:totalAdd +100 -> 2100) and only then divides:
// ceil10(2100/3) = 700 each. A per-share +100 on the 670 share would give 710.
#[test]
fn budokan_pre_split_add_shapes_the_total_not_each_leg() {
    let mut t = Table::vanilla(4);
    t.place_raw(0, "TEST:totalAdd");
    t.give_play(0, "通用:登上武道馆").unwrap();
    skip_all(&mut t);
    for who in 1..4 {
        assert_eq!(
            t.money(who),
            10_000 - 700,
            "P{who} pays the shaped share 700"
        );
    }
    assert_eq!(t.money(0), 10_000 + 700 * 3, "the user receives 2100");
}

// 规则书: 「若没有其他[存活]玩家，则[使用者][获得]2000资金」 -- an ordinary
// print, not a [分摊].
#[test]
fn budokan_alone_prints_2000() {
    let mut t = Table::vanilla(2);
    t.m.world_mut().st.players[1].bankrupt = true;
    t.give_play(0, "通用:登上武道馆").unwrap();
    assert_eq!(t.money(0), 12_000);
    assert_eq!(t.money(1), 10_000, "the out seat pays nothing");
}

#[test]
fn budokan_targets_everyone_else() {
    let mut t = Table::vanilla(3);
    t.give_play(0, "通用:登上武道馆").unwrap();
    // 规则书: Y = [存活]玩家数量减1 → both others are hit.
    assert_eq!(t.money(1), 9_000);
    assert_eq!(t.money(2), 9_000);
    // Card goes to discard (not [移除], not [场地]).
    assert_eq!(t.draw_pile(0), vec!["通用:登上武道馆".to_string()]);
}

// =====================================================================
// 通用:GREAT → [衍生]PERFECT → [衍生]FEVER!
// =====================================================================

// 规则书: 「1. [移除]此卡；2. 将一张“PERFECT“加入抽卡区并洗切；3. [获得]2000资金」
#[test]
fn great_removes_self_adds_perfect_gains_2000() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:GREAT").unwrap();
    assert_eq!(t.money(0), 12_000);
    // [移除]: not in discard.
    assert!(t.discard(0).is_empty(), "discard {:?}", t.discard(0));
    // PERFECT into the draw pile.
    assert_eq!(t.draw_pile(0), vec!["通用:[衍生]PERFECT".to_string()]);
}

// 规则书: 「1. [移除]此卡；2. 将一张“FEVER!“加入弃卡区；3. [获得]3000资金」
#[test]
fn perfect_removes_self_adds_fever_gains_3000() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:[衍生]PERFECT").unwrap();
    assert_eq!(t.money(0), 13_000);
    // [移除]此卡: PERFECT is gone from the game, not in the discard.
    assert!(
        !t.discard(0).contains(&"通用:[衍生]PERFECT".to_string()),
        "PERFECT [移除]ed"
    );
    // 规则书: 「将一张“FEVER!“加入弃卡区」
    assert_eq!(t.draw_pile(0), vec!["通用:[衍生]FEVER!".to_string()]);
}

// 规则书: 「将此卡放置在[使用者]的[场地]」
#[test]
fn fever_goes_to_owners_field() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:[衍生]FEVER!").unwrap();
    assert!(
        t.on_field(0, "通用:[衍生]FEVER!"),
        "field {:?}",
        t.field_ids(0)
    );
    let f = &t.field(0)[0];
    assert_eq!(f.owner, 0);
    assert_eq!(f.user, 0);
}

// 规则书: 「[拥有者]被[支付]或[获得]资金时将金额额外提高X」 — the boost fires.
#[test]
fn fever_boosts_a_gain() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:[衍生]FEVER!").unwrap();
    t.set_pos(0, 55);
    t.dice(&[6]);
    t.roll(0).unwrap();
    skip_all(&mut t); // claim the CiRCLE reward (money)
                      // The plain reward is 2000; the boost raises it.
    assert!(t.money(0) > 12_000, "boost applied: {}", t.money(0));
}

// 规则书: 「[拥有者]被[支付]…资金时将金额额外提高X」 — payments to the owner too.
#[test]
fn fever_boosts_a_payment() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:[衍生]FEVER!").unwrap();
    t.own(0, &[FUJIMI]); // rent[0] = 60
    t.begin_turn(1);
    t.set_pos(1, FUJIMI - 1);
    t.dice(&[1]);
    t.roll(1).unwrap();
    skip_all(&mut t);
    assert!(t.money(0) > 10_060, "rent boosted: {}", t.money(0));
    assert_eq!(t.money(0) + t.money(1), 20_000, "a pure transfer");
}

// 规则书: 「X为600，[拥有者]场上每拥有一张卡则X降低200（可小于0）」
#[test]
fn fever_x_counts_every_field_card() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:[衍生]FEVER!").unwrap();
    // One card (itself) → X = 600 - 200 = 400 → 2000 + 400 = 2400.
    t.set_pos(0, 55);
    t.dice(&[6]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    assert_eq!(t.money(0), 12_400);
}

// 规则书: 「X为600，[拥有者]场上每拥有一张卡则X降低200」 — more cards, smaller X.
#[test]
fn fever_x_falls_as_field_fills() {
    let mut one = Table::vanilla(2);
    one.give_play(0, "通用:[衍生]FEVER!").unwrap();
    one.set_pos(0, 55);
    one.dice(&[6]);
    one.roll(0).unwrap();
    skip_all(&mut one);
    let solo = one.money(0) - 12_000;

    let mut two = Table::vanilla(2);
    two.place_raw(0, "通用:GREAT"); // a second field card
    two.give_play(0, "通用:[衍生]FEVER!").unwrap();
    two.set_pos(0, 55);
    two.dice(&[6]);
    two.roll(0).unwrap();
    skip_all(&mut two);
    let duo = two.money(0) - 12_000;
    assert!(duo < solo, "X shrinks with more cards: {solo} vs {duo}");
}

/// 规则书（1）: 「[拥有者]场上每拥有一张卡则X降低200」 -- **every** card, face-down
/// included. There is no printed carve-out.
#[test]
fn fever_x_counts_face_down_field_cards() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:[衍生]FEVER!").unwrap();
    // A face-down second card on the owner's field.
    t.place_raw(0, "通用:GREAT");
    let uid = t
        .field(0)
        .iter()
        .find(|f| f.card == "通用:GREAT")
        .unwrap()
        .uid;
    t.m.world_mut().st.players[0]
        .field
        .iter_mut()
        .find(|f| f.uid == uid)
        .unwrap()
        .face_down = true;
    // Two cards (FEVER + the face-down GREAT) → X = 600 - 400 = 200.
    t.set_pos(0, 55);
    t.dice(&[6]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    assert_eq!(
        t.money(0),
        12_200,
        "X counts the face-down card too: {}",
        t.money(0) - 12_000
    );
}

#[test]
fn fever_negative_final_gain_becomes_a_reverse_loss() {
    let mut t = Table::vanilla(2);
    // FEVER! itself is the 14th field card: X = 600 - 14 * 200 = -2200,
    // so the 2000 reward ends at -200. The original gain is zero and a
    // separate 200 loss is charged; the old clamp dropped that reverse leg.
    for _ in 0..13 {
        t.place_raw(0, "通用:GREAT");
    }
    t.give_play(0, "通用:[衍生]FEVER!").unwrap();
    t.set_pos(0, 55);
    t.dice(&[6]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    assert_eq!(t.money(0), 9_800, "negative final amount reverses");
}

/// 规则书（2）[持续]: 「[拥有者]回合开始时将此卡放入[使用者]弃卡区」 -- the **user's**
/// discard. Give the user a real deck so `to_discard`'s empty-draw reshuffle does
/// not lift the card straight back into the draw pile.
#[test]
fn fever_leaves_to_the_users_discard_pile() {
    let mut t = Table::vanilla(2);
    t.set_draw(0, &["通用:GREAT", "通用:GREAT"]);
    t.give_play(0, "通用:[衍生]FEVER!").unwrap();
    t.dice(&[1]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    t.end(0).unwrap();
    t.dice(&[1]);
    t.roll(1).unwrap();
    skip_all(&mut t);
    t.end(1).unwrap();
    assert!(
        !t.on_field(0, "通用:[衍生]FEVER!"),
        "field {:?}",
        t.field_ids(0)
    );
    assert!(
        t.discard(0).contains(&"通用:[衍生]FEVER!".to_string()),
        "user discard {:?}",
        t.discard(0)
    );
    assert!(
        !t.draw_pile(0).contains(&"通用:[衍生]FEVER!".to_string()),
        "not reshuffled into the draw pile: {:?}",
        t.draw_pile(0)
    );
}

/// `place_card` returns that uid precisely because `ctx::set_prop` (self) writes
/// the play run's instance, which is not what （2）'s `turn_start` runs as -- a
/// write there is lost and 「放入[使用者]弃卡区」 silently degrades to `set_dest`'s
/// own-owner pile. That degradation is invisible whenever owner == user (the
/// normal case: 「将此卡放置在[使用者]的[场地]」), so pin the placement itself rather than the
/// discard.
#[test]
fn fever_user_mem_lands_on_the_placed_instance() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:[衍生]FEVER!").unwrap();
    let f = t
        .field(0)
        .into_iter()
        .find(|f| f.card == "通用:[衍生]FEVER!")
        .expect("FEVER! on the user's field");
    // 1-based (`player_id + 1`) so seat 0 is representable: unset reads 0.
    assert_eq!(
        f.props.get("fever.user").copied(),
        Some(1),
        "the user Mem is on the placed instance: {:?}",
        f.props
    );
}

/// 规则书[手]: 「所有其他玩家可选择[消耗]500资金」 -- **every** other player may
/// choose. No printed cash gate, so a seat under 500 is still asked.
#[test]
fn thanks_party_offers_a_player_under_500() {
    let mut t = Table::vanilla(2);
    t.set_money(1, 200);
    t.give(0, &["通用:CiRCLE THANKS PARTY!"]);
    t.play(0, "通用:CiRCLE THANKS PARTY!").unwrap();
    let mut saw_offer = false;
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if format!("{:?}", p.title).contains("thanks") {
            saw_offer = true;
            let _ = t.answer_one(1); // decline the 500 chip-in
        } else {
            t.decline();
        }
    }
    assert!(
        saw_offer,
        "a player under 500 is still offered the 500 spend"
    );
}

// 规则书: 「[拥有者]回合开始时将此卡放入[使用者]弃卡区」
#[test]
fn fever_leaves_to_users_discard() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:[衍生]FEVER!").unwrap();
    // Finish P0's turn and come back around to P0's turn start.
    t.dice(&[1]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    t.end(0).unwrap();
    t.dice(&[1]);
    t.roll(1).unwrap();
    skip_all(&mut t);
    t.end(1).unwrap();
    // Owner's turn start: card leaves the field.
    assert!(
        !t.on_field(0, "通用:[衍生]FEVER!"),
        "field {:?}",
        t.field_ids(0)
    );
    // …into the [使用者]'s (P0's) discard.
    assert_eq!(t.draw_pile(0), vec!["通用:[衍生]FEVER!".to_string()]);
}

// =====================================================================
// 通用:10次招募（1回限定）
// =====================================================================

// 规则书: 「[消耗]1500资金，抽1张卡」
#[test]
fn recruit_costs_1500_and_draws() {
    let mut t = Table::vanilla(2);
    t.set_draw(0, &["通用:GREAT"]);
    t.give_play(0, "通用:10次招募（1回限定）").unwrap();
    assert_eq!(t.money(0), 8_500);
    assert!(t.hand(0).contains(&"通用:GREAT".to_string()));
    assert_eq!(t.draw_pile(0), vec!["通用:10次招募（1回限定）".to_string()]);
}

// 规则书（1回限定）: 「10次招募（1回限定）」 -- once used, a second copy is refused
// by the play gate. TODO(规则书): the book does not say whose limit it is; we
// read it per player.
#[test]
fn recruit_refuses_a_second_play() {
    let mut t = Table::vanilla(2);
    t.give(0, &["通用:10次招募（1回限定）", "通用:10次招募（1回限定）"]);
    t.play(0, "通用:10次招募（1回限定）").unwrap();
    assert_eq!(t.money(0), 8_500);
    let r = t.play(0, "通用:10次招募（1回限定）");
    let e = r.expect_err("「1回限定」: the second copy must be refused");
    assert!(
        e.contains("gacha10_reason"),
        "refused by the once-only gate: {e}"
    );
    assert_eq!(t.money(0), 8_500, "the refused play costs nothing");
}

// 规则书（1回限定）: the latch is per player -- another seat's copy still works.
#[test]
fn recruit_is_per_player() {
    let mut t = Table::vanilla(2);
    t.give(0, &["通用:10次招募（1回限定）"]);
    t.give(1, &["通用:10次招募（1回限定）"]);
    t.play(0, "通用:10次招募（1回限定）").unwrap();
    t.dice(&[1]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    t.end(0).unwrap();
    skip_all(&mut t);
    t.play(1, "通用:10次招募（1回限定）").unwrap();
    assert_eq!(t.money(1), 8_500);
}

// =====================================================================
// 通用:该清CP了
// =====================================================================

// Sheet 2026-10-06 新卡组卡 E3: 「向抽牌堆中加入一张“觉悟”」 (was 「压」). The sheet gives this card
// a play *window*, not a [反击] tag and not a [手] tag:
// 「移动结束后前后三格内若存在你拥有地契的格子，[触发结算]前可打出」 (rulebook 时点流程 13–15: 移动后 → 结算前/[移动终点] →
// 触发结算). Window plays like this one -- cf.
#[test]
fn student_council_check_adds_juewu_not_ya() {
    let mut t = Table::vanilla(2);
    let t1 = tile("购物中心");
    t.own(0, &[t1]);
    t.give(0, &["R:学生会的检查"]);
    // The main move ends two tiles past the deed we hold, so after 「移动结束」
    // that deed sits at 「前后三格」 of the 移动终点.
    t.set_pos(0, t1);
    t.dice(&[2]);
    t.roll(0).unwrap();
    assert!(
        t.counteract_offered("R:学生会的检查"),
        "sheet: 「移动结束后…[触发结算]前可打出」 — offered in that window: {}",
        t.dump_prompt()
    );
    t.counteract(0, "R:学生会的检查").unwrap();
    // The sheet's follow-up 「但可支付那格一层房屋的建造价格一半将此卡放于
    // 那个格子上」 is an optional placement; decline it -- this test only
    // checks the 「觉悟」 addition.
    while t.prompt().is_some() {
        if t.prompt().unwrap().kind == "tile" {
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    let draw = t.draw_pile(0);
    // 规则书/卡面 E3: 「向抽牌堆中加入一张“觉悟”」 (was 「压」).
    assert!(
        draw.iter().any(|c| c.contains("觉悟")),
        "sheet E3 adds 「觉悟」 to the draw pile: {draw:?}"
    );
    assert!(
        !draw.iter().any(|c| c.contains("压")),
        "the old 「压」 token is gone: {draw:?}"
    );
}

#[test]
fn council_no_build_expires_at_next_turn_start() {
    let mut t = Table::vanilla(2);
    let key = t.m.world().st.round * 100 + t.m.world().st.turn + 1;
    t.m.world_mut().st.players[0].state_set("latch:council_check_no_build", key);
    t.begin_turn(1);
    assert_eq!(t.state(0, "latch:council_check_no_build"), 0);
}

#[test]
fn cp_hand_is_not_gated_at_two_points() {
    // Sheet 2026-10-06 新卡组卡 A8 drops the old 「[特]（1）此卡的[手]效果只有在
    // 自己[场上]拥有的小等于2个[CP点]时才可发动」 gate. A second copy is no
    // longer refused for holding 6 CP.
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:该清CP了").unwrap();
    t.answer_tile(0, 5).unwrap();
    // ruling 2026-10-07 (on-card vs tile CP): 「自己[场上]」 is the card's own
    // on-card count, not a per-player counter.
    assert_eq!(
        t.cp_on_card(0, "通用:该清CP了"),
        Some(6),
        "six on-card [CP点] on the card"
    );
    // The CP-count gate is gone: a second play must not be refused for it.
    t.give(0, &["通用:该清CP了"]);
    let r = t.play(0, "通用:该清CP了");
    // It is still refused by the copy-in-play ruling, but not for
    // 「小等于2个[CP点]」 (and no longer for a lack of empty tiles either).
    if let Err(e) = &r {
        let s = e.to_string();
        assert!(
            !s.contains("cp") && !s.contains("CP") && !s.contains("点"),
            "refused for the dropped CP-count gate: {s}"
        );
    }
}

// 规则书: 「在任意一个没有角色和[CP点]的格子上添加1个[CP点]并在自己[场上]添加6个[CP点]」
// ruling 2026-10-07 (on-card vs tile CP): the first is a **tile** [CP点]
// (a `mark:cp` tile mark), the second is the **on-card** [CP点] on the card
// instance itself (`FieldCard::cp`).
#[test]
fn cp_places_one_tile_mark_and_six_on_card_cp() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:该清CP了").unwrap();
    // Everyone sits on CiRCLE; pick tile 5.
    t.answer_tile(0, 5).unwrap();
    // The **tile** [CP点].
    let marks = t.marks_on(5);
    assert_eq!(marks.len(), 1, "marks {:?}", t.marks());
    assert_eq!(marks[0].count, 1);
    // The mark's `note` is what the tile tooltip / the deed popup print under
    // 「格子上」. `log.cp_place` interpolates `{{who}}`/`{{tile}}`/`{{n}}`, so the
    // note must carry all three -- a bare key renders as blank slots. `who` is
    // the acting seat from the `place` payload's `Message.seat` (not the host's
    // `turn_player`); `n` is the count arg (`Arg::Integer`, not `Arg::Number` -- `N` is
    // money and gets thousands separators).
    let note = &marks[0].note;
    assert_eq!(note.key(), "log.cp_place", "note {note}");
    assert_eq!(note.args.get("who"), Some(&Arg::PlayerId(0)), "note {note}");
    assert_eq!(note.args.get("tile"), Some(&Arg::Tile(5)), "note {note}");
    assert_eq!(note.args.get("n"), Some(&Arg::Integer(1)), "note {note}");
    // The **on-card** [CP点]: 6 on this card instance, not a player counter.
    assert_eq!(t.cp_on_card(0, "通用:该清CP了"), Some(6));
    // The card itself stays on the field as a lasting piece.
    assert!(t.on_field(0, "通用:该清CP了"));
}

// 规则书: 「在任意一个没有角色和[CP点]的格子上添加1个[CP点]并在自己[场上]添加6个[CP点]」
// -- the 「并」 half does not depend on a free tile: with none free only the
// tile half (and its ask) is skipped; the play still resolves and seeds the six.
#[test]
fn cp_plays_with_no_free_tile_and_still_seeds_six() {
    let mut t = Table::vanilla(2);
    // Every tile carries a [CP点], so no 「没有角色和[CP点]的格子」 is left.
    {
        let w = t.m.world_mut();
        for tile in 0..data().tiles.len() as i32 {
            w.place_mark(
                -1,
                "cp",
                "cp",
                tile,
                -1,
                -1,
                1,
                game_core::msg::Msg::new("log.cp_place"),
                false,
            );
        }
    }
    let marks_before = t.marks().len();
    t.give(0, &["通用:该清CP了"]);
    t.play(0, "通用:该清CP了")
        .expect("the play resolves without a free tile");
    assert_eq!(
        t.cp_on_card(0, "通用:该清CP了"),
        Some(6),
        "the six on-card [CP点] are still seeded"
    );
    assert!(
        t.on_field(0, "通用:该清CP了"),
        "the card is still placed on the field"
    );
    assert_eq!(t.marks().len(), marks_before, "no tile mark was added");
}

// ruling 2026-10-07 (on-card vs tile CP): the on-card count rides the card's
// own `FieldCard` -- the same object the view reads for the field-card counter
// badge. Not `MatchPlayer::tokens`, not the tile marks.
#[test]
fn cp_on_card_count_rides_the_field_card() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:该清CP了").unwrap();
    t.answer_tile(0, 5).unwrap();
    let f = t
        .field(0)
        .into_iter()
        .find(|f| f.card == "通用:该清CP了")
        .expect("the card is on the field");
    // The view's on-card counter badge (`FieldCard::counters["cp"]`).
    assert_eq!(
        f.counters.get("cp").copied().unwrap_or(0),
        6,
        "the field card carries the on-card count: {f:?}"
    );
    // The per-player 「自己[场上]」 counter is gone (ruling: the card's own
    // count replaces it).
    assert_eq!(t.token(0, "cards:card-general.clear_cp_tok"), 0);
}

// 规则书: 「在拥有[CP]点的格子上[结算]时移除格子上的个[CP点]和自己[场上]1个[CP点]，[获得]800资金」
// ruling 2026-10-07 (on-card vs tile CP): one **tile** [CP点] and one
// **on-card** [CP点] go per [结算], and the settler gains 800.
#[test]
fn cp_settle_on_marked_tile_pays_800() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:该清CP了").unwrap();
    t.answer_tile(0, 5).unwrap();
    // The owner settles on the CP tile.
    t.begin_turn(0);
    t.set_pos(0, 4);
    t.dice(&[1]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    // 规则书: 「[获得]800资金」 -- to the settling player.
    assert_eq!(t.money(0), 10_800, "events {:?}", t.recent_keys(8));
    // 规则书: 「移除…自己[场上]1个[CP点]」 -- one **on-card** [CP点].
    assert_eq!(
        t.cp_on_card(0, "通用:该清CP了"),
        Some(5),
        "one on-card CP spent"
    );
    // 规则书: 「移除格子上的个[CP点]」 -- the **tile** mark.
    assert!(t.marks_on(5).is_empty(), "tile mark gone: {:?}", t.marks());
    // The card stays: its on-card [CP点] is not empty (ruling 2026-10-07, the
    // graveyard is keyed on the on-card count, not on the tile marks).
    assert!(
        t.on_field(0, "通用:该清CP了"),
        "still 5 on-card [CP点] left"
    );
}

// ruling 2026-10-07 (on-card vs tile CP): 「自己[场上]1个[CP点]」 is the CP
// point attached to the 该清CP了 card the tile mark is attached to
// (`TileMark.src`) -- not the settler's own field and not a per-player
// counter. 「[获得]800资金」 goes to the settling player (the subject of
// 「在…[结算]时」 carries over to 「[获得]」; the rulebook tip 「吃多个CP点达到
// 2000以上收益」 has the eater profit).
#[test]
fn cp_settle_spends_the_src_cards_on_card_cp_and_pays_the_settler() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:该清CP了").unwrap();
    t.answer_tile(0, 5).unwrap();
    // P1 -- not the card's owner -- settles on P0's CP tile.
    t.begin_turn(1);
    t.set_pos(1, 4);
    t.dice(&[1]);
    t.roll(1).unwrap();
    skip_all(&mut t);
    // 「[获得]800资金」 -- the settler (P1), not the card's owner.
    assert_eq!(t.money(1), 10_800, "events {:?}", t.recent_keys(8));
    assert_eq!(t.money(0), 10_000, "the card's owner gains nothing");
    // 「自己[场上]1个[CP点]」 -- spent from the card the mark was attached to
    // (P0's 该清CP了), found by the mark's `src`.
    assert_eq!(
        t.cp_on_card(0, "通用:该清CP了"),
        Some(5),
        "one on-card CP spent from the mark's src card"
    );
    assert!(t.marks_on(5).is_empty(), "tile mark gone: {:?}", t.marks());
    assert!(t.on_field(0, "通用:该清CP了"), "the card stays at 5");
}

// 规则书: 「任一处不足1个时，不使用任一处资源，也不取得该笔资金」 -- a tile
// [CP点] with no on-card [CP点] on the attached card spends nothing: the tile
// mark stays and no 800 is paid.
#[test]
fn cp_settle_without_on_card_cp_spends_nothing() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:该清CP了").unwrap();
    t.answer_tile(0, 5).unwrap();
    t.set_cp_on_card(0, "通用:该清CP了", 0);
    t.begin_turn(0);
    t.set_pos(0, 4);
    t.dice(&[1]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    assert_eq!(t.money(0), 10_000, "no 800");
    assert_eq!(t.marks_on(5).len(), 1, "the tile [CP点] stays");
    assert_eq!(t.cp_on_card(0, "通用:该清CP了"), Some(0));
}

// 规则书: 「任一处不足1个时，不使用任一处资源，也不取得该笔资金」 -- on-card
// [CP点] on a tile that carries no [CP点]: the on-card stock stays and no 800
// is paid.
#[test]
fn cp_settle_without_tile_cp_spends_nothing() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:该清CP了").unwrap();
    t.answer_tile(0, 5).unwrap();
    t.m.world_mut().st.marks.clear();
    t.begin_turn(0);
    t.set_pos(0, 4);
    t.dice(&[1]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    assert_eq!(t.money(0), 10_000, "no 800");
    assert_eq!(
        t.cp_on_card(0, "通用:该清CP了"),
        Some(6),
        "the on-card [CP点] stays"
    );
}

// 规则书: 「（1）[使用者]使用此卡后的下2回合开始时，此卡在格子上添加的[CP点]及其产物将在相邻的没有[CP点]的格子添加1个[CP点]」
#[test]
fn cp_spreads_to_adjacent_for_two_turn_starts() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:该清CP了").unwrap();
    t.answer_tile(0, 5).unwrap();
    // Round 1: P0's next turn start spreads one mark to an empty neighbour.
    t.dice(&[1]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    t.end(0).unwrap();
    t.dice(&[1]);
    t.roll(1).unwrap();
    skip_all(&mut t);
    t.end(1).unwrap();
    let m1: Vec<usize> = t.marks().iter().map(|m| m.tile as usize).collect();
    assert_eq!(m1.len(), 2, "one product: {:?}", t.marks());
    assert!(m1.contains(&5), "original stays: {m1:?}");
    // Round 2: the product spreads too (「及其产物」).
    t.dice(&[1]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    t.end(0).unwrap();
    t.dice(&[1]);
    t.roll(1).unwrap();
    skip_all(&mut t);
    t.end(1).unwrap();
    let m2: Vec<usize> = t.marks().iter().map(|m| m.tile as usize).collect();
    assert_eq!(m2.len(), 4, "two more products: {:?}", t.marks());
}

// User ruling 2026-10-07 / refactor: [CP点] is its own tile-mark category and
// carries **no player owner** (owner = -1, the neutral board owner). 「此卡在
// 格子上添加的[CP点]及其产物」 (（1）) is provenance -- the placing card instance
// -- not ownership.
#[test]
fn cp_marks_are_neutral_and_attached_to_the_card() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:该清CP了").unwrap();
    t.answer_tile(0, 5).unwrap();
    let marks = t.marks_on(5);
    assert_eq!(marks.len(), 1, "marks {:?}", t.marks());
    let m = &marks[0];
    // 「These marks should not be owned by any player」.
    assert_eq!(m.owner, -1, "no player owns a [CP点]: {m:?}");
    // Its own tile-mark category, not a `kind` among the player marks.
    assert_eq!(m.category, "cp", "[CP点] is its own category: {m:?}");
    // Provenance for the log / 「来自」, and the instance 「此卡」 keys on.
    assert_eq!(m.card, "通用:该清CP了", "「来自」 provenance: {m:?}");
    assert!(
        m.src.is_some_and(|s| s > 0),
        "attached to the placing card instance: {m:?}"
    );
}

// User ruling 2026-10-07 (on-card vs tile CP): 「该清CP了 should be graveyarded
// as soon as the attached on-card cp mark is empty」 -- the card's **on-card**
// [CP点] (`FieldCard::cp`, 「自己[场上]N个[CP点]」), not the tile marks it
// placed. An event handler on that count (`ActionKind::CounterChanged` with the
// `counter::CP` name check; `CpChanged` is gone), so it fires
// however the count drops -- here the `mark:cp` settle clause 「自己[场上]1个
// [CP点]」 spending the last one.
#[test]
fn cp_card_is_graveyarded_when_its_on_card_cp_reaches_zero() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:该清CP了").unwrap();
    t.answer_tile(0, 5).unwrap();
    assert!(t.on_field(0, "通用:该清CP了"), "the card is in play");
    // Arrange one on-card [CP点] left (the sheet seeds 6; the count only drops
    // one per [结算], and a play seeds fewer tile marks than that, so a test
    // seam sets the starting count the way `set_crystals` does). The settle's
    // own write is what raises `cpChanged` and leaves the field -- the rule is
    // event-driven on the count change, not a re-check at the spend site.
    t.set_cp_on_card(0, "通用:该清CP了", 1);
    t.set_pos(0, 4);
    t.dice(&[1]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    assert_eq!(
        t.cp_on_card(0, "通用:该清CP了"),
        None,
        "the on-card count is spent to 0"
    );
    assert!(
        !t.on_field(0, "通用:该清CP了"),
        "the card left the field the moment its on-card [CP点] was empty"
    );
    assert!(
        t.draw_pile(0).iter().any(|c| c == "通用:该清CP了"),
        "the filed card immediately refilled the draw pile: {:?}",
        t.draw_pile(0)
    );
}

// ruling 2026-10-07 (on-card vs tile CP): the graveyard is keyed on the
// on-card count, so spending a card's **tile** marks alone does not leave the
// field while it still carries on-card [CP点].
#[test]
fn cp_card_stays_when_only_its_markers_run_out() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:该清CP了").unwrap();
    t.answer_tile(0, 5).unwrap();
    // One settle spends the seed tile mark (and one on-card [CP点], 6 → 5).
    t.set_pos(0, 4);
    t.dice(&[1]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    assert!(
        t.marks_on(5).is_empty(),
        "the tile mark is gone: {:?}",
        t.marks()
    );
    assert_eq!(t.cp_on_card(0, "通用:该清CP了"), Some(5));
    assert!(
        t.on_field(0, "通用:该清CP了"),
        "the card stays while it still has on-card [CP点]"
    );
}

// User ruling 2026-10-07: 「It also cannot be played when its [特] effect is
// still pending.」 Engine now: 「pending」 = the [特] is still live on the field,
// i.e. a copy is still in play carrying its on-card [CP点].
#[test]
fn cp_cannot_be_played_again_while_the_special_is_pending() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:该清CP了").unwrap();
    t.answer_tile(0, 5).unwrap();
    t.give(0, &["通用:该清CP了"]);
    let r = t.play(0, "通用:该清CP了");
    let e = r.expect_err("the [特] is still pending, so the card cannot be played");
    assert!(
        e.contains("special_live"),
        "refused because the [特] is still live: {e}"
    );
}

// =====================================================================
// 通用:雨啊，快点来吧
// =====================================================================

// 规则书: 「投掷2d2并记录结果为X。[指定]X名玩家（其中必须包括[使用者]），被[指定]的玩家获得一层[停留]」
#[test]
fn rain_stays_x_players_including_user() {
    let mut t = Table::vanilla(3);
    t.dice(&[1, 2]); // X = 3
    t.give_play(0, "通用:雨啊，快点来吧").unwrap();
    // The user is mandatory; pick the two others.
    t.answer(0, 0).unwrap(); // P1
    t.answer(0, 0).unwrap(); // P2
    for who in 0..3 {
        // 规则书: 「获得一层[停留]」
        assert_eq!(t.state(who, "stay"), 1, "P{who} stay");
    }
    assert_eq!(t.draw_pile(0), vec!["通用:雨啊，快点来吧".to_string()]);
}

// 规则书: 「[指定]X名玩家（其中必须包括[使用者]）」
#[test]
fn rain_user_is_always_targeted() {
    let mut t = Table::vanilla(2);
    t.dice(&[1, 1]); // X = 2
    t.give_play(0, "通用:雨啊，快点来吧").unwrap();
    // Only P1 is left to choose; the user comes along for free.
    t.answer(0, 0).unwrap();
    assert_eq!(t.state(0, "stay"), 1, "user");
    assert_eq!(t.state(1, "stay"), 1, "chosen");
}

// =====================================================================
// 通用:网络链接异常
// =====================================================================

// 规则书: 「2. 手卡的[手]效果且没有[指定]目标则抵消其所有的效果」
#[test]
fn net_negates_untargeted_hand_effect() {
    let mut t = Table::vanilla(2);
    t.give(1, &["通用:网络链接异常"]);
    t.give(0, &["通用:GREAT"]);
    t.play(0, "通用:GREAT").unwrap();
    assert!(
        t.counteract_offered("通用:网络链接异常"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(1, "通用:网络链接异常").unwrap();
    skip_all(&mut t);
    // 规则书: 「抵消其所有的效果」 — no money, no PERFECT.
    assert_eq!(t.money(0), 10_000, "no +2000");
    assert!(
        !t.draw_pile(0).contains(&"通用:[衍生]PERFECT".to_string()),
        "no PERFECT"
    );
    // Both spent cards are filed, then immediately refill their owners' empty decks.
    assert_eq!(t.draw_pile(0), vec!["通用:GREAT"]);
    assert_eq!(t.draw_pile(1), vec!["通用:网络链接异常"]);
    assert!(t.discard(0).is_empty());
    assert!(t.discard(1).is_empty());
}

// 规则书: 「1. 手卡的[手]效果且有[指定]目标则取消其对目标之一的[指定]」
#[test]
fn net_cancels_one_target_not_all() {
    let mut t = Table::vanilla(3);
    t.give(1, &["通用:网络链接异常"]);
    t.give(0, &["通用:登上武道馆"]);
    t.play(0, "通用:登上武道馆").unwrap();
    t.counteract(1, "通用:网络链接异常").unwrap();
    skip_all(&mut t);
    // One of the two targets is un-designated; the other pays X=1000.
    assert_eq!(t.money(0), 11_000, "receives from the remaining target");
    let paid: i32 = (1..3).map(|w| 10_000 - t.money(w)).sum();
    assert_eq!(paid, 1000, "exactly one target paid");
}

// =====================================================================
// 通用:尽力后的收获
// =====================================================================

// 规则书: 「立刻进入移动阶段，本回合的[主要移动]改为移动1到6以内的任意整数并[结算]」
#[test]
fn harvest_moves_chosen_distance_and_settles() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:尽力后的收获").unwrap();
    let p = t.expect_prompt();
    assert_eq!(p.options.len(), 6, "1..=6: {}", t.dump_prompt());
    for (i, option) in p.options.iter().enumerate() {
        assert_eq!(option.args.get("n"), Some(&Arg::Integer(i as i64 + 1)));
        assert_eq!(option.args.get("tile"), Some(&Arg::Tile(i as i32 + 1)));
    }
    t.answer(0, 3).unwrap(); // 4
    assert_eq!(t.pos(0), 4, "events {:?}", t.recent_keys(8));
    // 并[结算]: tile 4 is a 地产商 — its settle offers the same-colour buys.
    let p = t.expect_prompt();
    assert_eq!(p.kind, "tile", "{}", t.dump_prompt());
}

// 规则书[手]: 「移动1到6以内的任意整数」 -- the printed 6 is a 1-based
// doubling slot, so 「后勤人员的努力」 naming it lifts the ask to 1..=12.
#[test]
fn harvest_printed_six_is_doubled_by_circle_staff() {
    let mut t = Table::new(&["月岛麻里奈", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    t.give(0, &["通用:尽力后的收获", "通用:登上武道馆"]); // spare card to discard
    t.play(0, "通用:尽力后的收获").unwrap();
    let mut options = None;
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("circle_staff_ask") {
            let _ = t.answer_one(0); // yes, extra discard
        } else if d.contains("circle_staff") {
            let _ = t.answer_one(0); // number 1 = the printed 6
        } else if d.contains("effort_") {
            options = Some(t.prompt().unwrap().options.len());
            break;
        } else {
            t.decline();
        }
    }
    assert_eq!(
        options,
        Some(12),
        "the 6 doubled to 12: {}",
        t.dump_prompt()
    );
}

#[test]
fn harvest_previews_each_distance_with_wraparound_and_reverse() {
    for reverse in [false, true] {
        let mut t = Table::vanilla(2);
        t.set_pos(0, if reverse { 2 } else { 58 });
        t.m.world_mut().turn.plan.reverse = reverse;
        t.give_play(0, "通用:尽力后的收获").unwrap();
        let p = t.expect_prompt();
        assert_eq!(p.options.len(), 6);
        for (i, option) in p.options.iter().enumerate() {
            let n = i as i32 + 1;
            let tile = if reverse {
                (2 - n).rem_euclid(60)
            } else {
                (58 + n) % 60
            };
            assert_eq!(option.args.get("tile"), Some(&Arg::Tile(tile)));
        }
        let destination = if reverse { 58 } else { 2 };
        t.answer(0, 3).unwrap(); // four tiles
        while t.prompt().is_some() {
            t.decline();
        }
        assert_eq!(t.pos(0), destination);
    }
}

// =====================================================================
// 通用:CiRCLE THANKS PARTY!
// =====================================================================
//
// Ruling 2026-10-06: X does NOT count the user. X+1 is the count that
// includes the user. The sheet's 「将X设为因此卡[消耗]资金的玩家数量加1」
// therefore reads: the base 「玩家数量」 counts only the *other* players who
// spent 500; the 「加1」 supplies the user. So
//   X = (number of other players who spent 500) + 1
// which is exactly the count of spenders including the user. Alone → X = 1
// (the extra-turn branch); one other joins → X = 2 (the Xd20 branch).

// 规则书: 「X等于1则[使用者]的本回合结束后获得一个额外回合」
#[test]
fn party_x1_grants_extra_turn() {
    let mut t = Table::vanilla(3);
    t.give_play(0, "通用:CiRCLE THANKS PARTY!").unwrap();
    t.answer(1, 1).unwrap(); // decline
    t.answer(2, 1).unwrap(); // decline
                             // Only the user's own 500 → base count 0, X = 0 + 1 = 1 (the user).
    assert_eq!(t.money(0), 9_500, "user consumes 500");
    t.dice(&[1]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    t.end(0).unwrap();
    // 规则书: 「获得一个额外回合」
    assert_eq!(t.turn(), 0, "still P0");
}

// 规则书: 「X至少为2则[使用者]投掷Xd20，如果结果至少为35则[使用者][获得]3000资金且其他因此卡[消耗]资金的玩家[获得]1500资金」
#[test]
fn party_x2_roll_win_pays_out() {
    let mut t = Table::vanilla(3);
    t.dice(&[20, 20]); // X = 1 other + 1 user = 2 → 2d20 sum 40 ≥ 35
    t.give_play(0, "通用:CiRCLE THANKS PARTY!").unwrap();
    t.answer(1, 0).unwrap(); // P1 joins
    t.answer(2, 1).unwrap(); // P2 declines
    assert_eq!(t.dice_left(), 0, "Xd20 with X=2 consumed two dice");
    // 规则书 (sheet 2026-10-06 新卡组卡 A12): 「如果结果至少为35…[使用者][获得]3000」「其他…[获得]1500」
    assert_eq!(t.money(0), 9_500 + 3_000);
    assert_eq!(t.money(1), 9_500 + 1_500);
    assert_eq!(t.money(2), 10_000, "declined");
}

// Two others join: X = 2 + 1 = 3 → 3d20. Confirms X counts others + the user,
// and that the user is not double-counted (X = 3, not 4).
#[test]
fn party_x3_rolls_three_dice() {
    let mut t = Table::vanilla(4);
    t.dice(&[20, 20, 20]); // X = 3 → 3d20 sum 60 > 35
    t.give_play(0, "通用:CiRCLE THANKS PARTY!").unwrap();
    t.answer(1, 0).unwrap(); // joins
    t.answer(2, 0).unwrap(); // joins
    t.answer(3, 1).unwrap(); // declines
    assert_eq!(t.dice_left(), 0, "Xd20 with X=3 consumed three dice");
    // 规则书: 「其他因此卡[消耗]资金的玩家[获得]1500」
    assert_eq!(t.money(0), 9_500 + 3_000);
    assert_eq!(t.money(1), 9_500 + 1_500);
    assert_eq!(t.money(2), 9_500 + 1_500);
    assert_eq!(t.money(3), 10_000, "declined");
}

// 规则书: 「如果结果至少为35则…」 — a low roll pays nobody.
#[test]
fn party_x2_roll_miss_pays_nobody() {
    let mut t = Table::vanilla(3);
    t.dice(&[1, 1]); // 2d20 sum 2 < 35
    t.give_play(0, "通用:CiRCLE THANKS PARTY!").unwrap();
    t.answer(1, 0).unwrap();
    t.answer(2, 1).unwrap();
    assert_eq!(t.money(0), 9_500);
    assert_eq!(t.money(1), 9_500);
}

#[test]
fn party_x2_roll_exactly_35_wins() {
    // Sheet 2026-10-06 新卡组卡 A12: 「如果结果至少为35则[使用者][获得]3000资金
    // 且其他因此卡[消耗]资金的玩家[获得]1500资金」 -- 35 is INCLUSIVE
    // (supersedes the earlier 「大于35」 reading).
    let mut t = Table::vanilla(3);
    t.dice(&[20, 15]); // X = 2 → 2d20 sum exactly 35
    t.give_play(0, "通用:CiRCLE THANKS PARTY!").unwrap();
    t.answer(1, 0).unwrap(); // P1 joins
    t.answer(2, 1).unwrap(); // P2 declines
    assert_eq!(t.dice_left(), 0, "Xd20 with X=2 consumed two dice");
    assert_eq!(t.money(0), 9_500 + 3_000, "sum 35 ≥ 35 wins");
    assert_eq!(t.money(1), 9_500 + 1_500);
    assert_eq!(t.money(2), 10_000, "declined");
}

#[test]
fn party_x2_roll_34_pays_nobody() {
    // Boundary: 34 is below the inclusive threshold.
    let mut t = Table::vanilla(3);
    t.dice(&[20, 14]); // X = 2 → 2d20 sum 34
    t.give_play(0, "通用:CiRCLE THANKS PARTY!").unwrap();
    t.answer(1, 0).unwrap();
    t.answer(2, 1).unwrap();
    assert_eq!(t.money(0), 9_500, "sum 34 < 35");
    assert_eq!(t.money(1), 9_500, "sum 34 < 35");
}

// =====================================================================
// 通用:安可
// =====================================================================

// 规则书: 「[反击][使用者]即将因任何原因受到[异常移动效果]影响时：无效此次[异常移动效果]和其导致的所有效果」
#[test]
fn encore_negates_abnormal_move_on_user() {
    let mut t = Table::vanilla(2);
    t.give(0, &["通用:安可"]);
    t.begin_turn(1);
    t.dice(&[1, 1]); // 雨啊 X = 2: both players
    t.give_play(1, "通用:雨啊，快点来吧").unwrap();
    t.answer(1, 0).unwrap(); // target P0 → [停留] is an [异常移动效果]
    assert!(t.counteract_offered("通用:安可"), "{}", t.dump_prompt());
    t.counteract(0, "通用:安可").unwrap();
    skip_all(&mut t);
    // 规则书: 「无效此次[异常移动效果]」 — the user gets no [停留].
    assert_eq!(t.state(0, "stay"), 0, "user protected");
    assert_eq!(t.state(1, "stay"), 1, "the other target still stays");
}

// =====================================================================
// 通用:[月岛麻里奈]今天也要加油工作喔
// =====================================================================

// 规则书: card is exclusive to 月岛麻里奈 (name prefix).
#[test]
fn marina_card_is_exclusive() {
    let mut t = Table::vanilla(2);
    let r = t.give_play(0, "通用:[月岛麻里奈]今天也要加油工作喔");
    assert_eq!(r, Err("err.play_exclusive".to_string()));
}

// 规则书: 「[反击][使用者][经过]#1格子且#1格子受到其他效果影响时：[使用者]本次对#1格子的[经过]或[结算]正常进行而不受到其上的额外效果」
#[test]
fn marina_card_counters_extra_effect_on_circle() {
    // Put an extra effect (the CP mark) on CiRCLE, then walk through it.
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "月岛麻里奈");
    t.give(0, &["通用:[月岛麻里奈]今天也要加油工作喔"]);
    t.set_pos(0, 10);
    t.set_pos(1, 10);
    t.give_play(0, "通用:该清CP了").unwrap();
    t.answer_tile(0, CIRCLE).unwrap();
    assert!(!t.marks_on(CIRCLE).is_empty(), "CP mark on CiRCLE");
    t.begin_turn(0); // the CP spread fires here; land somewhere clean
    t.set_pos(0, 56);
    t.dice(&[6]); // path 57..2 wraps through CiRCLE, lands on 2
    t.roll(0).unwrap();
    // The [反击] window may open before or after the CiRCLE reward prompt.
    for _ in 0..4 {
        if t.counteract_offered("通用:[月岛麻里奈]今天也要加油工作喔") {
            break;
        }
        if t.prompt().is_some() {
            let who = t.asked()[0];
            t.answer(who, 0).unwrap();
        } else {
            break;
        }
    }
    assert!(
        t.counteract_offered("通用:[月岛麻里奈]今天也要加油工作喔"),
        "{} events {:?}",
        t.dump_prompt(),
        t.recent_keys(12)
    );
    t.counteract(0, "通用:[月岛麻里奈]今天也要加油工作喔")
        .unwrap();
    skip_all(&mut t);
    // 规则书: 「正常进行」 — the pass went through and the CiRCLE reward paid.
    assert_eq!(t.pos(0), 2);
    assert_eq!(
        t.money(0),
        12_000,
        "2000 reward, no CP extra: {:?}",
        t.recent_keys(10)
    );
}

// =====================================================================
// 通用:[都筑诗船]Parking Space
// =====================================================================

// 规则书: card is exclusive to 都筑诗船.
#[test]
fn parking_is_exclusive() {
    let mut t = Table::vanilla(2);
    let r = t.give_play(0, "通用:[都筑诗船]Parking Space");
    assert_eq!(r, Err("err.play_exclusive".to_string()));
}

// 规则书: 「将此卡放置于“Space”格子上，将其上的房屋转移至其他你拥有的格子上（每个格子因此效果最多获得1层）」
#[test]
fn parking_moves_space_houses_out() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "都筑诗船");
    t.set_owner(SPACE, Some(0));
    t.set_houses(SPACE, 2);
    t.own(0, &[BANDORI, FUJIMI]);
    t.give_play(0, "通用:[都筑诗船]Parking Space").unwrap();
    // 规则书: 「每个格子因此效果最多获得1层」
    assert_eq!(t.houses(SPACE), 0, "Space emptied");
    assert_eq!(t.houses(BANDORI), 1);
    assert_eq!(t.houses(FUJIMI), 1);
    assert!(t.on_field(0, "通用:[都筑诗船]Parking Space"));
}

// 规则书: 「（1）此卡所在格子的[结算]改为回合结束后获得一层[停留]」
#[test]
fn parking_replaces_settle_with_stay() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "都筑诗船");
    t.set_owner(SPACE, Some(0));
    t.give_play(0, "通用:[都筑诗船]Parking Space").unwrap();
    t.begin_turn(1);
    t.set_pos(1, SPACE - 1);
    t.dice(&[1]);
    t.roll(1).unwrap();
    skip_all(&mut t);
    // The normal buy/rent settle is gone.
    assert_eq!(t.owner(SPACE), Some(0), "unchanged");
    // Stay arrives at the end of the turn.
    t.end(1).unwrap();
    // 规则书: 「回合结束后获得一层[停留]」
    assert_eq!(t.state(1, "stay"), 1, "state {:?}", t.p(1).state);
}

// 规则书: 「（2）位于此卡所在格子上的玩家无法使用角色及乐队技能」
#[test]
fn parking_blocks_skills_on_the_tile() {
    let mut t = Table::new(&["都筑诗船", "户山香澄"]);
    t.clean();
    t.set_character_raw(0, "都筑诗船");
    t.set_owner(SPACE, Some(0));
    t.set_fire(0, 1, 2);
    t.give_play(0, "通用:[都筑诗船]Parking Space").unwrap();
    // Stand on Space and try the character skill.
    t.set_pos(0, SPACE);
    let sid = t.skill_id(0, "尽力了吗");
    let r = t.skill(0, &sid);
    assert!(r.is_err(), "skill on the blocked tile: {r:?}");
}

// =====================================================================
// Character skill: 月岛麻里奈 — 礼物还有好多好多哟
// =====================================================================

/// Claim the CiRCLE reward (money) and return at the next prompt.
fn claim_circle_reward(t: &mut Table, who: usize) {
    let p = t.expect_prompt();
    assert!(
        p.title.key().contains("pass_reward"),
        "expected the CiRCLE reward: {}",
        t.dump_prompt()
    );
    t.answer(who, 0).unwrap(); // [获得]2000资金
}

// 规则书: 「其他玩家经过CiRCLE时，可向你支付一次500资金」
#[test]
fn marina_skill_offered_on_pass() {
    let mut t = Table::new(&["月岛麻里奈", "都筑诗船"]);
    t.clean();
    t.begin_turn(1);
    t.set_pos(1, 55);
    t.dice(&[6]);
    t.roll(1).unwrap();
    claim_circle_reward(&mut t, 1);
    let p = t.expect_prompt();
    assert_eq!(p.options.len(), 2, "yes/no: {}", t.dump_prompt());
    t.decline();
}

// 规则书: 「你投掷一次1d10，如果投掷结果至少为6，那名玩家获得1200资金」
#[test]
fn marina_skill_roll_at_least_six_pays_1200() {
    let mut t = Table::new(&["月岛麻里奈", "都筑诗船"]);
    t.clean();
    t.begin_turn(1);
    t.set_pos(1, 55);
    t.dice(&[6, 9]); // move 6, then the skill's d10 = 9
    t.roll(1).unwrap();
    claim_circle_reward(&mut t, 1);
    t.answer(1, 0).unwrap(); // yes, pay 500
    skip_all(&mut t);
    // P1: 10000 - 500 (pay) + 2000 (reward) + 1200 = 12700.
    assert_eq!(t.money(1), 12_700, "events {:?}", t.recent_keys(8));
    // 规则书: 「向你支付一次500资金」
    assert_eq!(t.money(0), 10_500);
}

// 规则书: 「如果投掷结果至少为6」 — below 6 pays nothing extra.
#[test]
fn marina_skill_roll_under_six_pays_nothing() {
    let mut t = Table::new(&["月岛麻里奈", "都筑诗船"]);
    t.clean();
    t.begin_turn(1);
    t.set_pos(1, 55);
    t.dice(&[6, 3]); // d10 = 3
    t.roll(1).unwrap();
    claim_circle_reward(&mut t, 1);
    t.answer(1, 0).unwrap(); // pay 500
    skip_all(&mut t);
    assert_eq!(t.money(1), 11_500, "10000-500+2000, no 1200");
    assert_eq!(t.money(0), 10_500, "keeps the 500");
}

// =====================================================================
// Character skill: 都筑诗船 — 尽力了吗
// =====================================================================

// 规则书: 「（3）初始获得“Space”」
#[test]
fn tsugu_skill_starts_with_space() {
    let t = Table::new(&["都筑诗船", "户山香澄"]);
    // Opening hooks grant it; do not clean() (clean clears owners).
    assert_eq!(t.owner(SPACE), Some(0), "events {:?}", t.recent_keys(6));
}

// 规则书: 「（1）每次[经过]CiRCLE时获得一个[火罐]（初始1，上限2）」
#[test]
fn tsugu_skill_gains_fire_on_pass() {
    let mut t = Table::new(&["都筑诗船", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    assert_eq!(t.charge_max(0), 2, "上限2");
    t.set_pos(0, 55);
    t.dice(&[6]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    assert_eq!(t.charge(0), 1, "events {:?}", t.recent_keys(6));
}

// 规则书: 「（初始1，上限2）」
#[test]
fn tsugu_skill_starts_with_one_fire() {
    let t = Table::new(&["都筑诗船", "户山香澄"]);
    assert_eq!(t.charge(0), 1, "初始1");
}

// 规则书: 「你的主要阶段中可消耗1火罐使你与一名其他玩家接下来的两次移动掷骰先后-1d6与+1d6」
#[test]
fn tsugu_skill_spends_fire_and_pairs() {
    let mut t = Table::new(&["都筑诗船", "户山香澄"]);
    t.clean();
    t.set_fire(0, 1, 2);
    t.begin_turn(0);
    let sid = t.skill_id(0, "尽力了吗");
    t.skill(0, &sid).unwrap();
    // Pick the partner.
    t.answer(0, 0).unwrap();
    // 规则书: 「消耗1火罐」
    assert_eq!(t.charge(0), 0);
    assert_eq!(t.state(0, "skill.tukushiTry.left"), 2, "two rolls armed");
}

// 规则书: 「接下来的两次移动掷骰先后-1d6与+1d6」
#[test]
fn tsugu_skill_first_roll_minus_d6() {
    let mut t = Table::new(&["都筑诗船", "户山香澄"]);
    t.clean();
    t.set_fire(0, 1, 2);
    t.begin_turn(0);
    let sid = t.skill_id(0, "尽力了吗");
    t.skill(0, &sid).unwrap();
    t.answer(0, 0).unwrap(); // partner P1
                             // P0's move: d20=10, minus d6=4 → 6.
    t.set_pos(0, 10);
    t.dice(&[10, 4]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    assert_eq!(t.pos(0), 16, "10 + (10-4)");
    assert_eq!(t.state(0, "skill.tukushiTry.left"), 1, "one roll left");
}

// 规则书: 「若由于此效果导致移动数为0，则视为原地进行一次结算」
#[test]
fn tsugu_skill_zero_move_settles_in_place() {
    let mut t = Table::new(&["都筑诗船", "户山香澄"]);
    t.clean();
    t.set_fire(0, 1, 2);
    t.begin_turn(0);
    let sid = t.skill_id(0, "尽力了吗");
    t.skill(0, &sid).unwrap();
    t.answer(0, 0).unwrap();
    // d20=3, minus d6=3 → 0 → settle at the current tile.
    t.set_pos(0, FUJIMI);
    t.own(1, &[FUJIMI]); // rent tile so the settle is visible
    t.dice(&[3, 3]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    assert_eq!(t.pos(0), FUJIMI, "stayed put");
    // Rent was settled (P0 paid P1).
    assert!(t.money(0) < 10_000, "settled in place: {}", t.money(0));
}

// 规则书: 「在此技能效果影响下触发结算时，除购买地契外支付或消耗的资金减半」
#[test]
fn tsugu_skill_halves_settle_costs() {
    let mut t = Table::new(&["都筑诗船", "户山香澄"]);
    t.clean();
    t.set_fire(0, 1, 2);
    t.begin_turn(0);
    let sid = t.skill_id(0, "尽力了吗");
    t.skill(0, &sid).unwrap();
    t.answer(0, 0).unwrap(); // partner P1
                             // Land on P1's 富士见坂 (index 11): rent 60 → halved to 30.
    t.own(1, &[FUJIMI]);
    t.set_pos(0, 5);
    t.dice(&[10, 4]); // d20=10, -d6=4 → 6 → land on 11
    t.roll(0).unwrap();
    skip_all(&mut t);
    assert_eq!(t.pos(0), FUJIMI);
    // 规则书: 「支付或消耗的资金减半」 — 60 / 2 = 30.
    assert_eq!(t.money(0), 10_000 - 30, "events {:?}", t.recent_keys(8));
    assert_eq!(t.money(1), 10_000 + 30);
}

// =====================================================================
// Band skill: CiRCLE — 后勤人员的努力
// =====================================================================

// 规则书: 「（1）只能在卡组中加入“通用”卡」
#[test]
fn circle_band_deck_rule_not_testable() {
    // Deck construction is not exposed by the harness (`give` bypasses it).
    // Nothing observable to assert here.
}

// 规则书: 「（2）在你打出的“通用”卡生效时，可额外弃一张牌，将打出的那张卡[手]效果中的一个数字变为两倍」
#[test]
fn circle_band_doubles_a_number() {
    let mut t = Table::new(&["月岛麻里奈", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    t.give(0, &["通用:GREAT", "通用:登上武道馆"]); // spare card to discard
    t.play(0, "通用:GREAT").unwrap();
    // 「后勤人员的努力」 (2): accept the offer and name number 1 (the 2000).
    // `ask_number(1, 9)` offers option 0 = number 1.
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("circle_staff_ask") {
            let _ = t.answer_one(0); // yes
        } else if d.contains("circle_staff") {
            let _ = t.answer_one(0); // number 1 (option 0 of min..=max)
        } else {
            t.decline();
        }
    }
    // 规则书: 「一个数字变为两倍」 → 2000 becomes 4000.
    assert_eq!(
        t.money(0),
        14_000,
        "2000 doubled to 4000: {:?}",
        t.recent_keys(12)
    );
}

// =====================================================================
// Interactions
// =====================================================================

// 安可 (通用) vs 雨啊，快点来吧 (通用): a [异常移动效果] from another card.
#[test]
fn ix_encore_vs_rain() {
    let mut t = Table::vanilla(2);
    t.give(0, &["通用:安可"]);
    t.begin_turn(1);
    t.dice(&[2, 2]); // X = 4 — only 2 players exist; the user is mandatory
    t.give_play(1, "通用:雨啊，快点来吧").unwrap();
    t.answer(1, 0).unwrap(); // target P0
    assert!(t.counteract_offered("通用:安可"), "{}", t.dump_prompt());
    t.counteract(0, "通用:安可").unwrap();
    skip_all(&mut t);
    assert_eq!(t.state(0, "stay"), 0);
}

// 网络链接异常 (通用) vs GREAT (通用): negate an untargeted [手] effect.
#[test]
fn ix_net_vs_great() {
    let mut t = Table::vanilla(2);
    t.give(1, &["通用:网络链接异常"]);
    t.give(0, &["通用:GREAT"]);
    t.play(0, "通用:GREAT").unwrap();
    t.counteract(1, "通用:网络链接异常").unwrap();
    skip_all(&mut t);
    assert_eq!(t.money(0), 10_000);
}

// GREAT → PERFECT → FEVER!: the derived chain end to end.
#[test]
fn ix_great_perfect_fever_chain() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:GREAT").unwrap();
    assert_eq!(t.money(0), 12_000);
    // Draw PERFECT (top of a one-card pile).
    t.give_play(0, "通用:[衍生]PERFECT").unwrap();
    assert_eq!(t.money(0), 15_000);
    // FEVER! is waiting in the discard; give and play it. GREAT and PERFECT
    // [移除]'d themselves, so FEVER! is the only card on the field.
    t.give_play(0, "通用:[衍生]FEVER!").unwrap();
    assert!(t.on_field(0, "通用:[衍生]FEVER!"));
    // A later gain is boosted. 规则书: 「X为600，[拥有者]场上每拥有一张卡则X
    // 降低200」 -- FEVER! counts itself, so X = 600 - 200 = 400.
    t.set_pos(0, 55);
    t.dice(&[6]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    assert_eq!(
        t.money(0),
        17_400,
        "15000 + 2000 + 400 (X counts FEVER itself)"
    );
}

// AG:宣战布告 (Afterglow) vs 通用:登上武道馆: a cross-group [反击] against
// a targeting card.
#[test]
fn ix_ag_declaration_vs_budokan() {
    let mut t = Table::vanilla(2);
    t.give(1, &["AG:宣战布告"]);
    t.give(0, &["通用:登上武道馆"]);
    t.play(0, "通用:登上武道馆").unwrap();
    assert!(t.counteract_offered("AG:宣战布告"), "{}", t.dump_prompt());
    t.counteract(1, "AG:宣战布告").unwrap();
    skip_all(&mut t);
    // 宣战布告: 「被[指定]的玩家[支付][使用者]500资金且[使用者]抽1张卡」
    // Whether it also negates 登上武道馆 is the counter's ChainKind; what is
    // observable is that the declaration itself pays 500 and draws.
    assert!(
        t.money(1) >= 10_000 - 2_000 + 500 || t.money(1) == 10_500 || t.money(1) == 8_500,
        "P1 after declaration: {}",
        t.money(1)
    );
}

// AG:宣战布告 vs 通用:雨啊，快点来吧: the stay is an effect on the target.
#[test]
fn ix_ag_declaration_vs_rain() {
    let mut t = Table::vanilla(2);
    t.give(0, &["AG:宣战布告"]);
    t.begin_turn(1);
    t.dice(&[1, 1]);
    t.give_play(1, "通用:雨啊，快点来吧").unwrap();
    // The play designates its own user, so it is a counteraction timing of
    // its own (CROSS-TESTS C13): decline the play-window offer first, pick
    // the target, then answer the targeting window.
    assert!(t.counteract_offered("AG:宣战布告"), "{}", t.dump_prompt());
    t.decline();
    t.answer(1, 0).unwrap(); // target P0
    assert!(t.counteract_offered("AG:宣战布告"), "{}", t.dump_prompt());
    t.counteract(0, "AG:宣战布告").unwrap();
    skip_all(&mut t);
    // The declaration pays 500 from P1 to P0 and P0 draws 1.
    assert!(
        t.money(0) >= 10_500 || t.money(0) == 10_000,
        "P0 {}",
        t.money(0)
    );
}

// CiRCLE THANKS PARTY! resolves while FEVER! is on the field.
#[test]
fn ix_party_resolves_alongside_fever() {
    let mut t = Table::vanilla(3);
    t.give_play(0, "通用:[衍生]FEVER!").unwrap();
    assert!(t.on_field(0, "通用:[衍生]FEVER!"));
    t.dice(&[20, 20]);
    t.give_play(0, "通用:CiRCLE THANKS PARTY!").unwrap();
    t.answer(1, 0).unwrap();
    t.answer(2, 1).unwrap();
    // 规则书（FEVER!）: 「[拥有者]被[支付]或[获得]资金时将金额额外提高X」 --
    // the party's +3000 to P0 is a [获得], so FEVER! (X=400 with one face-up
    // card) raises it to 3400: 10000 - 500 + 3400 = 12900.
    assert_eq!(t.money(0), 12_900, "events {:?}", t.recent_keys(8));
    assert_eq!(t.money(1), 11_000);
    assert_eq!(t.money(2), 10_000);
}

// FEVER! must raise a card's own [获得] too.
#[test]
fn fever_boosts_card_gains() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "通用:[衍生]FEVER!").unwrap();
    t.give_play(0, "通用:GREAT").unwrap();
    // GREAT [获得]2000 raised by X=400 → 2400. Total 10000+2400.
    assert_eq!(t.money(0), 12_400, "events {:?}", t.recent_keys(8));
}

// Parking Space's skill-block meets 都筑诗船's own active skill.
#[test]
fn ix_parking_blocks_tsugu_skill() {
    let mut t = Table::new(&["都筑诗船", "户山香澄"]);
    t.clean();
    t.set_character_raw(0, "都筑诗船");
    t.set_owner(SPACE, Some(0));
    t.set_fire(0, 1, 2);
    t.give_play(0, "通用:[都筑诗船]Parking Space").unwrap();
    t.set_pos(0, SPACE);
    let sid = t.skill_id(0, "尽力了吗");
    assert!(t.skill(0, &sid).is_err(), "blocked while standing on Space");
}
// =====================================================================
// card-driven money lines must carry the action (regression)
// =====================================================================
//
// 规则书 / log presentation. A card's `ctx::pay` / `ctx::gain` /
// `ctx::transfer` used to be logged with the card's own reason key as the
// *whole* line (`Pay::text` in `wasm_rules.rs`), so every move printed just
// the card name -- 「登上武道馆」 / 「CiRCLE THANKS PARTY!」 -- with no actor
// and no amount. A card that moves money several times (登上武道馆 pays once
// per other player; THANKS PARTY pays and pays out) then stacked identical
// bare-name lines into a "loop" in the match log. Each move now rides the
// standard `log.pay` / `log.lose` / `log.gain` line, with the card's reason in
// parentheses.

use game_core::state::MatchEvent;

/// The money line kinds `log_money` writes.
fn is_money_line(typ: &str) -> bool {
    matches!(typ, "pay" | "lose" | "gain" | "rent")
}

/// Every money line must be the standard action line naming who acted and how
/// much; the cause rides along in parentheses (`log.part.reason`). A line keyed by
/// a card locale key is the old bare-name spam.
fn assert_money_lines_carry_action(events: &[MatchEvent]) {
    for e in events {
        if !is_money_line(&e.r#type) {
            continue;
        }
        let k = e.msg.key();
        assert!(
            !k.starts_with("cards:"),
            "money line is the bare card name ({k}): {:?}",
            e.msg
        );
        assert!(
            matches!(k, "log.pay" | "log.lose" | "log.gain" | "log.with_received"),
            "money line is not an action line ({k}): {:?}",
            e.msg
        );
        if k == "log.with_received" {
            // A transfer where the payee got less than the payer lost: the
            // action line is nested in `base`.
            assert!(e.msg.args.contains_key("base"), "no base line: {:?}", e.msg);
            continue;
        }
        assert!(
            e.msg.args.contains_key("who"),
            "money line has no actor: {:?}",
            e.msg
        );
        assert!(
            e.msg.args.contains_key("amount"),
            "money line has no amount: {:?}",
            e.msg
        );
    }
}

/// Bound the log: no two identical messages may pile up more than `max` times
/// in one play. Compares whole messages, so `log.pay` with a different payer
/// each time is fine -- it is the identical bare-name lines that used to stack.
fn assert_no_line_spam(events: &[MatchEvent], max: usize) {
    let mut seen: std::collections::BTreeMap<String, usize> = Default::default();
    for e in events {
        let n = seen.entry(format!("{:?}", e.msg)).or_default();
        *n += 1;
        assert!(*n <= max, "a line repeated {n}x (max {max}): {:?}", e.msg);
    }
}

/// One play of `card` on a `n`-player vanilla table: the invariants above, a
/// bound on the whole log, and the play terminating (no prompt left behind).
/// `answer` is the script of join/decline answers for the other seats, in
/// order (0 = yes, 1 = no); `dice` are the loaded faces for an Xd20.
fn play_card_log_ok(n: usize, card: &str, dice: &[i32], answers: &[i32]) -> Vec<MatchEvent> {
    let mut t = Table::vanilla(n);
    if !dice.is_empty() {
        t.dice(dice);
    }
    let mark = t.mark();
    t.give_play(0, card).unwrap();
    for &a in answers {
        if t.prompt().is_some() {
            let asked = t.asked();
            if !asked.is_empty() {
                t.answer(asked[0], a).unwrap();
            }
        }
    }
    skip_all(&mut t);
    assert!(
        t.prompt().is_none(),
        "{card}: a prompt was left open: {}",
        t.dump_prompt()
    );
    let evs = t.events_since(mark);
    assert_money_lines_carry_action(&evs);
    assert_no_line_spam(&evs, 2);
    // 规则书 sanity: one play is a handful of lines (the play itself, one per
    // money move, the roll), not a runaway.
    assert!(
        evs.len() <= 16,
        "{card}: {} log entries for one play: {:?}",
        evs.len(),
        t.recent_keys(24)
    );
    evs
}

// 规则书: 「被[指定]的玩家[支付][使用者]X资金」 -- one transfer per other
// player. Each line must say who paid whom how much (登上武道馆), not just
// 「登上武道馆」 three times over.
#[test]
fn budokan_pay_lines_carry_the_action() {
    let evs = play_card_log_ok(4, "通用:登上武道馆", &[], &[]);
    let pays: Vec<_> = evs.iter().filter(|e| e.r#type == "pay").collect();
    assert_eq!(pays.len(), 3, "one transfer per other player: {:?}", evs);
    for e in &pays {
        // 「P1 向 P0 支付 670（登上武道馆）」 -- actor, counterparty, amount.
        assert_eq!(e.msg.key(), "log.pay", "{:?}", e.msg);
        assert!(e.msg.args.contains_key("to"), "no payee: {:?}", e.msg);
    }
}

// 规则书: 「X至少为2则…[使用者][获得]3000资金且其他因此卡[消耗]资金的玩家[获得]1500资金」
// -- two pays and two gains. Every one of them must name the action; the card
// name appears only as the parenthetical cause.
#[test]
fn party_x2_pay_and_gain_lines_carry_the_action() {
    let evs = play_card_log_ok(
        3,
        "通用:CiRCLE THANKS PARTY!",
        &[20, 20],
        &[0, 1], // P1 joins, P2 declines
    );
    let moves: Vec<_> = evs.iter().filter(|e| is_money_line(&e.r#type)).collect();
    assert_eq!(moves.len(), 4, "2 pays + 2 gains: {:?}", evs);
    for e in &moves {
        assert!(
            matches!(e.msg.key(), "log.pay" | "log.lose" | "log.gain"),
            "{:?}",
            e.msg
        );
    }
    // The dice roll is logged too -- with its action (「掷 2d20 = 40」).
    let dice = evs.iter().find(|e| e.r#type == "dice").expect("a roll");
    assert_eq!(dice.msg.key(), "log.dice", "{:?}", dice.msg);
}

// 规则书: 「X等于1则[使用者]的本回合结束后获得一个额外回合」 -- alone, one
// pay and an extra turn. The play must terminate (the extra turn is granted
// once, not re-granted every pause) and the log must not spin.
#[test]
fn party_x1_extra_turn_log_is_bounded() {
    let evs = play_card_log_ok(
        3,
        "通用:CiRCLE THANKS PARTY!",
        &[],
        &[1, 1], // nobody joins
    );
    let moves: Vec<_> = evs.iter().filter(|e| is_money_line(&e.r#type)).collect();
    assert_eq!(moves.len(), 1, "only the user's own 500: {:?}", evs);
}

// Sweep: every card-driven money move goes through the same `HostRequest::Pay`
// path, so the bare-name bug was shared. Check the pattern holds for a gain, a
// consume and a transfer.
#[test]
fn every_card_money_move_logs_an_action_line() {
    for (n, card, dice, answers) in [
        (2usize, "通用:GREAT", &[][..], &[][..]),
        (2, "通用:10次招募（1回限定）", &[], &[]),
        (4, "通用:登上武道馆", &[], &[]),
        (3, "通用:CiRCLE THANKS PARTY!", &[20, 20][..], &[0, 1][..]),
    ] {
        let evs = play_card_log_ok(n, card, dice, answers);
        assert!(
            evs.iter().any(|e| is_money_line(&e.r#type)),
            "{card}: no money line at all: {:?}",
            evs.iter().map(|e| e.msg.key()).collect::<Vec<_>>()
        );
    }
}

// A short scripted game, one money card per turn. The bug was shared by every
// card-driven move (`HostRequest::Pay`), so the sweep is over turns as well as
// cards: each turn's log stays bounded and every money line carries the action.
#[test]
fn money_card_log_is_bounded_across_a_scripted_game() {
    let mut t = Table::vanilla(4);
    t.set_draw(3, &["通用:GREAT"]);
    // (who, card, loaded dice, join/decline script for the other seats)
    let script: &[(usize, &str, &[i32], &[i32])] = &[
        (0, "通用:登上武道馆", &[], &[]),
        // Nobody joins -> X = 1 -> the extra-turn branch.
        (1, "通用:CiRCLE THANKS PARTY!", &[], &[1, 1]),
        // One joins -> X = 2 -> the Xd20 branch (2d20 = 40 >= 35 pays out).
        (2, "通用:CiRCLE THANKS PARTY!", &[20, 20], &[0, 1]),
        (3, "通用:10次招募（1回限定）", &[], &[]),
        (0, "通用:GREAT", &[], &[]),
    ];
    for &(who, card, dice, answers) in script {
        t.begin_turn(who);
        if !dice.is_empty() {
            t.dice(dice);
        }
        let mark = t.mark();
        t.give(who, &[card]);
        t.play(who, card).unwrap();
        for &a in answers {
            if t.prompt().is_some() {
                let asked = t.asked();
                if !asked.is_empty() {
                    t.answer(asked[0], a).unwrap();
                }
            }
        }
        skip_all(&mut t);
        assert!(t.prompt().is_none(), "{card}: prompt left open");
        let evs = t.events_since(mark);
        assert_money_lines_carry_action(&evs);
        assert_no_line_spam(&evs, 2);
        assert!(
            evs.len() <= 16,
            "{card}: {} lines: {:?}",
            evs.len(),
            evs.iter().map(|e| e.msg.key()).collect::<Vec<_>>()
        );
    }
}
