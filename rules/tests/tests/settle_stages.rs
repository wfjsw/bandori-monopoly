//! Black-box rulebook tests for the settle/move stage model
//! (`docs/rulebook/SETTLE-STAGES.md`, user rulings 2026-10-07).
//!
//! Spec: `data/rules.txt` and the 规则书 timing tables in
//! `docs/rulebook/rulebook-doc.md` (行动阶段 12–16). Every case cites the
//! clause it is checking and shows the **behaviour difference** the re-homing
//! makes: a no-settle move still runs the move tail; a 「[结算]时」 clause dies
//! with a body replace; a mid-route pass (not the end-tile [重叠]) fires the
//! 经过 effects; a no-settle teleport still fires [经过]/[重叠] at its
//! destination; a settleBefore relocation redirects the settle.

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

// ---------------------------------------------------------- local helpers

fn drain(t: &mut Table) {
    while t.prompt().is_some() {
        t.decline();
    }
}

fn until_turn(t: &mut Table, who: usize) {
    for _ in 0..60 {
        if t.turn() == who {
            return;
        }
        let cur = t.turn();
        // Skip the other seats' main moves without rolling.
        t.m.world_mut().st.skip_move = true;
        let _ = t.end(cur);
        drain(t);
    }
    panic!("never reached turn {who} (at {})", t.turn());
}

// =====================================================================
// M1 -- 「移动后」 fires for a 「不触发结算」 move too
// =====================================================================

