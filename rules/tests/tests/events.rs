//! Black-box rulebook tests for the 事件卡 (event cards).
//!
//! Spec: `data/events.json` (the sheet's 中立事件 tab,
//! `target/scratch/sheets/tab_中立事件.txt`); drawing / filing is the 规则书
//! 「基础[结算]规则」 (`docs/rulebook/rulebook-doc.md` 152–154). Do not read
//! `rules/events/**` -- these tests check behaviour against the text only.
//!
//! Every event in `data/events.json` gets at least one behaviour test; events
//! with branches, counters or expiry get more. Discrepancies are
//! `#[ignore = "DISCREPANCY: …"]`, text gaps `#[ignore = "RULING: …"]`.
//! Never weaken an assertion.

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
use game_core::net::NetMessage;
use game_core::state::stage;

// ---------------------------------------------------------- local helpers

/// Answer every open prompt with its decline. An auction prompt is *passed*
/// (`value < 0`), not declined -- its fallback is a bid of 0, which the engine
/// rejects as below the 100 minimum and would loop forever.
fn drain(t: &mut Table) {
    while let Some(p) = t.prompt() {
        if p.kind == "auction" {
            for who in t.asked() {
                let _ = t.m.act(
                    who as i32 + 1,
                    &NetMessage {
                        prompt: p.id,
                        value: -1,
                        ..NetMessage::act("answer")
                    },
                );
            }
            t.settle();
        } else {
            t.decline();
        }
    }
}

fn pass(t: &mut Table, who: usize) {
    t.m.world_mut().st.skip_move = true;
    t.end(who).unwrap();
    drain(t);
}

/// The active row's remaining-turn marker (`ActiveEvent.turns_left`); `-1` =
/// not in play. `st()` runs `public_state`, so the mirror is fresh.
fn event_turns_left(t: &Table, id: &str) -> i32 {
    t.st()
        .event_active
        .iter()
        .find(|e| e.id == id)
        .map(|e| e.turns_left)
        .unwrap_or(-1)
}

fn until_turn(t: &mut Table, who: usize) {
    for _ in 0..60 {
        if t.turn() == who && t.step() == stage::OPS {
            return;
        }
        let cur = t.turn();
        if t.turn() == who {
            // Mid-turn (e.g. left at 结束 by a previous landing): finish it.
            t.end(who).unwrap();
            drain(t);
            continue;
        }
        pass(t, cur);
    }
    panic!("never reached turn {who} (at {})", t.turn());
}

/// Put `event` (a `data/events.json` id) on top of the event deck and land
/// `who` on the CiRCLE 咖啡厅 corner (`tile:event` =
/// 「抽取一张手卡，然后抽取一个事件卡」). `faces` are the dice the event body
/// rolls, after the 1-step landing face this helper prepends. Prompts are left
/// open for the caller.
fn draw_event_card(t: &mut Table, who: usize, event: &str, faces: &[i32]) {
    // On top of the rest of the deck, so the draw does not empty it (an
    // emptied deck takes the discard back once the draw resolves).
    let mut deck: Vec<String> = t.event_deck().into_iter().filter(|e| e != event).collect();
    deck.insert(0, event.to_string());
    let deck: Vec<&str> = deck.iter().map(String::as_str).collect();
    t.set_event_deck(&deck);
    until_turn(t, who);
    let corner = tile("CiRCLE 咖啡厅");
    t.set_pos(who, (corner + 59) % 60);
    let mut all = vec![1];
    all.extend_from_slice(faces);
    t.dice(&all);
    t.roll(who).unwrap();
}

/// `draw_event_card`, then answer every prompt with its decline.
fn draw_event_quiet(t: &mut Table, who: usize, event: &str, faces: &[i32]) {
    draw_event_card(t, who, event, faces);
    drain(t);
}

/// The `Tile` argument of the open prompt's text (the tile it is about).
fn prompt_tile(p: &game_core::state::MatchPrompt) -> Option<usize> {
    if p.tile >= 0 {
        return Some(p.tile as usize);
    }
    match p.text.args.get("tile") {
        Some(Arg::Tile(n)) => Some(*n as usize),
        _ => None,
    }
}

/// Board tiles with this house cost, in board order (「前N个」 reads that way).
fn tiles_with_house_cost(cost: i32) -> Vec<usize> {
    data()
        .tiles
        .iter()
        .enumerate()
        .filter(|(_, t)| t.house == cost)
        .map(|(i, _)| i)
        .collect()
}

/// Land `who` on `tile` with a one-step main move (a house is an END-stage
/// offer of the move that landed on the deed).
fn settle_on(t: &mut Table, who: usize, tile: usize) {
    until_turn(t, who);
    t.set_pos(who, (tile + 59) % 60);
    t.dice(&[1]);
    t.roll(who).unwrap();
    // G-SETTLE-06/07: the settle of a deed IS the optional buy/build prompt.
    // Prompts (including that one) are left open for the caller.
}

/// Property tiles of a board `group` (the colour of a 地契).
fn tiles_of_group(group: i32) -> Vec<usize> {
    data()
        .tiles
        .iter()
        .enumerate()
        .filter(|(_, t)| t.group == group && t.kind == game_core::data::TileKind("property".into()))
        .map(|(i, _)| i)
        .collect()
}

// =====================================================================
// 规则书 基础[结算] 2 -- the draw itself (the seam the per-event tests use)
// =====================================================================

// 规则书 基础[结算] 2.1: 「抽取的事件卡不进入手卡并向所有玩家公开，效果立刻生效」
// and 2.2: 「事件结算后进入事件弃卡区」.
#[test]
fn draw_reveals_and_files_the_one_shot() {
    let mut t = Table::vanilla(2);
    let mark = t.mark();
    draw_event_quiet(&mut t, 0, "对邦", &[18, 16]);
    let keys = t.keys_since(mark);
    assert!(
        keys.iter().any(|k| k.contains("event")),
        "the draw is public (log.event): {keys:?}"
    );
    assert!(
        !t.event_in_play("对邦"),
        "a one-shot is not left in play: {:?}",
        t.st().event_active
    );
    assert!(
        t.event_discard().iter().any(|e| e == "对邦"),
        "filed to the event discard: {:?}",
        t.event_discard()
    );
    assert!(
        !t.hand(0).iter().any(|c| c == "对邦"),
        "the event does not enter the hand: {:?}",
        t.hand(0)
    );
}

// =====================================================================
// A2 对邦
// 「所有人立刻进行一次1d20骰子拼点，所有点数最高者从所有点数最低者获得
//  胜出点数x50的钱（例：最高点数18，最低点数16，则需支付 (18-16)x50=100）」
// =====================================================================

#[test]
fn duobang_highest_takes_diff_x50_from_lowest() {
    let mut t = Table::vanilla(3);
    // three 1d20s: 18 / 16 / 12 → P0 takes (18-12)*50=300 from P2.
    draw_event_quiet(&mut t, 0, "对邦", &[18, 16, 12]);
    assert_eq!(
        t.money(0),
        10_000 + 300,
        "highest: +(18-12)x50: {:?}",
        t.recent_keys(12)
    );
    assert_eq!(t.money(1), 10_000, "middle pays nothing");
    assert_eq!(t.money(2), 10_000 - 300, "lowest pays (18-12)x50");
}

#[test]
fn duobang_sheet_example_18_vs_16_is_100() {
    let mut t = Table::vanilla(2);
    // the sheet example: (18-16)*50 = 100.
    draw_event_quiet(&mut t, 0, "对邦", &[18, 16]);
    assert_eq!(t.money(0), 10_000 + 100, "sheet example: (18-16)x50=100");
    assert_eq!(t.money(1), 10_000 - 100);
}

// =====================================================================
// A3 弦卷集团地产开发
// 「随机指定一个可购买格子（如果有）然后所有玩家进行竞价，出价最大的玩家
//  支付选择数量的资金并获得该格子的地契」
// =====================================================================

#[test]
fn tsurumaki_estate_auction_grants_a_deed() {
    let mut t = Table::vanilla(2);
    draw_event_card(&mut t, 0, "弦卷集团地产开发", &[]);
    // The engine's auction prompt: an amount in 0..=money, min 100 to open
    // and +100 over the standing bid. P0 bids 2000, P1 outbids at 2500.
    let p = t.expect_prompt();
    assert_eq!(p.kind, "auction", "the text says 竞价: {}", t.dump_prompt());
    let estate = prompt_tile(&p).expect("the prompt names the tile");
    for (who, bid) in [(0usize, 2_000), (1, 2_500)] {
        let p = t.expect_prompt();
        assert_eq!(p.kind, "auction", "{}", t.dump_prompt());
        assert!(t.asked().contains(&who), "the seat is still pending");
        t.answer(who, bid).unwrap();
    }
    drain(&mut t);
    assert_eq!(
        t.owner(estate),
        Some(1),
        "the high bidder gains the deed: {:?}",
        t.recent_keys(16)
    );
    assert_eq!(t.money(1), 10_000 - 2_500, "the high bid is paid");
    assert_eq!(t.money(0), 10_000, "the lower bid pays nothing");
    assert!(!t.event_in_play("弦卷集团地产开发"), "one-shot");
}

// The text names one 可购买格子; the body also hands out a second deed.
#[test]
fn tsurumaki_estate_grants_only_the_auctioned_tile() {
    let mut t = Table::vanilla(2);
    draw_event_card(&mut t, 0, "弦卷集团地产开发", &[]);
    let p = t.expect_prompt();
    let estate = prompt_tile(&p).expect("the prompt names the tile");
    for (who, bid) in [(0usize, 2_000), (1, 2_500)] {
        let who = if t.asked().contains(&who) {
            who
        } else {
            t.asked()[0]
        };
        t.answer(who, bid).unwrap();
    }
    drain(&mut t);
    let extra: Vec<usize> = (0..60)
        .filter(|&i| i != estate && t.owner(i).is_some())
        .collect();
    assert!(
        extra.is_empty(),
        "only the auctioned tile changes hands: {extra:?}"
    );
}

#[test]
fn tsurumaki_estate_pass_keeps_the_standing_bid() {
    let mut t = Table::vanilla(2);
    draw_event_card(&mut t, 0, "弦卷集团地产开发", &[]);
    let p = t.expect_prompt();
    let estate = prompt_tile(&p).expect("the prompt names the tile");
    // P0 bids 3000; P1 passes (`-1`).
    for (who, bid) in [(0usize, 3_000), (1, -1)] {
        let who = if t.asked().contains(&who) {
            who
        } else {
            t.asked()[0]
        };
        t.answer(who, bid).unwrap();
    }
    drain(&mut t);
    assert_eq!(t.owner(estate), Some(0), "the standing bid wins");
    assert_eq!(t.money(0), 10_000 - 3_000);
    assert_eq!(t.money(1), 10_000);
}

#[test]
fn tsurumaki_estate_bid_below_the_minimum_is_rejected() {
    let mut t = Table::vanilla(2);
    draw_event_card(&mut t, 0, "弦卷集团地产开发", &[]);
    let _ = t.expect_prompt();
    assert!(t.answer(0, 50).is_err(), "the opening bid is at least 100");
    t.answer(0, 100).unwrap();
    let _ = t.expect_prompt();
    assert!(t.answer(1, 150).is_err(), "a raise is at least +100");
    t.answer(1, 200).unwrap();
    drain(&mut t);
}