// 规则书 (Sumimi:儿时玩伴的鼓励): 「可在移动掷骰前打出此卡，使本次移动以
// "小豆岛"为起点并在移动后获得一个火罐。」
//
// 行动阶段 13 「移动后」 + 其他规则注意事项 1.2 「是否[结算]」 gates only the
// settle (14–15): a 「不触发结算」 move still runs the move tail, so the pot
// lands. (`SETTLE-STAGES.md` §4 M1, ruling R1.) Before the re-home the card
// hung off `settleBefore`+`settleAfter`+`teleported` and a no-settle walk
// granted nothing.
#[test]
fn m1_no_settle_move_still_grants_the_move_after_fire() {
    let mut t = Table::new(&["三角初华（Sumimi）", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.give(0, &["Sumimi:(初华（Sumimi）)儿时玩伴的鼓励"]);
    t.play(0, "Sumimi:(初华（Sumimi）)儿时玩伴的鼓励").unwrap();
    drain(&mut t);
    // The pot is granted at 「移动后」, not at play time -- snapshot here.
    let before = t.charge(0);
    // The main move is 「移动60格子并不触发结算」 (向着未来的路标): a
    // completed move that does not settle.
    t.give(0, &["PPP:向着未来的路标"]);
    t.play(0, "PPP:向着未来的路标").unwrap();
    drain(&mut t);
    assert!(
        t.charge(0) > before,
        "「并在移动后获得一个火罐」 fires on a 「不触发结算」 move: fire={} -> {} keys={:?}",
        before,
        t.charge(0),
        t.recent_keys(20)
    );
    assert!(
        t.draw_pile(0).iter().any(|c| c.contains("儿时玩伴")),
        "the attachment is filed after 「移动后」: {:?}",
        t.draw_pile(0)
    );
}

// =====================================================================
// M2 -- a 「[结算]时」 clause dies with a field-card body replace
// =====================================================================

// 规则书 (MyGO:哪怕这旅程没有终点)（2）: 「[持续] 触发结算时，获得X*60资金，
// X为你此次主要移动[经过]的格数。」 and 通用:[都筑诗船]Parking Space（1）:
// 「此卡所在格子的[结算]改为回合结束后获得一层[停留]。」
//
// 专有名词 5: 「[结算]：执行格子上的所有效果」 -- the clause is an entry in the
// settle's effect list, so 「将本次结算改为…」 (L6 「技能和卡的效果优先」)
// replaces it. (`SETTLE-STAGES.md` §4 M2.) Before the re-home the clause sat on
// `settleAfter` and kept running after the replacement.
#[test]
fn m2_body_replace_skips_the_settle_time_clause() {
    let mut t = Table::new(&["都筑诗船", "户山香澄", "花园多惠"]);
    t.clean();
    let space = tile("Space");
    // P0 plays Parking Space on their own turn (「将此卡放置于"Space"格子上」).
    t.begin_turn(0);
    drain(&mut t);
    t.give_play(0, "通用:[都筑诗船]Parking Space").unwrap();
    drain(&mut t);
    // P1 stands on Space, plants 哪怕这旅程没有终点 there (「将此卡放置于当前
    // 格子上」), then settles on Space themselves -- the clause is
    // 「触发结算时，获得X*60」 on the owner's own main move.
    until_turn(&mut t, 1);
    t.set_pos(1, space);
    t.give_play(1, "MyGO:哪怕这旅程没有终点").unwrap();
    drain(&mut t);
    let m1 = t.money(1);
    t.set_pos(1, (space + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(1).unwrap();
    drain(&mut t);
    assert_eq!(
        t.money(1),
        m1,
        "「触发结算时」 is an entry in the replaced body: money={} keys={:?}",
        t.money(1),
        t.recent_keys(20)
    );
}

// The control for [`m2_body_replace_skips_the_settle_time_clause`]: without the
// replacement the clause runs.
#[test]
fn m2_settle_time_clause_runs_without_a_body_replace() {
    let mut t = Table::new(&["都筑诗船", "户山香澄", "花园多惠"]);
    t.clean();
    let space = tile("Space");
    t.begin_turn(0);
    drain(&mut t);
    until_turn(&mut t, 1);
    t.set_pos(1, space);
    t.give_play(1, "MyGO:哪怕这旅程没有终点").unwrap();
    drain(&mut t);
    let m1 = t.money(1);
    t.set_pos(1, (space + 60 - 1) % 60);
    t.dice(&[1]);
    t.roll(1).unwrap();
    drain(&mut t);
    // 「触发结算时，获得X*60资金」 -- the payout ran (X = 1 tile walked). A
    // rent on the landing may net against it; the observable is the gain log.
    let keys = t.recent_keys(30);
    assert!(
        keys.iter()
            .any(|k| k.contains("gain") || k.contains("endless_journey")),
        "「触发结算时」 pays out when the body runs: {} -> {} keys={:?}",
        m1,
        t.money(1),
        keys
    );
}

// =====================================================================
// M4 -- a mid-route pass, not the end-tile [重叠]
// =====================================================================

// 规则书 (skill:濑田薰:梦幻的王子殿下)（1）: 「每次[经过]或被[经过]时，若场上
// 不存在[怪盗标记]，获得1火罐（上限7）。」
//
// 行动阶段 12 「[经过]」 fires per path tile; 13 「[重叠]」 is the end tile. A
// walk that only *passes* the holder's tile (and ends elsewhere) must still
// grant the pot. (`SETTLE-STAGES.md` §4 M4.) Before the re-home the clause sat
// on `passPlayer` and missed every mid-route pass.
#[test]
fn m4_a_pass_by_not_an_overlap_triggers_kaoru() {
    let mut t = Table::new(&["濑田薰", "户山香澄"]);
    t.clean();
    t.begin_turn(1);
    drain(&mut t);
    // P0 (濑田薰) stands on tile 10; P1 walks 5..8 and passes 10? No --
    // put P0 on the path and end P1 past them.
    t.set_pos(0, 10);
    t.set_pos(1, 7);
    let before = t.charge(0);
    t.dice(&[5]); // 7 -> 8,9,10,11,12: passes 10 mid-route, ends on 12
    t.roll(1).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(1), 12, "the walk ended past P0: pos={}", t.pos(1));
    assert!(
        t.charge(0) > before,
        "「被[经过]」 grants the pot on a mid-route pass: fire={} -> {} keys={:?}",
        before,
        t.charge(0),
        t.recent_keys(20)
    );
}

// 规则书 (skill:凑友希那:来练习吧)（3）: 「当其他玩家移动[经过]您时，您可以
// 选择使用一个[火罐]令该玩家强制停下并触发结算。」
//
// 行动阶段 12 [经过], mid-route. Before the re-home the clause sat on
// `passPlayer`, where `move_remaining()` is always 0 and the guard
// `<= 0 -> return` meant the force-stop could never fire (`SETTLE-STAGES.md`
// §4 M4's latent bug).
#[test]
fn m4_kokoro_force_stop_stops_a_passer() {
    let mut t = Table::new(&["凑友希那", "户山香澄"]);
    t.clean();
    t.begin_turn(1);
    drain(&mut t);
    t.set_pos(0, 10);
    t.set_fire(0, 1, 1);
    t.set_pos(1, 7);
    t.dice(&[5]); // passes 10 mid-route
    t.roll(1).unwrap();
    // Accept the force-stop offer.
    let mut offered = false;
    while let Some(p) = t.prompt() {
        if format!("{p:?}").contains("yukina_force") || format!("{p:?}").contains("force") {
            offered = true;
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    assert!(
        offered,
        "the force-stop offer came up: {:?}",
        t.recent_keys(20)
    );
    assert_eq!(
        t.pos(1),
        10,
        "「令该玩家强制停下」 stops them on P0's tile: pos={}",
        t.pos(1)
    );
    assert_eq!(t.charge(0), 0, "the pot was spent");
}

// 规则书 (HHW:（薰）怪盗hello happy): 「你本回合的移动阶段可以选择在经过该玩家时
// 使自己强制停下并触发结算」. SETTLE-STAGES §4 M4: 「经过该玩家」 is the mover's
// step onto the marked player's tile (行动阶段 12 [经过], mid-route `passTile`),
// not the end-tile 重叠 (`passPlayer`). Before the re-home the clause sat on
// `passPlayer`, where `move.remaining` is already 0 and the mid-walk stop never
// engaged -- the same latent bug as the 凑友希那 case above (W3-KAORU-01).
#[test]
fn m4_kaoru_thief_force_stop_stops_on_the_marked_player() {
    let mut t = Table::new(&["濑田薰", "户山香澄"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    // 「将此卡放置于场上…并向一名玩家场上放置一个怪盗标记」 -- plant the mark
    // on P1 through the printed card (the offer is an ask_player; accept seat 0).
    t.give(0, &["HHW:（薰）怪盗hello happy"]);
    t.play(0, "HHW:（薰）怪盗hello happy").unwrap();
    for _ in 0..8 {
        if t.prompt().is_none() {
            break;
        }
        let p = t.expect_prompt();
        if p.kind == "player" || p.kind == "choice" || p.kind == "pick" {
            let _ = t.answer_one(0);
        } else {
            t.decline();
        }
    }
    drain(&mut t);
    // P1 stands mid-route on 薰's walk (start 7, die 5 -> passes 10, would land 12).
    // They do not share a tile, so the 1d2+1d10 rewrite (W3-KAORU-03's clause)
    // does not fire and the plain 1d10 walk is what we want.
    t.set_pos(0, 7);
    t.set_pos(1, 10);
    t.dice(&[5]);
    t.roll(0).unwrap();
    // Accept the force-stop offer. `ask_yes` options are bare `ask.yes` /
    // `ask.no` and never name the asker, so match the message key in the dump
    // (the same way `s08_sakiko_absorbs_statuses` does).
    let mut offered = false;
    let mut last_dump = String::new();
    while t.prompt().is_some() {
        let dump = t.dump_prompt();
        if dump.contains("kaoru_thief_stop") {
            offered = true;
            let k = t.option("ask.yes").unwrap_or(0);
            t.answer(0, k).unwrap();
        } else {
            last_dump = dump;
            t.decline();
        }
    }
    assert!(
        offered,
        "「在经过该玩家时使自己强制停下」 offered mid-route; last declined prompt: {last_dump}; keys: {:?}",
        t.recent_keys(20)
    );
    assert_eq!(
        t.pos(0),
        10,
        "stops on the marked player's tile, not the rolled dest 12: pos={}",
        t.pos(0)
    );
}

// =====================================================================
// M6a / R2 -- a 「不[触发结算]」 teleport still fires [经过]/[重叠] at its
// destination (专名词 9: the path is just the endpoint; B41 fires
// [经过],[重叠],[结算] there; 1.2 removes only the [结算]).
// =====================================================================

// 规则书 (其他规则注意事项 1.2 + 专名词 9 + B41): 「是否[结算]」 gates only the
// settle; a teleport's [路径] is just the endpoint, and B41 fires [经过],[重叠],
// [结算] there in that order. A 「不[触发结算]」 teleport therefore still raises
// [经过] (`passTile`) and [重叠] (`passPlayer`) at its destination -- never at
// mid-route squares. (`SETTLE-STAGES.md` §6 M6a / ruling R2.) The vehicle is
// `TEST:tele_nosettle`, a no-settle teleport move.
#[test]
fn m6a_no_settle_teleport_fires_overlap_at_the_destination() {
    let mut t = Table::vanilla(2);
    t.begin_turn(0);
    drain(&mut t);
    t.set_pos(0, 5);
    // P1 stands where P0 will land (5 + 5 = 10).
    t.set_pos(1, 10);
    t.give_play(0, "TEST:tele_nosettle").unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 10, "teleported 5 forward: pos={}", t.pos(0));
    // 「移动终点触发[重叠]」 -- the overlap is at the destination. The
    // observable is the overlap log; 要乐奈 (3)'s 800 would also move money.
    let keys = t.recent_keys(30);
    assert!(
        keys.iter()
            .any(|k| k.contains("overlap") || k.contains("passPlayer") || k.contains("重合")),
        "a 「不[触发结算]」 teleport raises [重叠] at its destination: {keys:?}"
    );
}

// The same gate, on the **bare** `ctx::teleport_to` request
// (`TEST:teleporter`). A bare write is 「不[结算]」 by contract, but the
// teleport frame is seeded from the ambient plan, whose `settles` defaults to
// `true`; the pass window's re-read used to compare the plan against the
// move's own flag and revive that stale `true`, so the landing settled (and
// bought / paid rent). The landing here is a tile owned by the card player: a
// settle would charge the mover.
#[test]
fn m6b_bare_teleport_card_does_not_settle() {
    let mut t = Table::vanilla(2);
    drain(&mut t);
    // Put the forced passenger three tiles short of P0's tile 9 (a property):
    // the bare teleport must jump them there without a settle.
    t.set_pos(1, 6);
    t.own(0, &[9]);
    let money = t.money(1);
    t.give_play(0, "TEST:teleporter").unwrap();
    drain(&mut t);
    assert_eq!(t.pos(1), 9, "P1 was teleported 3 ahead: pos={}", t.pos(1));
    assert_eq!(
        t.money(1),
        money,
        "a bare teleport does not settle on its landing: {:?}",
        t.recent_keys(20)
    );
}

// =====================================================================
// Q7 -- a settleBefore relocation redirects the settle and re-runs the
// window at the new tile (user ruling 2026-10-07).
// =====================================================================

// 规则书 (CRYCHIC:是我自己的问题) [反击]（1）: 「主要移动结束时，[触发结算]前
// 打出此卡，使自己额外远离绝对距离最近的玩家一格」 -- the settle follows the
// mover to the new tile and that tile's own [触发结算] runs.
#[test]
fn q7_settle_before_relocation_settles_at_the_new_tile() {
    let mut t = Table::vanilla(2);
    t.set_pos(1, 10);
    t.give(0, &["CRYCHIC:是我自己的问题"]);
    t.set_pos(0, 5);
    t.dice(&[4]); // 5 -> 9, next to P1 at 10
    t.roll(0).unwrap();
    let mut played = false;
    loop {
        let Some(_) = t.prompt() else { break };
        if t.counteract_offered("CRYCHIC:是我自己的问题") {
            t.counteract(0, "CRYCHIC:是我自己的问题").unwrap();
            played = true;
        } else {
            t.decline();
        }
    }
    assert!(played, "the [反击] window offered the card");
    assert_eq!(
        t.pos(0),
        8,
        "the settle redirected to the new tile: pos={} keys={:?}",
        t.pos(0),
        t.recent_keys(20)
    );
}

// =====================================================================
// R4 -- 要乐奈 (2) 「其他人…转移到该格上以免除当次付款」
// =====================================================================

/// 规则书 (要乐奈 (2)): 「其他人在space触发结算时可将自己拥有的一个"抹茶芭菲"
/// 转移到该格上以免除当次付款」. The settling non-owner who holds a held
/// parfait is **offered** the transfer; on yes one unit moves onto Space and
/// the payment-stage cancel runs (same `payCombinedCancel` gesture as the owner
/// branch). Deliberate behaviour change: this clause was previously unimplemented.
///
/// Setup: P0 owns the skill (and so every 抹茶芭菲), P1 owns Space, P2 settles it.
fn rana_transfer_setup() -> Table {
    let mut t = Table::new(&["要乐奈", "仓田真白", "花园多惠"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    t.place_raw(0, "skill:要乐奈:投币式停车场的猫");
    t.own(1, &[tile("Space")]);
    t
}

/// Holder accepts: one held unit moves onto Space and the payment never runs.
#[test]
fn rana_parfait_transfer_voids_the_space_payment() {
    let mut t = rana_transfer_setup();
    t.m.world_mut().set_held(2, "抹茶芭菲", 1, -1, 0); // arrange-only row
    let money_before = t.money(2);
    let owner_before = t.money(1);
    t.begin_turn(2);
    drain(&mut t);
    t.set_pos(2, tile("Space") - 1);
    t.dice(&[1]);
    t.roll(2).unwrap();
    // The transfer ask goes to the settling non-owner (P2).
    let p = t.expect_prompt();
    assert!(
        p.title.key().contains("rana_title"),
        "the transfer ask: {:?}",
        p.title
    );
    t.answer(2, 0).unwrap(); // yes
    drain(&mut t);
    assert_eq!(t.token(2, "抹茶芭菲"), 0, "the held unit left the mover");
    assert_eq!(
        t.marks_on(tile("Space"))
            .iter()
            .filter(|m| m.kind == "抹茶芭菲")
            .map(|m| m.count)
            .sum::<i32>(),
        1,
        "the unit landed on Space: {:?}",
        t.marks_on(tile("Space"))
    );
    assert_eq!(
        t.money(2),
        money_before,
        "no payment ran: {:?}",
        t.recent_keys(12)
    );
    assert_eq!(t.money(1), owner_before, "the owner received nothing");
}

/// Holder declines: the payment runs as usual.
#[test]
fn rana_parfait_transfer_declined_pays_the_rent() {
    let mut t = rana_transfer_setup();
    t.m.world_mut().set_held(2, "抹茶芭菲", 1, -1, 0); // arrange-only row
    let money_before = t.money(2);
    t.begin_turn(2);
    drain(&mut t);
    t.set_pos(2, tile("Space") - 1);
    t.dice(&[1]);
    t.roll(2).unwrap();
    let p = t.expect_prompt();
    assert!(p.title.key().contains("rana_title"), "{:?}", p.title);
    t.answer(2, 1).unwrap(); // no
    drain(&mut t);
    assert_eq!(t.token(2, "抹茶芭菲"), 1, "the held unit stayed");
    assert_eq!(
        t.marks_on(tile("Space"))
            .iter()
            .filter(|m| m.kind == "抹茶芭菲")
            .map(|m| m.count)
            .sum::<i32>(),
        0,
        "nothing landed on Space"
    );
    assert!(
        t.money(2) < money_before,
        "the rent was paid: {:?}",
        t.recent_keys(12)
    );
}

/// Holds none: no ask at all, the payment just runs.
#[test]
fn rana_parfait_transfer_not_offered_without_a_held_unit() {
    let mut t = rana_transfer_setup();
    let money_before = t.money(2);
    t.begin_turn(2);
    drain(&mut t);
    t.set_pos(2, tile("Space") - 1);
    t.dice(&[1]);
    t.roll(2).unwrap();
    // No transfer ask: any prompt that comes up is not the rana ask.
    while let Some(p) = t.prompt() {
        assert!(
            !p.title.key().contains("rana_title"),
            "no transfer ask when the mover holds none: {:?}",
            p.title
        );
        t.decline();
    }
    assert!(
        t.money(2) < money_before,
        "the rent was paid: {:?}",
        t.recent_keys(12)
    );
}