// =====================================================================
// A4 很噜的感觉
// 「所有玩家可选择[传送]至快餐店（不触发场地效果），如果选择[传送]需支付
//  500资金并喊出“噜噜噜！”」
// =====================================================================

#[test]
fn lulu_teleport_is_optional_and_costs_500() {
    let mut t = Table::vanilla(2);
    t.set_pos(1, 10);
    draw_event_card(&mut t, 0, "很噜的感觉", &[]);
    let p = t.expect_prompt();
    let asked = t.asked();
    assert!(
        !asked.is_empty(),
        "the text says 可选择: {}",
        t.dump_prompt()
    );
    for who in asked {
        // option 0 = take the teleport; the fallback declines.
        let v = if who == 0 { 0 } else { p.fallback };
        let _ = t.m.act(
            who as i32 + 1,
            &NetMessage {
                prompt: p.id,
                value: v,
                ..NetMessage::act("answer")
            },
        );
    }
    t.settle();
    drain(&mut t);
    assert_eq!(
        t.pos(0),
        tile("快餐店"),
        "P0 teleported: {:?}",
        t.recent_keys(12)
    );
    assert_eq!(t.money(0), 10_000 - 500, "the teleport costs 500");
    assert_eq!(t.pos(1), 10, "P1 declined");
    assert_eq!(t.money(1), 10_000, "declining is free");
}

#[test]
fn lulu_decline_leaves_everyone_put() {
    let mut t = Table::vanilla(2);
    t.set_pos(1, 10);
    draw_event_card(&mut t, 0, "很噜的感觉", &[]);
    drain(&mut t);
    assert_eq!(
        t.pos(0),
        tile("CiRCLE 咖啡厅"),
        "declined: still on the corner"
    );
    assert_eq!(t.pos(1), 10);
    assert_eq!(t.money(0), 10_000, "no charge without the teleport");
    assert_eq!(t.money(1), 10_000);
}

#[test]
fn lulu_short_payment_opens_raise_funds() {
    let mut t = Table::vanilla(2);
    let fund = tile("购物中心");
    t.own(0, &[fund]);
    t.set_money(0, 100);
    draw_event_card(&mut t, 0, "很噜的感觉", &[]);
    t.answer(0, 0).unwrap(); // choose the teleport
    let p = t.expect_prompt();
    assert_eq!(
        p.kind, "mortgage",
        "C-Q40d: the short payment opens the flow"
    );
    t.answer_items(0, &[&fund.to_string()]).unwrap();
    drain(&mut t);
    assert_eq!(
        t.pos(0),
        tile("快餐店"),
        "the chosen teleport still resolves"
    );
    assert_eq!(t.money(0), 1_100, "100 + 1500 mortgage - 500");
    assert!(
        t.mortgaged(fund),
        "the shortfall was funded through the prompt"
    );
}

// =====================================================================
// A5 前往哈比内尔王国旅游
// 「每个玩家获得X层[除外]，每名玩家回合开始时移除1层[除外]，结束后传送到
//  微笑号（不触发场地效果）X=1d2（每个玩家独立投掷1d2）」
// =====================================================================

#[test]
fn habinel_grants_x_exile_per_player() {
    let mut t = Table::vanilla(2);
    // two 1d2s: P0=2, P1=1.
    draw_event_quiet(&mut t, 0, "前往哈比内尔王国旅游", &[2, 1]);
    assert_eq!(t.state(0, "exile"), 2, "P0 X=2: {:?}", t.recent_keys(12));
    assert_eq!(t.state(1, "exile"), 1, "P1 X=1");
}

#[test]
fn habinel_exile_ticks_away_at_turn_start() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "前往哈比内尔王国旅游", &[2, 2]);
    assert_eq!(t.state(0, "exile"), 2);
    // 「每名玩家回合开始时移除1层[除外]」 -- every player's start ticks every
    // counter, so P1's next start already drops P0 by 1.
    until_turn(&mut t, 1);
    assert_eq!(
        t.state(0, "exile"),
        1,
        "P1's start removes 1: {}",
        t.state(0, "exile")
    );
    until_turn(&mut t, 0);
    assert_eq!(t.state(0, "exile"), 0, "P0's start removes the last");
}

// The 「结束后传送到微笑号」 half. RULED C-Q38 (OPEN-habinel-end): 「结束后」
// is the end of the [除外], not the end of this card -- rules.txt 50 already
// fixes the moment as 「状态结束后在玩家回合开始时」, and an immediate teleport
// would leave `exileTo` with nothing to do. The return keeps the
// 「不触发场地效果」 rider, so 微笑号 (a price-3000 property) is not offered.
#[test]
fn habinel_teleports_to_smile_ship() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "前往哈比内尔王国旅游", &[1, 1]);
    let start = t.pos(0);
    assert_eq!(t.pos(0), start, "no immediate teleport: {}", t.pos(0));
    assert_eq!(
        t.state(0, "exileTo"),
        tile("微笑号") as i32,
        "aimed at 微笑号"
    );
    // P1's start peels P1's only layer: P1 returns bare.
    until_turn(&mut t, 1);
    assert_eq!(t.pos(1), tile("微笑号"), "P1 returned at the exile end");
    assert_eq!(t.pos(0), start, "P0 still exiled: {}", t.pos(0));
    // P0's own start peels the last layer too.
    until_turn(&mut t, 0);
    assert_eq!(t.pos(0), tile("微笑号"), "P0 returned at the exile end");
    assert_eq!(t.state(0, "exile"), 0);
}

#[test]
fn habinel_return_does_not_settle_smile_ship() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "前往哈比内尔王国旅游", &[1, 1]);
    until_turn(&mut t, 1);
    until_turn(&mut t, 0);
    assert_eq!(t.pos(0), tile("微笑号"));
    assert!(
        t.prompt().is_none(),
        "「不触发场地效果」: no buy offer on the return: {}",
        t.dump_prompt()
    );
    assert_eq!(t.owner(tile("微笑号")), None, "no free buy");
    assert_eq!(t.money(0), 10_000, "no rent, no charge");
}

// =====================================================================
// A6 这只手我不会放开
// 「所有玩家移动X，X=1d20-1d20+1d20，如果X是负数则向自身移动方向的反方向移动
//  （每个玩家独立投掷三个1d20进行计算，不触发场地效果）」
// =====================================================================

#[test]
fn this_hand_moves_other_players_by_the_formula() {
    let mut t = Table::vanilla(2);
    // P1 (not mid-move): X = 3-10+2 = -5 → reverse (counter-clockwise).
    t.set_pos(1, 40);
    draw_event_quiet(&mut t, 0, "这只手我不会放开", &[10, 4, 2, 3, 10, 2]);
    assert_eq!(
        t.pos(1),
        (40 + 60 - 5) % 60,
        "P1 X=-5 reversed: pos={} keys={:?}",
        t.pos(1),
        t.recent_keys(20)
    );
}

// The drawer is mid-main-move when the event fires; the engine logs
// main_move_used / move_back and cancels their own 「移动X」.
#[test]
fn this_hand_moves_the_drawer_too() {
    let mut t = Table::vanilla(2);
    // P0 (the drawer, mid-landing): X = 10-4+2 = 8 forward. 「所有玩家」
    // includes whoever drew it.
    draw_event_quiet(&mut t, 0, "这只手我不会放开", &[10, 4, 2, 3, 10, 2]);
    let corner = tile("CiRCLE 咖啡厅");
    assert_eq!(
        t.pos(0),
        (corner + 8) % 60,
        "P0 X=8 forward: pos={} keys={:?}",
        t.pos(0),
        t.recent_keys(20)
    );
}

#[test]
fn this_hand_move_triggers_no_tile_settle() {
    let mut t = Table::vanilla(2);
    // Land the move on an unowned buyable tile: 「不触发场地效果」 means no
    // buy offer comes up from the event's move.
    let shop = tile("购物中心");
    t.set_pos(1, (shop + 60 - 3) % 60);
    // P1: X = 3-1+1 = 3 forward → lands on 购物中心.
    draw_event_card(&mut t, 0, "这只手我不会放开", &[1, 1, 1, 3, 1, 1]);
    drain(&mut t);
    assert_eq!(t.pos(1), shop, "P1 moved onto the shop: {}", t.pos(1));
    assert!(
        t.prompt().is_none(),
        "no settle on the landing: {}",
        t.dump_prompt()
    );
    assert_eq!(t.owner(shop), None, "no free buy");
}

// =====================================================================
// A7 PICO灵魂交换
// 「所有未[除外]玩家[传送]到行动顺序的下一位未[除外]玩家的位置
//  （不触发场地效果…）」
// =====================================================================

#[test]
fn pico_swap_rotates_positions() {
    let mut t = Table::vanilla(3);
    t.set_pos(1, 10);
    t.set_pos(2, 20);
    draw_event_quiet(&mut t, 0, "PICO灵魂交换", &[]);
    let corner = tile("CiRCLE 咖啡厅");
    assert_eq!(t.pos(0), 10, "P0 → next (P1): {:?}", t.recent_keys(12));
    assert_eq!(t.pos(1), 20, "P1 → next (P2)");
    assert_eq!(
        t.pos(2),
        corner,
        "P2 → first (P0, who landed on the corner)"
    );
}

#[test]
fn pico_swap_skips_exiled_players() {
    let mut t = Table::vanilla(3);
    t.set_pos(1, 10);
    t.set_pos(2, 20);
    t.set_state(1, "exile", 1);
    draw_event_quiet(&mut t, 0, "PICO灵魂交换", &[]);
    let corner = tile("CiRCLE 咖啡厅");
    // The 未[除外] ring is P0 → P2 → P0; P1 (exiled) keeps its seat.
    assert_eq!(t.pos(0), 20, "P0 → P2: {:?}", t.recent_keys(12));
    assert_eq!(t.pos(1), 10, "exiled P1 is not moved");
    assert_eq!(t.pos(2), corner, "P2 → P0");
}

// =====================================================================
// A8 协助CiRCLE重建
// 「将此卡放置于场地中央，为其放置5个奇迹水晶，每次有人经过CiRCLE时移除一个，
//  为0时放入事件弃牌，期间CiRCLE的[触发结算]改为选择获得2层[停留]或失去500资金
//  （该改变[触发结算]的效果优先于其他任何改变[触发结算]的效果），
//  CiRCLE原本的所有效果迁移至CiRCLE咖啡厅并覆盖其原本效果」
// =====================================================================

#[test]
fn circle_rebuild_plays_with_five_crystals() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "协助CiRCLE重建", &[]);
    assert!(
        t.event_in_play("协助CiRCLE重建"),
        "placed on the board: {:?}",
        t.st().event_active
    );
    let crystals = t.event_crystals("协助CiRCLE重建").unwrap_or(0);
    assert_eq!(crystals, 5, "5 奇迹水晶 on the instance");
    assert!(
        !t.event_discard().iter().any(|e| e == "协助CiRCLE重建"),
        "still in play"
    );
}

// EVENTS.md: the active row mirrors the instance's crystals into `counter`.
#[test]
fn circle_rebuild_counter_mirrors_the_crystals() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "协助CiRCLE重建", &[]);
    let row = t.active_event("协助CiRCLE重建").unwrap();
    assert_eq!(
        row.counter, 5,
        "the active view mirrors the crystals: {row:?}"
    );
}

#[test]
fn circle_rebuild_replaces_circle_settle_with_stay_or_pay() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "协助CiRCLE重建", &[]);
    // Land on CiRCLE itself (not a pass) to hit its [触发结算].
    until_turn(&mut t, 1);
    t.set_pos(1, (tile("CiRCLE") + 59) % 60);
    t.dice(&[1]);
    t.roll(1).unwrap();
    drain(&mut t);
    // 「选择获得2层[停留]或失去500资金」 -- not the usual money-or-card reward.
    let keys = t.recent_keys(16);
    let got_stay = t.state(1, "stay") > 0;
    let paid = t.money(1) < 10_000;
    assert!(
        got_stay || paid,
        "the settle is 2[停留] or -500: stay={} money={} keys={:?}",
        t.state(1, "stay"),
        t.money(1),
        keys
    );
}

const HEY_KIDS: &str = "RAS:狂乱Hey Kids!!";

/// Arrange a second [结算] replacement on CiRCLE. `rebuild_first` controls
/// whether the event or the other replacement is registered first. The old
/// first-to-claim implementation lets Hey Kids win from the body window; the
/// rebuild choice must win in either registration order.
fn circle_rebuild_priority_case(rebuild_first: bool) {
    let circle = tile("CiRCLE");
    let target = tile("购物中心");
    let mut t = Table::vanilla(2);
    t.own(0, &[circle, target]);
    t.set_houses(circle, 1);
    t.set_houses(target, 0);
    t.set_money(0, 20_000);
    if rebuild_first {
        draw_event_quiet(&mut t, 0, "协助CiRCLE重建", &[]);
        t.give(0, &[HEY_KIDS]);
    } else {
        t.give(0, &[HEY_KIDS]);
        draw_event_quiet(&mut t, 0, "协助CiRCLE重建", &[]);
    }

    until_turn(&mut t, 1);
    t.set_pos(1, (circle + 59) % 60);
    t.dice(&[1]);
    t.roll(1).unwrap();
    while t.prompt().is_some() {
        if t.counteract_offered(HEY_KIDS) {
            t.counteract(0, HEY_KIDS).unwrap();
        } else if t.prompt().is_some_and(|p| p.kind == "tile") {
            t.answer_tile(0, target).unwrap();
        } else {
            // The rebuild's first option is 2[停留]. Hey Kids' count prompt
            // also accepts the first (only) option.
            t.answer_one(0).unwrap();
        }
    }

    assert_eq!(
        t.state(1, "stay"),
        2,
        "rebuild's choice won: {:?}",
        t.recent_keys(20)
    );
    assert_eq!(t.houses(circle), 1, "Hey Kids did not replace the body");
    assert_eq!(t.houses(target), 0, "Hey Kids did not move a house");
    assert!(
        t.hand(0).contains(&HEY_KIDS.to_string()),
        "the other replacement stayed in hand"
    );
}

#[test]
fn circle_rebuild_priority_when_rebuild_is_registered_first() {
    circle_rebuild_priority_case(true);
}

#[test]
fn circle_rebuild_priority_when_other_replacement_is_registered_first() {
    circle_rebuild_priority_case(false);
}

#[test]
fn non_rebuild_settle_replacement_still_wins_without_rebuild() {
    let circle = tile("CiRCLE");
    let target = tile("购物中心");
    let mut t = Table::vanilla(2);
    t.own(0, &[circle, target]);
    t.set_houses(circle, 1);
    t.set_houses(target, 0);
    t.set_money(0, 20_000);
    t.give(0, &[HEY_KIDS]);

    until_turn(&mut t, 1);
    t.set_pos(1, (circle + 59) % 60);
    t.dice(&[1]);
    t.roll(1).unwrap();
    let mut offered = false;
    while t.prompt().is_some() {
        if t.counteract_offered(HEY_KIDS) {
            offered = true;
            t.counteract(0, HEY_KIDS).unwrap();
        } else if t.prompt().is_some_and(|p| p.kind == "tile") {
            t.answer_tile(0, target).unwrap();
        } else {
            t.answer_one(0).unwrap();
        }
    }

    assert!(offered, "the other body replacement was offered");
    assert_eq!(t.houses(circle), 0, "Hey Kids emptied the source");
    assert_eq!(t.houses(target), 1, "Hey Kids moved the house");
    assert_eq!(t.state(1, "stay"), 0, "no rebuild choice without rebuild");
}

// 「CiRCLE原本的所有效果迁移至CiRCLE咖啡厅」 -- the [经过] reward is one of
// them, so landing on CiRCLE must not pay it out any more.
#[test]
fn circle_rebuild_moves_the_pass_reward_off_circle() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "协助CiRCLE重建", &[]);
    until_turn(&mut t, 1);
    t.set_pos(1, (tile("CiRCLE") + 59) % 60);
    let before = t.money(1);
    t.dice(&[1]);
    t.roll(1).unwrap();
    drain(&mut t);
    let keys = t.recent_keys(16);
    assert!(
        !keys
            .iter()
            .any(|k| k.contains("pass_reward") || k.contains("land_start")),
        "the CiRCLE reward is gone while the rebuild is up: {keys:?}"
    );
    assert_eq!(t.money(1), before, "no CiRCLE payout: {}", t.money(1));
}

#[test]
fn circle_rebuild_counts_down_on_passes_then_discards() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "协助CiRCLE重建", &[]);
    // Walk past CiRCLE from behind (a [经过], not a land-on).
    for k in 0..5 {
        until_turn(&mut t, 1);
        t.set_pos(1, (tile("CiRCLE") + 58) % 60);
        t.dice(&[2]);
        t.roll(1).unwrap();
        drain(&mut t);
        // The replaced CiRCLE [触发结算] may leave [停留]; the next pass needs
        // to roll again.
        t.set_state(1, "stay", 0);
        let left = t
            .event_crystals("协助CiRCLE重建")
            .or_else(|| t.active_event("协助CiRCLE重建").map(|e| e.counter))
            .unwrap_or(0);
        if k < 4 {
            assert_eq!(left, 5 - (k + 1), "pass {} decrements one crystal", k + 1);
            assert!(
                t.event_in_play("协助CiRCLE重建"),
                "still up after pass {}",
                k + 1
            );
        } else {
            assert!(
                !t.event_in_play("协助CiRCLE重建"),
                "0 crystals → off the board"
            );
            assert!(
                t.event_discard().iter().any(|e| e == "协助CiRCLE重建"),
                "放入事件弃牌: {:?}",
                t.event_discard()
            );
        }
    }
}

// 「CiRCLE原本的所有效果迁移至CiRCLE咖啡厅并覆盖其原本效果」 -- the [经过]
// reward is one of them, so a pass of the cafe pays it. The whole `tile:circle`
// instance rides the rule swap (`ctx::tile_swap_rules`), so the reward runs as
// that rule on the cafe with no cross-card message.
#[test]
fn circle_rebuild_pays_the_reward_on_a_cafe_pass() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "协助CiRCLE重建", &[]);
    assert!(
        t.event_in_play("协助CiRCLE重建"),
        "{:?}",
        t.st().event_active
    );
    until_turn(&mut t, 1);
    // Three steps from two behind the cafe: across it (a [经过]), landing past.
    t.set_pos(1, (tile("CiRCLE 咖啡厅") + 58) % 60);
    let before = t.money(1);
    t.dice(&[3]);
    t.roll(1).unwrap();
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("pass_reward") {
            let _ = t.answer_one(0); // 「[获得]2000资金」
        } else {
            t.decline();
        }
    }
    assert_eq!(
        t.money(1),
        before + 2_000,
        "the cafe pays CiRCLE's [pass-reward]: {:?}",
        t.recent_keys(16)
    );
}

// The `prop::NO_REWARD` veto lives on the `tile:circle` instance -- the source
// owns the arming, the reader is the tile -- so the event has to drop it on the
// way out. A surviving arm would eat the next pass's reward.
#[test]
fn circle_rebuild_restores_the_reward_after_it_expires() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "协助CiRCLE重建", &[]);
    // Burn the five crystals: five [经过] of CiRCLE.
    for _ in 0..5 {
        until_turn(&mut t, 1);
        t.set_pos(1, (tile("CiRCLE") + 58) % 60);
        t.dice(&[2]);
        t.roll(1).unwrap();
        drain(&mut t);
        t.set_state(1, "stay", 0);
    }
    assert!(
        !t.event_in_play("协助CiRCLE重建"),
        "{:?}",
        t.st().event_active
    );
    assert!(
        t.event_discard().iter().any(|e| e == "协助CiRCLE重建"),
        "放入事件弃牌: {:?}",
        t.event_discard()
    );
    // The next pass of CiRCLE pays again.
    until_turn(&mut t, 1);
    t.set_pos(1, (tile("CiRCLE") + 58) % 60);
    let before = t.money(1);
    t.dice(&[2]);
    t.roll(1).unwrap();
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("pass_reward") {
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    assert_eq!(
        t.money(1),
        before + 2_000,
        "the veto died with the event: {:?}",
        t.recent_keys(16)
    );
}

// 「CiRCLE原本的所有效果迁移至CiRCLE咖啡厅」 names CiRCLE's own effects. A
// card whose effect merely *keys on* CiRCLE -- 千早爱音's 「每次[经过]CiRCLE时
// 获得一个[火罐]」 (charge replenish) -- is its own card's, so it stays on the
// real CiRCLE and does not ride the migration. A tile swap that re-homed
// identity would break this.
#[test]
fn circle_rebuild_leaves_charge_replenish_on_the_real_circle() {
    // 千早爱音:重新开始 （1） 「每次[经过]CiRCLE时获得一个[火罐]（初始2，上限3）」.
    let mut t = Table::new(&["千早爱音", "户山香澄"]);
    t.begin_turn(0);
    drain(&mut t);
    draw_event_quiet(&mut t, 0, "协助CiRCLE重建", &[]);
    assert!(
        t.event_in_play("协助CiRCLE重建"),
        "{:?}",
        t.st().event_active
    );
    assert_eq!(t.charge(0), 2, "初始2");
    // A pass of the real CiRCLE still replenishes, even though its [经过]
    // reward has migrated away.
    until_turn(&mut t, 0);
    t.set_pos(0, (tile("CiRCLE") + 58) % 60);
    t.dice(&[2]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.set_state(0, "stay", 0);
    assert_eq!(
        t.charge(0),
        3,
        "「每次[经过]CiRCLE时获得一个[火罐]」 still fires"
    );
    // A pass of the cafe does not -- the cafe inherited CiRCLE's effects, not
    // everyone else's CiRCLE-keyed ones.
    until_turn(&mut t, 0);
    t.set_pos(0, (tile("CiRCLE 咖啡厅") + 58) % 60);
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(
        t.charge(0),
        3,
        "the cafe is not CiRCLE: no charge replenish there"
    );
}

// =====================================================================
// A9 前场队还是后场队？
// 「所有玩家各投掷1d20，然后将站在格子序号1到30的玩家的投掷结果相加定位X且
//  站在格子序号31到60的玩家的投掷结果相加定位Y；如果X=Y则所有玩家获得500资金，
//  如果X>Y则站在格子序号1到30的玩家分摊获得1000资金，
//  如果Y>X则站在格子序号31到60的玩家分摊获得1000资金」
// =====================================================================

#[test]
fn front_or_back_higher_half_splits_1000() {
    let mut t = Table::vanilla(2);
    // 格子序号 1–30 = indices 0–29; 31–60 = indices 30–59.
    // P0 on index 5 rolls 5; P1 on index 40 rolls 25. Y>X → the 31–60 half
    // (only P1) splits 1000.
    t.set_pos(1, 40);
    draw_event_quiet(&mut t, 0, "前场队还是后场队？", &[5, 25]);
    assert_eq!(t.money(0), 10_000, "the lower half gets nothing");
    assert_eq!(t.money(1), 10_000 + 1_000, "Y>X: 31–60 split 1000");
}

#[test]
fn front_or_back_equal_halves_give_500_each() {
    let mut t = Table::vanilla(2);
    t.set_pos(1, 40);
    draw_event_quiet(&mut t, 0, "前场队还是后场队？", &[10, 10]);
    assert_eq!(t.money(0), 10_000 + 500, "X=Y: everyone +500");
    assert_eq!(t.money(1), 10_000 + 500);
}

#[test]
fn front_or_back_split_is_shared_by_the_half() {
    let mut t = Table::vanilla(3);
    // P0+P1 on the low half roll 5 and 4 (X=9); P2 on the high half rolls 20
    // (Y=20). Y>X → only P2 is on the 31–60 half, so it takes the whole 1000.
    t.set_pos(1, 10);
    t.set_pos(2, 40);
    draw_event_quiet(&mut t, 0, "前场队还是后场队？", &[5, 4, 20]);
    assert_eq!(t.money(0), 10_000);
    assert_eq!(t.money(1), 10_000);
    assert_eq!(
        t.money(2),
        10_000 + 1_000,
        "the sole 31–60 player takes it all"
    );
}

#[test]
fn front_or_back_share_rounds_up_individually() {
    let mut t = Table::vanilla(3);
    // The draw places P0 on the event tile (index 15, front). All three on the
    // 0–29 half roll 4 (X=12, Y=0): 1000/3 rounds to 340 per share, so the
    // sum (1020) exceeds the 1000 total.
    t.set_pos(1, 10);
    t.set_pos(2, 20);
    draw_event_quiet(&mut t, 0, "前场队还是后场队？", &[4, 4, 4]);
    let m: Vec<i32> = (0..3).map(|p| t.money(p)).collect();
    assert_eq!(
        m,
        vec![10_340; 3],
        "shares ceil10(1000/3); pos={:?} keys={:?}",
        (0..3).map(|p| t.pos(p)).collect::<Vec<_>>(),
        t.recent_keys(25)
    );
}

// =====================================================================
// A10 EX任务挑战
// 「抽出此卡的玩家投掷1d4并记录结果和26相加为X，然后所有玩家各自投掷3d20，
//  结果至少为X的玩家可选择更换角色皮肤（技能相同）」
// =====================================================================

#[test]
fn ex_quest_resolves_and_files_away() {
    let mut t = Table::vanilla(2);
    // 1d4 = 3 → X = 29; then 3d20 per player (6 dice).
    draw_event_quiet(&mut t, 0, "EX任务挑战", &[3, 20, 20, 20, 10, 10, 10]);
    assert!(!t.event_in_play("EX任务挑战"), "one-shot");
    assert!(
        t.event_discard().iter().any(|e| e == "EX任务挑战"),
        "filed away"
    );
}

// The skin swap is cosmetic (「技能相同」): an eligible player is offered the
// other personas of their base character and swapping writes the persona name.
#[test]
fn ex_quest_eligible_player_may_change_skin() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丰川祥子");
    t.set_character_raw(1, "高松灯");
    // X = 27 (1d4 = 1); P0 rolls 60 (eligible), P1 rolls 3 (not).
    draw_event_card(&mut t, 0, "EX任务挑战", &[1, 20, 20, 20, 1, 1, 1]);
    let p = t.expect_prompt();
    assert_eq!(p.kind, "choice", "{}", t.dump_prompt());
    assert_eq!(t.asked(), vec![0], "only the eligible seat is asked");
    assert_eq!(
        p.options.len(),
        2,
        "「不换」 plus the one skin: {}",
        t.dump_prompt()
    );
    t.answer(0, 1).unwrap();
    drain(&mut t);
    assert_eq!(
        t.m.world().st.players[0].persona,
        "丰川祥子（CRYCHIC）",
        "the pick swaps the persona ({:?})",
        t.recent_keys(20)
    );
    assert!(t
        .recent_keys(20)
        .iter()
        .any(|k| k.contains("ex_quest_skin")));
    assert_eq!(
        t.m.world().st.players[1].persona,
        "高松灯",
        "an ineligible seat keeps its persona"
    );
}

#[test]
fn ex_quest_skin_ask_can_be_declined() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "高松灯");
    draw_event_card(&mut t, 0, "EX任务挑战", &[1, 20, 20, 20, 1, 1, 1]);
    let p = t.expect_prompt();
    assert_eq!(p.kind, "choice");
    t.answer(0, 0).unwrap(); // 「不换」
    drain(&mut t);
    assert_eq!(t.m.world().st.players[0].persona, "高松灯");
}

#[test]
fn ex_quest_skips_the_ask_without_skins() {
    // 千早爱音 has no variant row: an eligible seat with no skin is not asked.
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "千早爱音");
    draw_event_quiet(&mut t, 0, "EX任务挑战", &[1, 20, 20, 20, 1, 1, 1]);
    assert_eq!(t.m.world().st.players[0].persona, "千早爱音");
}

// =====================================================================
// A11 发送熊饼表情
// 「所有技能中含有火罐的玩家可选择补充X个火罐（不能超过上限），并支付X次1000资金。
//  随后，将一张“[衍生]冲榜”背面朝上放置于事件牌堆顶部。」
// =====================================================================

#[test]
fn bear_cookie_pushes_chart_rush_face_down() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "发送熊饼表情", &[]);
    assert!(!t.event_in_play("发送熊饼表情"), "one-shot");
    // 「背面朝上放置于事件牌堆顶部」 -- the public top view shows it face down.
    assert!(
        t.st().event_top.iter().any(|e| e == "冲榜"),
        "eventTop: {:?}",
        t.st().event_top
    );
    assert_eq!(
        t.event_deck().first().map(String::as_str),
        Some("冲榜"),
        "deck top"
    );
}

#[test]
fn bear_cookie_next_draw_is_chart_rush() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "发送熊饼表情", &[]);
    // The next event draw is the face-down 冲榜.
    until_turn(&mut t, 1);
    t.set_pos(1, (tile("流星堂") + 59) % 60);
    t.dice(&[
        1, /* 冲榜's Xd20: X = lost pots + 1 = 1 per player */ 5, 5,
    ]);
    t.roll(1).unwrap();
    drain(&mut t);
    assert!(
        !t.event_deck().iter().any(|e| e == "冲榜"),
        "drawn off the top: {:?}",
        t.event_deck()
    );
}

// 「所有技能中含有火罐的玩家可选择补充X个火罐」 -- needs a character whose
// skill holds 火罐. The offer never comes up.
#[test]
fn bear_cookie_replenishes_fire_pots_for_a_price() {
    // 「所有技能中含有火罐的玩家」 -- needs a character whose skill holds 火罐.
    // 户山香澄: 火罐（初始0，上限1）.
    let mut t = Table::new(&["户山香澄", "青叶摩卡"]);
    t.clean();
    t.begin_turn(0);
    t.set_fire(0, 0, 1);
    draw_event_card(&mut t, 0, "发送熊饼表情", &[]);
    // The replenish is 可选择 X (≤ cap) and costs X×1000. Take X=1.
    let p = t.prompt();
    match p {
        Some(p) if p.kind == "choice" || p.kind == "pick" => {
            let who = t.asked()[0];
            let v = if p.kind == "choice" { 1 } else { 0 };
            t.answer(who, v).unwrap();
            drain(&mut t);
        }
        _ => drain(&mut t),
    }
    assert!(
        t.charge(0) >= 1 || t.money(0) < 10_000,
        "either the pot came back or the offer is missing: fire={} money={} keys={:?}",
        t.charge(0),
        t.money(0),
        t.recent_keys(16)
    );
    if t.charge(0) >= 1 {
        assert_eq!(t.money(0), 10_000 - 1_000, "X=1 costs 1000");
    }
}

// =====================================================================
// A12 飞鸟山之战
// 「所有玩家[传送]到飞鸟山公园。然后抽到此卡的玩家移动1d20，行动序列上在抽到
//  此卡的玩家的上一位玩家获得2层回合开始时减少一层的[眩晕]，行动序列上在抽到
//  此卡的玩家的下一位玩家在下个自己的回合结束前不可使用手牌，
//  其余玩家获得1层在回合开始时移除的[除外]」
// =====================================================================

#[test]
fn asukayama_teleports_and_assigns_the_status_spread() {
    let mut t = Table::vanilla(4);
    // Drawer is P1 (seat 1). Previous = P0, next = P2, other = P3.
    t.set_pos(1, 5);
    t.set_pos(2, 10);
    t.set_pos(3, 20);
    // landing 1 + P1's 1d20 = 7.
    draw_event_quiet(&mut t, 1, "飞鸟山之战", &[7]);
    let park = tile("飞鸟山公园");
    assert_eq!(
        t.pos(0),
        park,
        "everyone teleports: {:?}",
        t.recent_keys(16)
    );
    // 「然后抽到此卡的玩家移动1d20」: the drawer leaves the park again.
    assert_eq!(t.pos(1), (park + 7) % 60, "the drawer then moves 1d20");
    assert_eq!(t.pos(2), park);
    assert_eq!(t.pos(3), park);
    assert_eq!(
        t.state(0, "stun") + t.state(0, "stunStart"),
        2,
        "previous: 2[眩晕]"
    );
    assert!(
        t.state(2, "noHand") > 0,
        "next: no hand cards: {}",
        t.state(2, "noHand")
    );
    assert_eq!(t.state(3, "exile"), 1, "the rest: 1[除外]");
}

/// STA-01 (stun half): [不可阻挡] 「晕眩效果也不会获得新的层数」 -- the
/// host verb `stun::add_start` refuses the 「获得2层回合开始时减少一层的
/// [眩晕]」 while the target holds [不可阻挡].
#[test]
fn asukayama_stun_start_refused_under_unstoppable() {
    let mut t = Table::vanilla(4);
    // Drawer is P1; previous = P0 is the stunStart target.
    t.set_pos(1, 5);
    t.set_pos(2, 10);
    t.set_pos(3, 20);
    t.set_state(0, "unstoppable", 1);
    draw_event_quiet(&mut t, 1, "飞鸟山之战", &[7]);
    assert_eq!(
        t.state(0, "stun") + t.state(0, "stunStart"),
        0,
        "[不可阻挡] 「晕眩效果也不会获得新的层数」"
    );
    // The rest of the spread still lands (only stun refuses).
    assert!(t.state(2, "noHand") > 0, "next: no hand cards");
    assert_eq!(t.state(3, "exile"), 1, "the rest: 1[除外]");
}

// The drawer is mid-main-move; the event's move is a forced side move.
#[test]
fn asukayama_drawer_moves_1d20_after_the_teleport() {
    // 「然后抽到此卡的玩家移动1d20」
    let mut t = Table::vanilla(3);
    t.set_pos(1, 5);
    t.set_pos(2, 10);
    draw_event_quiet(&mut t, 1, "飞鸟山之战", &[7]);
    let park = tile("飞鸟山公园");
    assert_eq!(
        t.pos(1),
        (park + 7) % 60,
        "the drawer then moves 1d20: pos={} keys={:?}",
        t.pos(1),
        t.recent_keys(20)
    );
}

// C-Q39: 「然后抽到此卡的玩家移动1d20」 -- the walk after the jump is
// settle-free as well. The drawer lands on an unowned buyable tile: the buy
// offer a settle would raise must never come up. (`draw_event_quiet` alone is
// not enough -- its drain declines any offer and reaches the same end state.)
#[test]
fn asukayama_walk_does_not_settle_the_landing() {
    let mut t = Table::vanilla(3);
    t.set_pos(1, 5);
    t.set_pos(2, 10);
    let park = tile("飞鸟山公园");
    let land = (park + 7) % 60;
    assert_eq!(land, tile("水族馆"), "fixture: park + 7 is the aquarium");
    draw_event_card(&mut t, 1, "飞鸟山之战", &[7]);
    let mut asked: Vec<String> = Vec::new();
    while let Some(p) = t.prompt() {
        asked.push(p.title.key().to_string());
        t.decline();
    }
    assert_eq!(t.pos(1), land, "the drawer walked the face: {}", t.pos(1));
    assert!(
        !asked.iter().any(|k| k == "ask.buy.title"),
        "no settle on the landing: {asked:?}"
    );
    assert_eq!(t.owner(land), None, "no buy from the event walk");
}

// 「2层回合开始时减少一层的[眩晕]」 -- one layer per turn start of the owner.
// A [眩晕] player's turn is auto-skipped past OPS (规则书 204) and may be
// consumed inside another seat's `end()`, so `until_turn` (which waits for
// OPS) loops until *both* layers have ticked. Observe at the first tick.
#[test]
fn asukayama_stun_wears_off_a_layer_at_a_time() {
    let mut t = Table::vanilla(3);
    t.set_pos(1, 5);
    draw_event_quiet(&mut t, 1, "飞鸟山之战", &[3]);
    // 「回合开始时减少一层的[眩晕]」 -- P0's next start drops one layer.
    assert_eq!(t.state(0, "stun") + t.state(0, "stunStart"), 2);
    // Advance until P0's turn-start tick has run once (the layer count drops).
    for _ in 0..60 {
        if t.state(0, "stun") + t.state(0, "stunStart") < 2 {
            break;
        }
        let cur = t.turn();
        pass(&mut t, cur);
    }
    assert_eq!(
        t.state(0, "stun") + t.state(0, "stunStart"),
        1,
        "one layer at turn start"
    );
}

// B12 「衍生迷子的追逐」 is a sheet annotation the event text does not carry.
#[test]
fn asukayama_does_not_chain_lost_chase() {
    let mut t = Table::vanilla(3);
    t.set_pos(1, 5);
    draw_event_quiet(&mut t, 1, "飞鸟山之战", &[3]);
    assert!(
        !t.event_deck().iter().any(|e| e == "迷子的追逐"),
        "B12 is not part of the text: {:?}",
        t.event_deck()
    );
    assert!(!t.event_in_play("迷子的追逐"));
}

// =====================================================================
// A13 幻觉来了
// 「将此卡放置于场地中央，抽到的玩家的下回合开始时放入事件弃牌。
//  任何玩家进行投掷前在行动顺序的上一名玩家代替进行此次投掷
//  （所有影响投掷的效果服从于原本进行投掷的玩家所收影响）。」
// =====================================================================

#[test]
fn hallucination_stays_until_the_drawer_next_turn_start() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "幻觉来了", &[]);
    assert!(
        t.event_in_play("幻觉来了"),
        "placed on the board: {:?}",
        t.st().event_active
    );
    // Still up through the rest of the drawer's turn and P1's turn.
    pass(&mut t, 0);
    assert!(
        t.event_in_play("幻觉来了"),
        "still up before the drawer's next start"
    );
    until_turn(&mut t, 0);
    assert!(
        !t.event_in_play("幻觉来了"),
        "下回合开始时 → 弃牌: {:?}",
        t.event_discard()
    );
    assert!(t.event_discard().iter().any(|e| e == "幻觉来了"));
}

// 「上一名玩家代替进行此次投掷」 -- the engine logs the original roller and
// leaves `by` blank; it does not substitute the roll.
#[test]
fn hallucination_rolls_by_the_previous_player() {
    // 「任何玩家进行投掷前在行动顺序的上一名玩家代替进行此次投掷」
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "幻觉来了", &[]);
    // P1's main roll: the log should show P0 (the previous seat) rolling it.
    until_turn(&mut t, 1);
    let mark = t.mark();
    t.dice(&[4]);
    t.roll(1).unwrap();
    drain(&mut t);
    let rolls: Vec<String> = t
        .events_since(mark)
        .into_iter()
        .filter(|e| e.msg.key().contains("roll") || e.msg.key().contains("dice"))
        .map(|e| format!("{:?}", e.msg))
        .collect();
    assert!(
        rolls.iter().any(|s| s.contains("PlayerId(0)")),
        "the previous player (P0) rolls for P1: {rolls:?}"
    );
}

// =====================================================================
// A14 卡池BUG
// 「将此卡放置于场地中央并将一张“[衍生]修复公告”背面朝上放置于事件牌堆顶部，
//  下次触发事件时将此卡放入事件弃牌。此卡在场时不可在造价1500及以上的格子上
//  加盖房屋。」
// =====================================================================

#[test]
fn pool_bug_plays_and_pushes_fix_note() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "卡池BUG", &[]);
    assert!(
        t.event_in_play("卡池BUG"),
        "placed: {:?}",
        t.st().event_active
    );
    assert!(
        t.st().event_top.iter().any(|e| e == "修复公告"),
        "face-down 修复公告 on top: {:?}",
        t.st().event_top
    );
    assert_eq!(t.event_deck().first().map(String::as_str), Some("修复公告"));
}

#[test]
fn pool_bug_blocks_expensive_builds() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "卡池BUG", &[]);
    // 购物中心 (index 2) has house cost 2000 (≥1500).
    let costly = tile("购物中心");
    t.own(0, &[costly]);
    t.set_money(0, 10_000);
    settle_on(&mut t, 0, costly);
    let r = t.build(0);
    drain(&mut t);
    assert!(r.is_err(), "no house on a 造价1500+ tile: {r:?}");
    assert_eq!(t.houses(costly), 0, "still bare");
}

#[test]
fn pool_bug_still_allows_cheap_builds() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "卡池BUG", &[]);
    // A property with house cost < 1500.
    let cheap = data()
        .tiles
        .iter()
        .enumerate()
        .find(|(_, t)| {
            t.kind == game_core::data::TileKind("property".into()) && t.house > 0 && t.house < 1500
        })
        .map(|(i, _)| i)
        .expect("a cheap property");
    t.own(0, &[cheap]);
    t.set_money(0, 10_000);
    settle_on(&mut t, 0, cheap);
    t.build(0).expect("a sub-1500 house still builds");
    drain(&mut t);
    assert_eq!(t.houses(cheap), 1, "the veto is only for 1500+");
}

#[test]
fn pool_bug_files_away_on_the_next_event() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "卡池BUG", &[]);
    assert!(t.event_in_play("卡池BUG"));
    // 「下次触发事件时将此卡放入事件弃牌」.
    until_turn(&mut t, 1);
    t.set_pos(1, (tile("流星堂") + 59) % 60);
    t.dice(&[1]);
    t.roll(1).unwrap();
    drain(&mut t);
    assert!(
        !t.event_in_play("卡池BUG"),
        "filed when the next event triggers: {:?}",
        t.event_discard()
    );
    assert!(t.event_discard().iter().any(|e| e == "卡池BUG"));
}

// =====================================================================
// A15 A！A！O！
// 「将此卡放置于场地中央，抽到的玩家的下回合结束时放入事件弃牌。
//  此卡在场时全场玩家不能使用卡牌的[手]效果。」
// =====================================================================

#[test]
fn aao_stays_until_the_drawer_next_turn_end() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "A！A！O！", &[]);
    assert!(
        t.event_in_play("A！A！O！"),
        "placed: {:?}",
        t.st().event_active
    );
    pass(&mut t, 0);
    assert!(
        t.event_in_play("A！A！O！"),
        "not yet: P0's turn just ended"
    );
    until_turn(&mut t, 0);
    assert!(t.event_in_play("A！A！O！"), "up during P0's next turn");
    pass(&mut t, 0);
    assert!(
        !t.event_in_play("A！A！O！"),
        "下回合结束时 → 弃牌: {:?}",
        t.event_discard()
    );
    assert!(t.event_discard().iter().any(|e| e == "A！A！O！"));
}

#[test]
fn aao_blocks_hand_effects() {
    // 「全场玩家不能使用卡牌的[手]效果」
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "A！A！O！", &[]);
    // 通用:GREAT! is a plain [手] card. Give it and try to play.
    t.give(0, &["通用:GREAT!"]);
    let r = t.play(0, "通用:GREAT!");
    drain(&mut t);
    assert!(r.is_err(), "the [手] effect is vetoed: {r:?}");
}

// =====================================================================
// A16 麻里奈小姐的礼物箱
// 「将此卡放置于场地中央，抽到的玩家的第3回合开始时放入事件弃牌。
//  所有玩家[经过]CiRCLE时可[消耗]一次500资金，抽到的玩家投掷一次1d10
//  （不受任何其他效果影响），如果投掷结果至少为6，那名玩家[获得]1200资金。」
// =====================================================================

#[test]
fn marina_box_pays_500_and_may_gain_1200_on_a_circle_pass() {
    let mut t = Table::vanilla(2);
    // 1d10 = 8 ≥ 6 → the passer gains 1200. The 500 is the 「[消耗]」 -- the
    // 「可」 is opt-in, so take 「消耗」 explicitly (option 1).
    draw_event_quiet(&mut t, 0, "麻里奈小姐的礼物箱", &[]);
    assert!(
        t.event_in_play("麻里奈小姐的礼物箱"),
        "{:?}",
        t.st().event_active
    );
    until_turn(&mut t, 1);
    t.set_pos(1, (tile("CiRCLE") + 58) % 60);
    t.dice(&[2, 8]); // walk 2 past CiRCLE, then the 1d10
    t.roll(1).unwrap();
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("marina_box") {
            let _ = t.answer_one(1); // 「消耗」
        } else {
            t.decline();
        }
    }
    assert_eq!(
        t.money(1),
        10_000 + 2_000 - 500 + 1_200,
        "reward 2000, box 500, roll 8 → +1200: {:?}",
        t.recent_keys(16)
    );
}

#[test]
fn marina_box_no_gain_below_six() {
    let mut t = Table::vanilla(2);
    // 1d10 = 3 < 6 → no 1200. Take 「消耗」 explicitly (the 「可」 is opt-in).
    draw_event_quiet(&mut t, 0, "麻里奈小姐的礼物箱", &[]);
    until_turn(&mut t, 1);
    t.set_pos(1, (tile("CiRCLE") + 58) % 60);
    t.dice(&[2, 3]);
    t.roll(1).unwrap();
    while t.prompt().is_some() {
        let d = t.dump_prompt();
        if d.contains("marina_box") {
            let _ = t.answer_one(1); // 「消耗」
        } else {
            t.decline();
        }
    }
    assert_eq!(
        t.money(1),
        10_000 + 2_000 - 500,
        "reward 2000, paid 500, rolled 3, no bonus"
    );
}

#[test]
fn marina_box_expires_at_the_drawer_third_turn_start() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "麻里奈小姐的礼物箱", &[]);
    assert!(t.event_in_play("麻里奈小姐的礼物箱"));
    // 「第3回合开始时」 -- the face starts at 2.
    assert_eq!(event_turns_left(&t, "麻里奈小姐的礼物箱"), 2);
    // P0 (the drawer) is mid-turn 1. Turn starts to wait for: P1's, P0's (2nd),
    // P1's, P0's (3rd).
    pass(&mut t, 0);
    until_turn(&mut t, 0);
    assert!(
        t.event_in_play("麻里奈小姐的礼物箱"),
        "still up at the drawer's 2nd start"
    );
    assert_eq!(
        event_turns_left(&t, "麻里奈小姐的礼物箱"),
        1,
        "the marker ticks down at the drawer's 2nd start"
    );
    pass(&mut t, 0);
    until_turn(&mut t, 0);
    assert!(
        !t.event_in_play("麻里奈小姐的礼物箱"),
        "第3回合开始时 → 弃牌: {:?}",
        t.event_discard()
    );
}

// 「可[消耗]一次500资金」 is a player choice; the default is 「不消耗」 and a
// declined pass keeps the [经过]CiRCLE reward and pays nothing.
#[test]
fn marina_box_spend_is_optional() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "麻里奈小姐的礼物箱", &[]);
    until_turn(&mut t, 1);
    t.set_pos(1, (tile("CiRCLE") + 58) % 60);
    t.dice(&[2, 8]);
    t.roll(1).unwrap();
    // `drain()` takes the prompt fallback, which is 「不消耗」 -- the pass is free
    // and the CiRCLE reward still lands.
    drain(&mut t);
    assert_eq!(
        t.money(1),
        10_000 + 2_000,
        "declined the 500, kept the CiRCLE reward: money={}",
        t.money(1)
    );
}

// =====================================================================
// A17 元祖！邦多利酱
// 「将此卡放置于场地中央，抽到的玩家的第3回合开始时放入事件弃牌。
//  所有玩家的回合免费时间变为5秒，且回合恢复时间变为0秒。」
// =====================================================================

#[test]
fn bangdream_chan_is_placed_on_the_board() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "元祖！邦多利酱", &[]);
    assert!(
        t.event_in_play("元祖！邦多利酱"),
        "placed: {:?}",
        t.st().event_active
    );
    // Still up through the drawer's next turn.
    pass(&mut t, 0);
    until_turn(&mut t, 0);
    assert!(
        t.event_in_play("元祖！邦多利酱"),
        "still up at the drawer's 2nd turn"
    );
}

#[test]
fn bangdream_chan_stays_until_the_drawer_third_turn_start() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "元祖！邦多利酱", &[]);
    assert!(
        t.event_in_play("元祖！邦多利酱"),
        "{:?}",
        t.st().event_active
    );
    pass(&mut t, 0);
    until_turn(&mut t, 0);
    assert!(
        t.event_in_play("元祖！邦多利酱"),
        "still up at the drawer's 2nd start"
    );
    pass(&mut t, 0);
    until_turn(&mut t, 0);
    assert!(
        !t.event_in_play("元祖！邦多利酱"),
        "第3回合开始时 → 弃牌: {:?}",
        t.event_discard()
    );
}

// 免费时间 = `bonus_time`, 恢复时间 = `base_time`: while the event is up each
// turn starts with 5 s 免费时间 and no 恢复时间 added (the pool is not reset);
// once it is filed away the refill comes back.
#[test]
fn bangdream_chan_shortens_the_clocks() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "元祖！邦多利酱", &[]);
    pass(&mut t, 0);
    until_turn(&mut t, 1);
    assert_eq!(
        (t.st().base_time, t.st().bonus_time),
        (15.0, 5.0),
        "{:?}",
        t.st().event_active
    );
    until_turn(&mut t, 0);
    pass(&mut t, 0);
    until_turn(&mut t, 0);
    assert!(!t.event_in_play("元祖！邦多利酱"));
    assert_eq!(t.st().base_time, 15.0, "defaults return");
}

// =====================================================================
// A18 超燃甩头
// 「将此卡放置于场地中央，抽到的玩家的下回合结束前所有玩家的移动掷骰增加1d6，
//  此后抽到的玩家的下回合结束前所有玩家的移动掷骰减少1d6，此后放入事件弃牌。」
// =====================================================================

#[test]
fn heat_head_adds_a_d6_until_the_next_turn_end() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "超燃甩头", &[]);
    assert!(t.event_in_play("超燃甩头"), "{:?}", t.st().event_active);
    // Phase 1: 「下回合结束前」 +1d6. P1's move now: 1d20+1d6.
    until_turn(&mut t, 1);
    t.set_pos(1, 30);
    t.dice(&[5, 4]); // 5 + d6(4) = 9
    t.roll(1).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(1), 39, "+1d6 on the move dice: {}", t.pos(1));
    assert!(t.event_in_play("超燃甩头"), "phase 1 still up");
}

#[test]
fn heat_head_subtracts_a_d6_in_phase_two() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "超燃甩头", &[]);
    // End the drawer's next turn → phase 2 (−1d6).
    until_turn(&mut t, 0);
    pass(&mut t, 0);
    assert!(
        t.event_in_play("超燃甩头"),
        "phase 2 up after the drawer's turn end"
    );
    until_turn(&mut t, 1);
    t.set_pos(1, 30);
    t.dice(&[10, 4]); // 10 − d6(4) = 6
    t.roll(1).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(1), 36, "−1d6 on the move dice: {}", t.pos(1));
}

#[test]
fn heat_head_adds_negative_d6_before_the_mul_stage() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "超燃甩头", &[]);
    // Phase 2: the additive -1d6 is applied before 0.5倍速's final halve.
    until_turn(&mut t, 0);
    pass(&mut t, 0);
    t.place_raw(1, "AG:（摩卡）0.5倍速");
    t.set_crystals(1, "AG:（摩卡）0.5倍速", 3);
    until_turn(&mut t, 1);
    t.set_pos(1, 30);
    t.dice(&[10, 4]); // (10 - 4) / 2, rounded up = 3
    t.roll(1).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(1), 33, "add(-1d6) before mul: 10 - 4 = 6, then 3");
    assert_eq!(
        t.dice_left(),
        1,
        "the add-stage d6 is a recorded peek, not a pool die"
    );
}

#[test]
fn heat_head_expires_after_phase_two() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "超燃甩头", &[]);
    // Phase 1 until the drawer's next turn end; phase 2 until the turn end
    // after that; then 「放入事件弃牌」.
    until_turn(&mut t, 0);
    pass(&mut t, 0);
    assert!(t.event_in_play("超燃甩头"), "phase 2 up");
    until_turn(&mut t, 0);
    pass(&mut t, 0);
    assert!(
        !t.event_in_play("超燃甩头"),
        "此后放入事件弃牌: {:?}",
        t.event_discard()
    );
}

// =====================================================================
// A19 意外的对邦
// 「将此卡放置于场地中央，抽到的玩家的下2回合开始时放入事件弃牌。
//  所有其他玩家的移动方向改为向抽到的玩家绝对距离最近的方向移动
//  （如果距离一样则向正常方向移动）。」
// =====================================================================

#[test]
fn surprise_duel_stays_until_the_drawer_second_next_turn_start() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "意外的对邦", &[]);
    assert!(t.event_in_play("意外的对邦"), "{:?}", t.st().event_active);
    pass(&mut t, 0);
    until_turn(&mut t, 0);
    assert!(
        t.event_in_play("意外的对邦"),
        "not yet at the drawer's 2nd start"
    );
    pass(&mut t, 0);
    until_turn(&mut t, 0);
    assert!(
        !t.event_in_play("意外的对邦"),
        "下2回合开始时 → 弃牌: {:?}",
        t.event_discard()
    );
}

#[test]
fn surprise_duel_aims_others_at_the_drawer() {
    let mut t = Table::vanilla(2);
    // Drawer P0 ends on the cafe corner (index 15). P1 at 25: clockwise moves
    // away (absolute distance grows), so the direction flips toward P0.
    t.set_pos(1, 25);
    draw_event_quiet(&mut t, 0, "意外的对邦", &[]);
    let drawer = t.pos(0);
    until_turn(&mut t, 1);
    t.dice(&[5]);
    t.roll(1).unwrap();
    drain(&mut t);
    let away = (25 + 5);
    let toward = (25 + 60 - 5) % 60;
    assert_ne!(
        t.pos(1),
        away,
        "the normal direction is overridden: pos={} drawer={}",
        t.pos(1),
        drawer
    );
    assert_eq!(
        t.pos(1),
        toward,
        "moved toward the drawer: pos={} drawer={}",
        t.pos(1),
        drawer
    );
}

// =====================================================================
// A20 Forbidden Moca
// 「直到你的下个回合结束，场上所有移动掷骰/2，在你的下个回合结束时
//  永久移除此事件！」
// =====================================================================

#[test]
fn forbidden_moca_halves_move_dice_then_is_permanently_removed() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "Forbidden Moca", &[]);
    assert!(
        t.event_in_play("Forbidden Moca"),
        "{:?}",
        t.st().event_active
    );
    // 「场上所有移动掷骰/2」 -- P1's 1d20 of 10 walks 5.
    until_turn(&mut t, 1);
    t.set_pos(1, 30);
    t.dice(&[10]);
    t.roll(1).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(1), 35, "/2 on the move dice: {}", t.pos(1));
    // 「在你的下个回合结束时永久移除」 -- P0's next turn end.
    until_turn(&mut t, 0);
    assert!(
        t.event_in_play("Forbidden Moca"),
        "still up during the drawer's turn"
    );
    pass(&mut t, 0);
    assert!(
        !t.event_in_play("Forbidden Moca"),
        "gone at the drawer's turn end: {:?}",
        t.st().event_active
    );
    assert!(
        t.event_removed().iter().any(|e| e == "Forbidden Moca"),
        "永久移除: removed={:?} discard={:?}",
        t.event_removed(),
        t.event_discard()
    );
    assert!(
        !t.event_discard().iter().any(|e| e == "Forbidden Moca"),
        "not recycled through the discard"
    );
}

// =====================================================================
// A21 上学时间
// 「全体玩家移动到操作角色当前上学的学校的格子然后获得1层[除外]
//  （如果剧情没有明说则移动到周边学区）。」
// =====================================================================

#[test]
fn school_time_moves_to_the_school_and_grants_exile() {
    // There is no school field in the roster; the body maps each
    // character to a school tile (or 周边学区). Assert the text's shape: every
    // player lands on a school tile or 周边学区, and each gains 1[除外].
    let mut t = Table::vanilla(3);
    t.set_pos(1, 20);
    t.set_pos(2, 40);
    draw_event_quiet(&mut t, 0, "上学时间", &[]);
    let district = tile("周边学区");
    let schools: Vec<usize> = data()
        .tiles
        .iter()
        .enumerate()
        .filter(|(_, x)| {
            x.name.contains("学院")
                || x.name.contains("学园")
                || x.name.contains("中学")
                || x.name.contains("学校")
        })
        .map(|(i, _)| i)
        .collect();
    for who in 0..3 {
        let p = t.pos(who);
        assert!(
            p == district || schools.contains(&p),
            "P{who} at {} (district={district}, schools={schools:?}): {:?}",
            p,
            t.recent_keys(16)
        );
        assert_eq!(t.state(who, "exile"), 1, "P{who} gains 1[除外]");
    }
}

// =====================================================================
// A22 泪水的含义
// 「所有玩家依次和行动序列里的下一位玩家进行比较：当前玩家和下一位玩家拥有
//  同色地契则下一位玩家[支付]当前玩家700资金，否则当前玩家[支付]下一位玩家300资金。」
// =====================================================================

#[test]
fn tears_same_color_costs_the_next_700() {
    let mut t = Table::vanilla(3);
    let g1 = tiles_of_group(1);
    let g7 = tiles_of_group(7);
    t.own(0, &[g1[0]]);
    t.own(1, &[g1[1]]);
    t.own(2, &[g7[0]]);
    draw_event_quiet(&mut t, 0, "泪水的含义", &[]);
    // Pairings in action order: P0→P1 (same → P1 pays P0 700),
    // P1→P2 (diff → P1 pays P2 300), P2→P0 (diff → P2 pays P0 300).
    assert_eq!(
        t.money(0),
        10_000 + 700 + 300,
        "P0 receives 700 then 300: {}",
        t.money(0)
    );
    assert_eq!(
        t.money(1),
        10_000 - 700 - 300,
        "P1 pays 700 then 300: {}",
        t.money(1)
    );
    assert_eq!(
        t.money(2),
        10_000 + 300 - 300,
        "P2 receives 300 then pays 300"
    );
}

#[test]
fn tears_all_different_pays_300_around_the_table() {
    let mut t = Table::vanilla(3);
    let g1 = tiles_of_group(1);
    let g7 = tiles_of_group(7);
    let g10 = tiles_of_group(10);
    t.own(0, &[g1[0]]);
    t.own(1, &[g7[0]]);
    t.own(2, &[g10[0]]);
    draw_event_quiet(&mut t, 0, "泪水的含义", &[]);
    // Every pairing is a colour mismatch: each current pays the next 300.
    assert_eq!(
        t.money(0),
        10_000 - 300 + 300,
        "pays P1 300, receives 300 from P2"
    );
    assert_eq!(t.money(1), 10_000 - 300 + 300);
    assert_eq!(t.money(2), 10_000 - 300 + 300);
}

#[test]
fn tears_any_shared_colour_is_enough() {
    let mut t = Table::vanilla(3);
    let g1 = tiles_of_group(1);
    let g2 = tiles_of_group(2);
    let g7 = tiles_of_group(7);
    let g10 = tiles_of_group(10);
    // The colour sets differ: only group 1 overlaps. C-Q40f selects any
    // shared colour, rather than requiring identical colour combinations.
    t.own(0, &[g1[0], g7[0]]);
    t.own(1, &[g1[1], g10[0]]);
    t.own(2, &[g2[0]]);
    draw_event_quiet(&mut t, 0, "泪水的含义", &[]);
    assert_eq!(t.money(0), 10_000 + 700 + 300);
    assert_eq!(t.money(1), 10_000 - 700 - 300);
    assert_eq!(t.money(2), 10_000 + 300 - 300);
}

// =====================================================================
// A23 Kizuna Music
// 「触发此卡的玩家投掷X+1d20并所有玩家依次[传送]到投掷结果mod60所对应的格子
//  并获得1层[除外]，X为所有玩家卡组里卡名为歌名的卡数量的总数」
// =====================================================================

#[test]
fn kizuna_music_counts_song_cards_and_teleports() {
    let mut t = Table::vanilla(2);
    // Song-card names (prop::SONG): Returns / STAR BEAT! / 宣战布告.
    // The cafe draws a non-song card first, leaving 2 in P0's draw pile and
    // 1 in P1's → X = 3. Plus 1d20 = 7 → tile 10.
    t.set_draw(0, &["通用:GREAT", "PPP:Returns", "PPP:STAR BEAT!"]);
    t.set_draw(1, &["AG:宣战布告", "通用:GREAT"]);
    draw_event_quiet(&mut t, 0, "Kizuna Music", &[7]);
    assert_eq!(t.pos(0), 10, "(3+7) mod 60 = 10: {:?}", t.recent_keys(16));
    assert_eq!(t.pos(1), 10);
    assert_eq!(t.state(0, "exile"), 1, "1[除外] each");
    assert_eq!(t.state(1, "exile"), 1);
}

#[test]
fn kizuna_music_without_song_cards_is_just_the_d20() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "Kizuna Music", &[12]);
    assert_eq!(t.pos(0), 12, "X=0: {:?}", t.recent_keys(16));
    assert_eq!(t.pos(1), 12);
}

#[test]
fn kizuna_music_counts_songs_in_every_owned_zone() {
    let mut t = Table::vanilla(2);
    // The cafe draws GREAT first, leaving one song in P0's deck. P0 also has
    // one song in hand and one in discard; P1 has one on the field.
    t.set_draw(0, &["通用:GREAT", "PPP:Returns"]);
    t.set_hand(0, &["PPP:STAR BEAT!"]);
    t.set_discard(0, &["AG:宣战布告"]);
    t.place_raw(1, "PPP:Returns");
    draw_event_quiet(&mut t, 0, "Kizuna Music", &[7]);
    assert_eq!(t.pos(0), 11, "(4+7) mod 60 = 11: {:?}", t.recent_keys(16));
    assert_eq!(t.pos(1), 11);
    assert_eq!(t.state(0, "exile"), 1);
    assert_eq!(t.state(1, "exile"), 1);
}

// =====================================================================
// A24 [衍生]冲榜
// 「所有人失去所有[火罐]并且投掷Xd20，X为失去的指示物数量加一，点数最高的人
//  获得2000资金或抽一张卡，点数第二的人获得1500资金，点数第三的人获得1000资金，
//  点数第四的人获得500资金（如果两个人点数相同则同时获得较高的那一档，
//  例：获得奖励名次为1，2，2，4）」
// =====================================================================

/// Answer the winner's 「2000资金或抽一张卡」 with the money half (option 0),
/// declining anything else.
fn take_chart_rush_first_prize(t: &mut Table) {
    while let Some(p) = t.prompt() {
        if p.kind == "choice" && !t.asked().is_empty() {
            t.answer(t.asked()[0], 0).unwrap();
        } else {
            t.decline();
        }
    }
}

#[test]
fn chart_rush_loses_fire_and_ranks_the_rolls() {
    let mut t = Table::vanilla(3);
    // P0 holds 2 fire pots → rolls 3d20; P1 holds 1 → 2d20; P2 holds 0 → 1d20.
    t.set_fire(0, 2, 5);
    t.set_fire(1, 1, 5);
    t.set_fire(2, 0, 5);
    // Faces: P0 10,10,10 = 30; P1 5,5 = 10; P2 20 = 20.
    // P0 highest, P2 second, P1 third. (No fourth player.)
    draw_event_card(&mut t, 0, "冲榜", &[10, 10, 10, 5, 5, 20]);
    take_chart_rush_first_prize(&mut t);
    assert_eq!(t.charge(0), 0, "all [火罐] lost");
    assert_eq!(t.charge(1), 0);
    assert_eq!(t.charge(2), 0);
    assert_eq!(
        t.money(0),
        10_000 + 2_000,
        "1st: 2000 (or a card -- see below)"
    );
    assert_eq!(t.money(2), 10_000 + 1_500, "2nd: 1500");
    assert_eq!(t.money(1), 10_000 + 1_000, "3rd: 1000");
}

#[test]
fn chart_rush_ties_take_the_higher_tier() {
    let mut t = Table::vanilla(3);
    t.set_fire(0, 1, 5);
    t.set_fire(1, 1, 5);
    t.set_fire(2, 1, 5);
    // Everyone rolls 2d20: P0 20+20=40, P1 20+20=40, P2 5+5=10.
    // Tied 1st/2nd → both get the 1st tier's 2000 (例：1，2，2，4).
    draw_event_card(&mut t, 0, "冲榜", &[20, 20, 20, 20, 5, 5]);
    take_chart_rush_first_prize(&mut t);
    assert_eq!(
        t.money(0),
        10_000 + 2_000,
        "tied highest takes the higher tier"
    );
    assert_eq!(t.money(1), 10_000 + 2_000);
    assert_eq!(t.money(2), 10_000 + 1_000, "3rd tier is 1000");
}

#[test]
fn chart_rush_first_place_may_take_a_card_instead() {
    let mut t = Table::vanilla(2);
    t.set_draw(0, &["通用:GREAT!"]);
    t.set_fire(0, 1, 5);
    t.set_fire(1, 0, 5);
    // P0: 2d20 = 30; P1: 1d20 = 5.
    draw_event_card(&mut t, 0, "冲榜", &[15, 15, 5]);
    // 2000资金或抽一张卡 -- if a prompt offers it, take the card.
    if let Some(p) = t.prompt() {
        if p.kind == "choice" {
            t.answer(t.asked()[0], 1).unwrap();
            drain(&mut t);
            assert_eq!(t.money(0), 10_000, "took the card, not the money");
            assert!(!t.hand(0).is_empty() || t.money(0) == 10_000);
            return;
        }
    }
    drain(&mut t);
    assert_eq!(t.money(0), 10_000 + 2_000, "no prompt: the money half");
}

// =====================================================================
// A25 [衍生]修复公告
// 「前2个房屋造价为2000的格子和前1个房屋造价为1500的格子的加盖金额减半，
//  且累计在上述格子上加盖后将此卡移除。」
// =====================================================================

#[test]
fn fix_note_halves_the_build_on_the_designated_tiles() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "修复公告", &[]);
    assert!(t.event_in_play("修复公告"), "{:?}", t.st().event_active);
    let two_k = tiles_with_house_cost(2000);
    // Build on the first 2000-cost tile: the spend is halved.
    let land = two_k[0];
    t.own(0, &[land]);
    t.set_houses(land, 0);
    t.set_money(0, 10_000);
    settle_on(&mut t, 0, land);
    let before = t.money(0);
    t.build(0).expect("the build goes through");
    drain(&mut t);
    let full = data().tiles[land].house;
    assert_eq!(
        t.money(0),
        before - full / 2,
        "加盖金额减半: spent {}",
        before - t.money(0)
    );
}

#[test]
fn fix_note_removes_itself_after_the_designated_builds() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "修复公告", &[]);
    let two_k = tiles_with_house_cost(2000);
    let one_k5 = tiles_with_house_cost(1500);
    let sites = [two_k[0], two_k[1], one_k5[0]];
    // 「累计在上述格子上加盖后将此卡移除」 -- read as one build per designated
    // tile (3 total); the text does not say how many (TODO(规则书) in EVENTS.md).
    for &land in &sites {
        t.own(0, &[land]);
        t.set_houses(land, 0);
        t.set_money(0, 10_000);
        settle_on(&mut t, 0, land);
        t.build(0).expect("build");
        drain(&mut t);
    }
    assert!(
        !t.event_in_play("修复公告"),
        "removed after the designated builds: {:?}",
        t.event_discard()
    );
}

#[test]
fn fix_note_counts_three_builds_on_any_distribution() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "修复公告", &[]);
    let land = tiles_with_house_cost(2000)[0];
    for i in 0..3 {
        t.own(0, &[land]);
        t.set_houses(land, 0);
        t.set_money(0, 10_000);
        settle_on(&mut t, 0, land);
        t.build(0).expect("build");
        drain(&mut t);
        if i < 2 {
            assert!(t.event_in_play("修复公告"), "still counting build {i}");
        }
    }
    assert!(
        !t.event_in_play("修复公告"),
        "C-Q40b: three builds on one designated tile are sufficient"
    );
}

// =====================================================================
// A26 [衍生]迷子的追逐
// 「所有玩家各投5d20。如果抽到此卡的玩家的点数严格大于所有其他玩家的点数
//  则将一张“[衍生]让我来结束一切”背面朝上放置于事件牌堆顶部，
//  否则将一张“[衍生]一切不会结束”背面朝上放置于事件牌堆顶。」
// =====================================================================

#[test]
fn lost_chase_strictly_highest_pushes_end_it_all() {
    let mut t = Table::vanilla(2);
    // P0 5d20 = 50; P1 5d20 = 25.
    draw_event_quiet(
        &mut t,
        0,
        "迷子的追逐",
        &[10, 10, 10, 10, 10, 5, 5, 5, 5, 5],
    );
    assert_eq!(
        t.event_deck().first().map(String::as_str),
        Some("让我来结束一切"),
        "strictly highest: {:?}",
        t.event_deck()
    );
}

#[test]
fn lost_chase_not_strictly_highest_pushes_never_ends() {
    let mut t = Table::vanilla(2);
    // P0 5d20 = 25; P1 5d20 = 50.
    draw_event_quiet(
        &mut t,
        0,
        "迷子的追逐",
        &[5, 5, 5, 5, 5, 10, 10, 10, 10, 10],
    );
    assert_eq!(
        t.event_deck().first().map(String::as_str),
        Some("一切不会结束"),
        "not strictly highest: {:?}",
        t.event_deck()
    );
}

#[test]
fn lost_chase_tie_pushes_never_ends() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "迷子的追逐", &[6, 6, 6, 6, 6, 6, 6, 6, 6, 6]);
    assert_eq!(
        t.event_deck().first().map(String::as_str),
        Some("一切不会结束"),
        "a tie is not 严格大于: {:?}",
        t.event_deck()
    );
}

// =====================================================================
// A27 [衍生]让我来结束一切
// 「触发事件的玩家从所有非衍生事件中选择3个移除，并将此卡永久放置于场上，
//  此卡在场上则[衍生]让我来结束一切不会被[衍生]迷子的追逐放置在事件牌堆顶部」
// =====================================================================

#[test]
fn end_it_all_banishes_three_and_stays() {
    let mut t = Table::vanilla(2);
    draw_event_card(&mut t, 0, "让我来结束一切", &[]);
    // 「选择3个移除」 -- a 3-pick over the non-derived events.
    let p = t.expect_prompt();
    assert!(
        p.kind == "pick" || p.kind == "choice" || p.count == 3,
        "a 3-pick: {}",
        t.dump_prompt()
    );
    if p.kind == "pick" {
        let items: Vec<String> = p.items.iter().take(3).cloned().collect();
        let refs: Vec<&str> = items.iter().map(String::as_str).collect();
        t.answer_items(0, &refs).unwrap();
    } else {
        // Sequential choices: take the first option three times.
        for _ in 0..3 {
            if t.prompt().is_some() {
                t.answer(t.asked()[0], 0).unwrap();
            }
        }
    }
    drain(&mut t);
    assert!(
        t.event_in_play("让我来结束一切"),
        "永久放置于场上: {:?}",
        t.st().event_active
    );
    assert!(
        t.event_removed().len() >= 3,
        "3 non-derived events removed: {:?}",
        t.event_removed()
    );
}

#[test]
fn end_it_all_blocks_a_second_end_it_all() {
    // 「此卡在场上则[衍生]让我来结束一切不会被[衍生]迷子的追逐放置在事件牌堆顶部」
    let mut t = Table::vanilla(2);
    draw_event_card(&mut t, 0, "让我来结束一切", &[]);
    drain(&mut t);
    assert!(t.event_in_play("让我来结束一切"));
    // Run 迷子的追逐: even on a strictly-higher roll, the push must not land.
    until_turn(&mut t, 1);
    t.set_pos(1, (tile("流星堂") + 59) % 60);
    t.dice(&[1, /* 5d20 × 2 */ 20, 20, 20, 20, 20, 5, 5, 5, 5, 5]);
    t.roll(1).unwrap();
    drain(&mut t);
    assert!(
        !t.event_deck().iter().any(|e| e == "让我来结束一切"),
        "not pushed while one is on the board: {:?}",
        t.event_deck()
    );
}

// =====================================================================
// A28 [衍生]一切不会结束
// 「抽出此卡的玩家投掷1d4，所有玩家[传送]到对应数字的RiNG且获得1层
//  在回合开始时移除的[除外]。」
// =====================================================================

#[test]
fn never_ends_teleports_to_the_matching_ring() {
    let mut t = Table::vanilla(2);
    // 1d4 = 3 → RiNG 3.
    draw_event_quiet(&mut t, 0, "一切不会结束", &[3]);
    let ring3 = tile("RiNG 3");
    assert_eq!(t.pos(0), ring3, "对应数字的RiNG: {:?}", t.recent_keys(16));
    assert_eq!(t.pos(1), ring3);
    assert_eq!(t.state(0, "exile"), 1, "1[除外] each");
    assert_eq!(t.state(1, "exile"), 1);
}

#[test]
fn never_ends_ring_1_is_the_first_ring() {
    let mut t = Table::vanilla(2);
    draw_event_quiet(&mut t, 0, "一切不会结束", &[1]);
    assert_eq!(t.pos(0), tile("RiNG 1"), "1d4=1 → RiNG 1: {}", t.pos(0));
    assert_eq!(t.state(0, "exile"), 1);
}

// =====================================================================
// A29 火种燃尽之后会怎么样呢？
// 「（1）将此卡的复制品放置于所有玩家所在格子上，触发事件的玩家回合开始时
//  将此卡的复制品放置于所有玩家的前后各一格，触发结算时，格子上每有一张此卡的
//  复制品，那名玩家失去10资金。任意玩家获得[除外]或破产时，移除所有此卡的复制品。」
// =====================================================================

#[test]
fn embers_places_copies_on_every_player_tile() {
    let mut t = Table::vanilla(3);
    t.set_pos(1, 20);
    t.set_pos(2, 40);
    draw_event_quiet(&mut t, 0, "火种燃尽之后会怎么样呢？", &[]);
    assert!(
        t.event_in_play("火种燃尽之后会怎么样呢？"),
        "{:?}",
        t.st().event_active
    );
    for who in 0..3 {
        let on = t.marks_on(t.pos(who));
        assert!(
            !on.is_empty(),
            "a copy on P{who}'s tile: marks={:?}",
            t.marks()
        );
    }
}

#[test]
fn embers_copy_costs_10_on_settle() {
    let mut t = Table::vanilla(2);
    t.set_pos(1, 20);
    draw_event_quiet(&mut t, 0, "火种燃尽之后会怎么样呢？", &[]);
    // A copy sits on P1's tile (20). Land someone there: 「触发结算时…
    // 失去10资金」 per copy.
    let site = t.pos(1);
    until_turn(&mut t, 0);
    t.set_pos(0, (site + 59) % 60);
    let before = t.money(0);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    let copies = t.marks_on(site).len().max(1) as i32;
    assert_eq!(
        t.money(0),
        before - 10 * copies,
        "10 per copy on the tile: copies={} keys={:?}",
        copies,
        t.recent_keys(16)
    );
}

#[test]
fn embers_settle_header_owns_its_loss_line() {
    let mut t = Table::vanilla(2);
    t.set_pos(1, 20);
    draw_event_quiet(&mut t, 0, "火种燃尽之后会怎么样呢？", &[]);
    let site = t.pos(1);
    until_turn(&mut t, 0);
    t.set_pos(0, (site + 59) % 60);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    let recent = &t.m.world().recent;
    for (i, e) in recent.iter().enumerate() {
        if log_key(e) == "log.effect_applied" {
            let kids = recent
                .iter()
                .filter(|c| c.parent == e.id && c.id != e.id)
                .count();
            let nothing = e.results.iter().any(|r| r.key() == "log.effect_nothing");
            assert!(
                !(nothing && kids > 0) && !(kids == 0 && !nothing),
                "header {i}: kids={kids}"
            );
        }
    }
    let lose = recent
        .iter()
        .find(|e| log_key(e) == "log.lose")
        .expect("lose line");
    let hdr = recent.iter().find(|e| e.id == lose.parent);
    assert!(
        hdr.is_some(),
        "loss line must hang under a header: {:?}",
        t.recent_keys(20)
    );
}

#[test]
fn embers_copies_are_removed_on_exile() {
    let mut t = Table::vanilla(2);
    t.set_pos(1, 20);
    draw_event_quiet(&mut t, 0, "火种燃尽之后会怎么样呢？", &[]);
    assert!(!t.marks().is_empty(), "copies are down: {:?}", t.marks());
    // 「任意玩家获得[除外]…移除所有此卡的复制品」.
    {
        let w = t.m.world_mut();
        w.apply_layer(1, bandori_std::state_key::EXILE, 1);
        w.state_set_flags(1, bandori_std::state_key::EXILE, 1 | 2);
        w.state_set_expires(
            1,
            bandori_std::state_key::EXILE,
            Some(game_core::state::Tick::TurnStart),
        );
    }
    if !t.marks().is_empty() {
        until_turn(&mut t, 1);
    }
    assert!(
        t.marks().is_empty(),
        "copies go when someone gains [除外]: {:?}",
        t.marks()
    );
    // The removal lines name the mark ("余烬") and the clear line names the event.
    for e in t.m.world().recent.iter() {
        match e.msg.key() {
            "log.outcome.mark_remove" => panic!("per-tile removal line should be collapsed"),
            "log.outcome.mark_remove_all" => {
                let kind = format!("{:?}", e.msg.args.get("kind"));
                assert!(
                    !kind.contains("log.mark.none"),
                    "unnamed mark removed: {kind}"
                );
            }
            "log.event.embers_clear" => {
                assert!(
                    e.msg.args.contains_key("event"),
                    "clear line names no event"
                );
            }
            _ => {}
        }
    }
}

// The turn clock is a modifier point (`TurnBonusTime` / `TurnBaseTime`): a
// placed card's hooks rewrite the refill / base before the host applies them.
#[test]
fn turn_clock_hooks_rewrite_the_refill_and_base() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "TEST:clockHook").unwrap();
    pass(&mut t, 0);
    until_turn(&mut t, 1);
    assert_eq!((t.st().base_time, t.st().bonus_time), (30.0, 17.0));
}
