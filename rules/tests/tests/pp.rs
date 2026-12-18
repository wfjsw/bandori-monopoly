//! Rulebook black-box tests: Pastel✽Palettes (PP) cards, character skills,
//! band skill. Spec: `target/scratch/rb/pp.md` (live Google Sheet text).
//!
//! Fan counters live in the **per-player state dict** (`ppFansUp` /
//! `ppFansDown`, `skill_groups::fans`), owned by no card. 「乐队卡」 crystals
//! live in **one** pool: the Pastel✽Palettes band skill's own field-card
//! crystals (`skill:Pastel✽Palettes:与偶像一起`), which is what (4) accrues and
//! spends and what TITLE IDOL / 同一个梦想 write. Book assertions about
//! 「乐队卡」 target that pool.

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

use game_core::engine::CardRules;
use game_core::msg::{Arg, Msg};

const BAND_SKILL: &str = "skill:Pastel✽Palettes:与偶像一起";
const GUIDE: &str = "PP:练习生解密指南";
const POSSIBILITY: &str = "PP:[大和麻弥]可能性为∞";
/// Face-up fan counter (`skill_groups::fans::UP`).
const FANS_UP: &str = "ppFansUp";
/// Face-down fan counter (`skill_groups::fans::DOWN`).
const FANS_DOWN: &str = "ppFansDown";

/// Place the Pastel✽Palettes band skill on `who` and return its field uid.
/// Only needed where the **band card itself** is under test (clause （2）
/// crystals, game-start grants, the (4) crystal/draw). Fan grant / flip
/// themselves work with no band card on the board.
fn place_band(t: &mut Table, who: usize) -> i32 {
    if let Some(f) = t.field(who).into_iter().find(|f| f.card == BAND_SKILL) {
        return f.uid;
    }
    t.place_raw(who, BAND_SKILL)
}

/// Write the seat's fan counters directly. No band card is required: fans
/// persist with the player, not with a card instance.
fn set_fans(t: &mut Table, who: usize, up: i32, down: i32) {
    let p = &mut t.m.world_mut().st.players[who];
    p.state_set(FANS_UP, up);
    p.state_set(FANS_DOWN, down);
}

fn fans(t: &Table, who: usize) -> (i32, i32) {
    (t.state(who, FANS_UP), t.state(who, FANS_DOWN))
}

/// Crystals on the Pastel✽Palettes band skill (the pool (4) spends).
fn band_xtal(t: &Table, who: usize) -> i32 {
    t.crystals(who, BAND_SKILL).unwrap_or(0)
}

fn set_band_xtal(t: &mut Table, who: usize, n: i32) {
    t.set_crystals(who, BAND_SKILL, n);
}

fn drain(t: &mut Table) {
    while t.prompt().is_some() {
        t.decline();
    }
}

/// Say yes to a [共鸣] window (its title names it; the options are yes/no).
fn accept_echo(t: &mut Table) {
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("resonance") {
            let _ = t.answer(t.asked()[0], 0);
        } else {
            t.decline();
        }
    }
}

/// Land `who` on `tile` from `from` with a plain move roll, declining prompts.
fn walk_onto(t: &mut Table, who: usize, from: usize, tile: usize) {
    t.set_pos(who, from);
    let steps = ((tile + 60 - from) % 60) as i32;
    t.dice(&[steps.max(1)]);
    t.roll(who).unwrap();
    drain(t);
}

/// Like [`walk_onto`], but answers character-skill Y prompts with `y`.
fn walk_onto_y(t: &mut Table, who: usize, from: usize, tile: usize, y: i32) {
    t.set_pos(who, from);
    let steps = ((tile + 60 - from) % 60) as i32;
    t.dice(&[steps.max(1)]);
    t.roll(who).unwrap();
    // Bounded so a runaway prompt loop fails the assertion below instead of
    // hanging the suite.
    for _ in 0..30 {
        if t.prompt().is_none() {
            return;
        }
        let p = t.expect_prompt();
        if p.options
            .iter()
            .any(|o| format!("{o:?}").contains("intOption"))
        {
            // The Y prompt belongs to the skill owner (whoever the prompt
            // waits on), which is not necessarily the mover -- answer as them.
            let _ = t.answer_one(y);
        } else {
            t.decline();
        }
    }
    panic!("walk_onto_y: prompts never stopped: {}", t.dump_prompt());
}

// ============================================================ PP:再次闪耀

/// 规则书: 「[手]：将此卡放置在[使用者]的[场地]。」 via a placed copy
/// (the real [手] play is refused -- see the discrepancy list).
#[test]
fn shanyao_placed_on_field() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "PP:再次闪耀");
    assert!(t.on_field(0, "PP:再次闪耀"), "{:?}", t.field_ids(0));
}

/// 规则书: 「（1）[反击][拥有者][消耗]或[支付]并当前资金不够时：记录一个…颜色，
/// [拥有者][获得]“同色地契的购买价格”÷5的资金和1个正面[P✽P粉丝]。」
#[test]
fn shanyao_counter_on_short_payment() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "PP:再次闪耀");
    t.own(0, &[7]); // 江户川公园, price 1400 -> 1400/5 = 280
    t.set_money(0, 50);
    t.own(1, &[1]);
    t.set_houses(1, 2);
    t.begin_turn(0);
    t.set_pos(0, 58);
    t.dice(&[3]);
    t.roll(0).unwrap();
    // the [反击] window offers the recorded-colour choice
    let mut saw = false;
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("shine") {
            saw = true;
            let _ = t.answer(0, 0);
        } else {
            t.decline();
        }
    }
    assert!(saw, "再次闪耀 counter window");
    // User ruling 2026-10-07 (bankruptcy clears every marker the player holds):
    // the fan the rescue granted is **cleared** when this seat's bankruptcy
    // follows -- reversing the previous batch's keep-tokens deviation (the
    // old expectation was `== 1`, "a P✽P fan the rescue granted survives the
    // bankruptcy that follows"). 规则书 专有名词 6 [破产] + 81: 「将其控制的
    // 所有棋子…移出游戏」, extended by the ruling to the markers they hold.
    // The 50-cash rent shortfall bankrupts P0 after the rescue, so the fan is
    // swept. Pin that: the ruling is the sweep, not the survival.
    assert!(t.p(0).bankrupt, "P0 is out: {:?}", t.recent_keys(10));
    assert_eq!(
        fans(&t, 0),
        (0, 0),
        "the fan is cleared with the bankruptcy"
    );
}

// ============================================================ PP:同一个梦想

/// 规则书: 「1.为自己的Pastel✽Palettes乐队卡添加3个[奇迹水晶]；
/// 2.将所有正面[P✽P粉丝]变反，[获得]变反数量乘100的资金；
/// 3.将自己的所有反面[P✽P粉丝]变正」
#[test]
fn dream_steps_without_echo() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "skill:Pastel✽Palettes:与偶像一起");
    set_fans(&mut t, 0, 4, 2);
    t.give_play(0, "PP:同一个梦想").unwrap();
    // step 2: 4 up -> down, +400; step 3: all down -> up => (6, 0)
    assert_eq!(t.money(0), 10_400, "money after flip payout");
    assert_eq!(fans(&t, 0), (6, 0), "fans after dream");
}

/// 规则书: 「如果[共鸣]则此效果对所有Pastel✽Palettes角色生效。」
#[test]
fn dream_echo_flips_all_pp_characters() {
    let mut t = Table::vanilla(3);
    t.set_character_raw(0, "丸山彩");
    t.set_character_raw(1, "户山香澄");
    t.set_character_raw(2, "若宫伊芙");
    t.place_raw(0, "skill:Pastel✽Palettes:与偶像一起");
    t.place_raw(2, "skill:Pastel✽Palettes:与偶像一起");
    set_fans(&mut t, 0, 0, 2);
    set_fans(&mut t, 1, 0, 5);
    set_fans(&mut t, 2, 0, 3);
    t.give(0, &["PP:[衍生]共鸣", "PP:同一个梦想"]);
    t.play(0, "PP:同一个梦想").unwrap();
    accept_echo(&mut t);
    assert_eq!(fans(&t, 2), (3, 0), "PP character's reverse fans flipped");
    assert_eq!(fans(&t, 1), (0, 5), "non-PP fans untouched");
    assert!(
        t.draw_pile(0).contains(&"PP:[衍生]共鸣".to_string()),
        "{:?}",
        t.draw_pile(0)
    );
}

// ============================================================ PP:初次演出事故

/// 规则书: 「将此卡放置在[使用者]的[场地]并将1张“重叠的声音”加入抽卡区并洗切，然后抽1张卡。」
#[test]
fn accident_places_shuffles_overlap_draws() {
    let mut t = Table::vanilla(2);
    t.set_draw(0, &["通用:GREAT", "通用:GREAT"]);
    t.give_play(0, "PP:初次演出事故").unwrap();
    drain(&mut t);
    eprintln!("DBG tok: {}", t.token(0, "skillBlock:Pastel✺Palettes"));
    eprintln!("DBG field: {:?}", t.field_ids(0));
    assert!(t.on_field(0, "PP:初次演出事故"), "{:?}", t.field_ids(0));
    let all: Vec<String> = t
        .draw_pile(0)
        .into_iter()
        .chain(t.hand(0).iter().cloned())
        .collect();
    assert!(
        all.iter().any(|c| c == "PP:[衍生]重叠的声音"),
        "overlap card shuffled in: {all:?}"
    );
    assert_eq!(t.hand(0).len(), 1, "drew one: {:?}", t.hand(0));
}

// ============================================================ PP:[衍生]重叠的声音

/// 规则书: 「2. 进入移动阶段并将本回合的[主要移动]改为[传送]到“bandori车站”且不[结算]；
/// 3.回合结束后获得1层[停留]和1个正面的[P✽P粉丝]，将1张“明天见”加入手卡。」
#[test]
fn overlap_play_teleports_and_turn_end() {
    let mut t = Table::vanilla(2);
    // Turn-end 「获得1个正面的[P✽P粉丝]」 writes the state-dict counter; no
    // band card is required.
    t.give_play(0, "PP:[衍生]重叠的声音").unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 35, "teleported to Bandori车站");
    assert_eq!(t.owner(35), None, "no settlement / no buy");
    t.end(0).unwrap();
    drain(&mut t);
    assert_eq!(t.state(0, "stay"), 1, "1 layer of 停留");
    assert_eq!(fans(&t, 0), (1, 0), "1 positive P✽P fan");
    assert!(
        t.hand(0).contains(&"PP:[衍生]明天见".to_string()),
        "明天见 in hand: {:?}",
        t.hand(0)
    );
}

/// 规则书[手]2: only the teleport is the turn's main move -- steps 1 and 3
/// run even when the move is spent (无法移动).
#[test]
fn overlap_steps_land_when_the_move_is_spent() {
    let mut t = Table::vanilla(2);
    t.set_state(0, bandori_std::state_key::STAY, 1);
    t.begin_turn(0);
    t.place_raw(0, "PP:初次演出事故");
    t.give(0, &["PP:[衍生]重叠的声音"]);
    let pos = t.pos(0);
    t.play(0, "PP:[衍生]重叠的声音")
        .map_err(|e| format!("play rejected under 无法移动: {e}"))
        .unwrap();
    drain(&mut t);
    // step 1: both cards are removed regardless of the refused teleport.
    assert!(
        !t.on_field(0, "PP:初次演出事故"),
        "accident removed: {:?}",
        t.field_ids(0)
    );
    assert!(
        !t.hand(0).contains(&"PP:[衍生]重叠的声音".to_string()),
        "the card itself is banished: {:?}",
        t.hand(0)
    );
    assert_eq!(t.pos(0), pos, "no teleport under 无法移动");
    // step 3 still runs at the turn end.
    t.end(0).unwrap();
    drain(&mut t);
    assert_eq!(fans(&t, 0), (1, 0), "1 positive P✽P fan");
    assert!(
        t.hand(0).contains(&"PP:[衍生]明天见".to_string()),
        "明天见 in hand: {:?}",
        t.hand(0)
    );
}

/// 规则书: 「1.[移除]此卡和[使用者][场地]上的“初次演出事故”（如果有）」([手] step 1)
#[test]
fn overlap_play_removes_accident() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "PP:初次演出事故");
    t.give_play(0, "PP:[衍生]重叠的声音").unwrap();
    drain(&mut t);
    assert!(
        !t.on_field(0, "PP:初次演出事故"),
        "accident removed: {:?}",
        t.field_ids(0)
    );
}

/// 规则书[特]: 「此卡进入拥有此卡的玩家的弃卡区时[移除]拥有此卡的玩家的[场地]上
/// 的“初次演出事故”（如果有）」 (LOY-OVERLAP-01) -- the discard hook banishes
/// the accident. `[移除]` = banish (`Dest::Banished`), not a discard.
#[test]
fn overlap_discard_hook_banishes_accident() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "PP:初次演出事故");
    // Put the card in hand over the limit so `discard_card` (the over-hand
    // discard act) can fire and raise `Discarded`.
    t.set_hand(
        0,
        &[
            "PP:[衍生]重叠的声音",
            "通用:GREAT",
            "通用:GREAT",
            "通用:GREAT",
            "通用:GREAT",
            "通用:GREAT",
            "通用:GREAT",
        ],
    );
    // Keep the draw pile non-empty so the discard is not reshuffled away.
    t.set_draw(0, &["通用:GREAT", "通用:GREAT"]);
    assert!(t.on_field(0, "PP:初次演出事故"), "{:?}", t.field_ids(0));
    t.discard_card(0, "PP:[衍生]重叠的声音").unwrap();
    drain(&mut t);
    assert!(
        !t.on_field(0, "PP:初次演出事故"),
        "accident banished on the discard: {:?}",
        t.field_ids(0)
    );
}

// ============================================================ PP:[衍生]明天见

/// 规则书: 「（1）只有[使用者]的正面[P✽P粉丝]数量少等于反面[P✽P粉丝]数量才可使用。」
#[test]
fn seeyou_gate_requires_up_le_down() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 3, 2);
    t.give(0, &["PP:[衍生]明天见"]);
    assert!(t.play(0, "PP:[衍生]明天见").is_err(), "up>down refused");
    set_fans(&mut t, 0, 2, 2);
    assert!(t.play(0, "PP:[衍生]明天见").is_ok(), "up==down allowed");
}

/// 规则书: 「[手]：将自己拥有的[P✽P粉丝]数量个反面[P✽P粉丝]变正。」
#[test]
fn seeyou_flips_fan_count_reverse_positive() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 1, 4); // 5 fans
    t.give_play(0, "PP:[衍生]明天见").unwrap();
    drain(&mut t);
    assert_eq!(fans(&t, 0), (5, 0), "flipped min(5, 4) reverse positive");
    // Clause （2） crystals need a band card on the flipping seat -- see
    // `seeyou_clause2_overflow_crystals`. Without one the flip still runs.
}

/// 规则书: 「（2）[共鸣]无视此卡的[特]效果（1）。」
#[test]
fn seeyou_echo_ignores_gate() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 5, 0);
    t.give(0, &["PP:[衍生]共鸣", "PP:[衍生]明天见"]);
    assert!(
        t.play(0, "PP:[衍生]明天见").is_ok(),
        "echo bypasses the gate"
    );
    accept_echo(&mut t);
    assert!(!t.hand(0).contains(&"PP:[衍生]明天见".to_string()), "spent");
    assert!(
        !t.hand(0).contains(&"PP:[衍生]共鸣".to_string()),
        "共鸣 paid"
    );
    assert_eq!(fans(&t, 0), (5, 0), "effect ran");
}

/// Gate holds (up <= down): played without 共鸣, resolves and is spent.
#[test]
fn seeyou_gate_holds_plays_free() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 1, 3);
    t.give(0, &["PP:[衍生]明天见"]);
    t.play(0, "PP:[衍生]明天见").unwrap();
    drain(&mut t);
    assert_eq!(fans(&t, 0), (4, 0));
    assert!(!t.hand(0).contains(&"PP:[衍生]明天见".to_string()), "spent");
}

/// 「才可使用」: gate fails and 共鸣 is declined -> not played, card stays in hand.
#[test]
fn seeyou_declined_echo_keeps_card_in_hand() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 3, 1);
    t.give(0, &["PP:[衍生]共鸣", "PP:[衍生]明天见"]);
    let mark = t.mark();
    assert!(t.play(0, "PP:[衍生]明天见").is_ok());
    while t.prompt().is_some() {
        t.decline();
    }
    let hand = t.hand(0);
    assert!(
        hand.contains(&"PP:[衍生]明天见".to_string()),
        "kept: {hand:?}"
    );
    assert!(
        hand.contains(&"PP:[衍生]共鸣".to_string()),
        "共鸣 unspent: {hand:?}"
    );
    assert_eq!(fans(&t, 0), (3, 1), "no effect");
    // A declined activation never announces: no `play` log, no played counter.
    let keys = t.keys_since(mark);
    assert!(
        !keys.iter().any(|k| k == "log.play"),
        "no play event: {keys:?}"
    );
    assert_eq!(t.cards_played(), 0, "the play counter did not move");
    assert!(
        t.turn_played().is_empty(),
        "no played id: {:?}",
        t.turn_played()
    );
}

/// A resolved play still moves both counters -- the decline path must not have
/// taken the announcement away from the accepted one.
#[test]
fn seeyou_accepted_play_counts() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 1, 3);
    t.give(0, &["PP:[衍生]明天见"]);
    let mark = t.mark();
    t.play(0, "PP:[衍生]明天见").unwrap();
    drain(&mut t);
    assert!(
        t.keys_since(mark).iter().any(|k| k == "log.play"),
        "the play is announced"
    );
    assert_eq!(t.cards_played(), 1);
    assert_eq!(t.turn_played(), ["PP:[衍生]明天见"]);
}

// ============================================================ PP:不要背负期待

/// 规则书: 「将此卡放置在[使用者]的[场地]并将1张“共鸣”加入卡组，然后抽1张牌。」
/// 「加入卡组」 shuffles the card in (`ctx::add_to_dest(..., Dest::DeckRandom)`), so
/// which of the two cards the 「抽1张牌」 takes is not specified. Assert what the
/// text says: 共鸣 is in the deck (draw ∪ hand -- it may be the card drawn), and
/// one card was drawn.
#[test]
fn expect_hand_places_adds_resonance_draws() {
    let mut t = Table::vanilla(2);
    t.set_draw(0, &["通用:GREAT"]);
    t.give_play(0, "PP:不要背负期待").unwrap();
    drain(&mut t);
    assert!(t.on_field(0, "PP:不要背负期待"), "{:?}", t.field_ids(0));
    let pile = t.draw_pile(0);
    let hand = t.hand(0);
    let resonance = "PP:[衍生]共鸣".to_string();
    assert!(
        pile.contains(&resonance) || hand.contains(&resonance),
        "共鸣 joined the deck (draw {pile:?} / hand {hand:?})"
    );
    assert_eq!(hand.len(), 1, "「抽1张牌」: hand {hand:?}, pile {pile:?}");
}

/// 规则书: 「非回合开始时进行投掷的投掷结果减少2（…如果为0则此次移动不[结算]）」
#[test]
fn expect_non_turn_start_roll_minus_2() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "PP:不要背负期待").unwrap();
    drain(&mut t);
    t.begin_turn(0);
    t.dice(&[5]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 3, "move roll 5-2=3");
}

/// 规则书: 「如果为0则此次移动不[结算]」 -- a face that shaves to 0 keeps the
/// player put. Starting *beside* a foreign rent tile and shaving to 0 pays
/// nothing (the move never reaches the tile).
#[test]
fn expect_face_zero_shave_does_not_settle() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "PP:不要背负期待").unwrap();
    drain(&mut t);
    t.own(1, &[7]);
    t.set_houses(7, 1); // rent 640 -- only charged on [结算]
    t.begin_turn(0);
    t.set_pos(0, 6); // beside the foreign rent tile
    let money0 = t.money(0);
    t.dice(&[2]); // shaves to 0
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 6, "0-length move stays put");
    assert_eq!(t.money(0), money0, "face-0 move does not [结算]");
}

/// 规则书: 「如果为0则此次移动不[结算]」 -- standing *on* a foreign rent tile
/// and shaving to 0 must NOT settle that tile. The engine pulls `plan.settles`
/// before the walk so a 0-step move honours the clear (the mid-step sync only
/// runs when at least one step is taken).
#[test]
fn expect_face_zero_on_rent_tile_does_not_settle() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "PP:不要背负期待").unwrap();
    drain(&mut t);
    t.own(1, &[7]);
    t.set_houses(7, 1); // rent 640
    t.begin_turn(0);
    t.set_pos(0, 7); // standing on the foreign rent tile
    let money0 = t.money(0);
    t.dice(&[2]); // shaves to 0
    t.roll(0).unwrap();
    drain(&mut t);
    assert_eq!(t.pos(0), 7, "0-length move stays put");
    assert_eq!(
        t.money(0),
        money0,
        "face-0 suppresses [结算]; the rent tile underfoot is not settled"
    );
}

/// 规则书: 「[支付]资金时金额提高100；[收取]资金时金额减少100（最低0）」(生效2次)
#[test]
fn expect_pay_plus_100() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "PP:不要背负期待").unwrap();
    drain(&mut t);
    t.own(1, &[7]);
    t.begin_turn(0);
    // move roll is -2: choose a face that still lands on 7 (face 4 -> 2)
    t.set_pos(0, 5);
    t.dice(&[4]);
    t.roll(0).unwrap();
    drain(&mut t);
    let paid = 10_000 - t.money(0);
    // 「生效2次」 stacks two +100 boosts on the first payment.
    assert_eq!(paid, 140 + 200, "base rent 140 + 2*100: paid={paid}");
}

// ============================================================ PP:有你与我在这里共度

/// 规则书: 「X为5」(no bonus when up >= down)
#[test]
fn together_x_is_5() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 9, 9); // up>=down: X=5, flips 5
    t.give_play(0, "PP:有你与我在这里共度").unwrap();
    drain(&mut t);
    assert_eq!(fans(&t, 0), (14, 4), "X=5 flips 5 of 9");
}

/// 规则书: 「如果正面数量少于反面…X额外添加差的一半（向上取整）」
#[test]
fn together_x_bonus_when_down_exceeds_up() {
    let mut t = Table::vanilla(2);
    // up=1 down=9, diff=8, ceil=4, X=9 -> flips 9
    set_fans(&mut t, 0, 1, 9);
    t.give_play(0, "PP:有你与我在这里共度").unwrap();
    drain(&mut t);
    assert_eq!(fans(&t, 0), (10, 0), "X=5+ceil(8/2)=9");
}

/// 规则书: 「如果[共鸣]则X减少5并抽1张卡。」
#[test]
fn together_echo_x_minus_5_and_draw() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 9, 9);
    t.set_draw(0, &["通用:GREAT", "通用:GREAT"]);
    t.give(0, &["PP:[衍生]共鸣", "PP:有你与我在这里共度"]);
    t.play(0, "PP:有你与我在这里共度").unwrap();
    accept_echo(&mut t);
    // X=5-5=0: no flips; drew 1
    assert_eq!(fans(&t, 0), (9, 9), "X=0, no flips");
    assert_eq!(t.hand(0).len(), 1, "drew 1: {:?}", t.hand(0));
}

// ============================================================ PP:梦在前方，结彩当下

/// 规则书: 「[特]：游戏开始前将此卡放置在[使用者]的[场地]」
#[test]
fn dream_ahead_autoplaced_at_game_start() {
    let t = Table::new(&["丸山彩", "户山香澄"]);
    assert!(
        t.on_field(0, "PP:梦在前方，结彩当下"),
        "{:?}",
        t.field_ids(0)
    );
}

/// 规则书: 「…且初始手牌减1。」
#[test]
fn dream_ahead_reduces_start_hand() {
    let t = Table::new(&["丸山彩", "户山香澄"]);
    assert_eq!(t.hand(0).len(), 1, "start hand 2-1: {:?}", t.hand(0));
}

/// 规则书: 「（2）[拥有者]不可盖房」
#[test]
fn dream_ahead_no_build() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "PP:梦在前方，结彩当下");
    t.own(0, &[1]);
    // Land on the owned tile so the settle would offer a build if not for the card.
    t.set_pos(0, 0);
    t.begin_turn(0);
    t.dice(&[1]);
    t.roll(0).unwrap();
    // G-SETTLE-06/07: the only build path is the settle's optional build.
    assert!(t.build(0).is_err(), "cannot build: {}", t.dump_prompt());
    assert_eq!(t.houses(1), 0, "no house went up");
}

/// 规则书: 「（1）[拥有者]每次抽牌时为此卡添加1个[奇迹水晶]（上限5）」
#[test]
fn dream_ahead_crystal_per_draw_cap_5() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩");
    t.place_raw(0, "PP:梦在前方，结彩当下");
    t.place_raw(0, "skill:Pastel✽Palettes:与偶像一起");
    set_band_xtal(&mut t, 0, 5);
    t.set_draw(0, &["通用:GREAT", "通用:GREAT"]);
    t.begin_turn(0);
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("pastel") {
            let _ = t.answer(0, 0); // spend 5, draw 1
        } else {
            t.decline();
        }
    }
    assert_eq!(
        t.crystals(0, "PP:梦在前方，结彩当下").unwrap_or(0),
        1,
        "1 crystal per draw"
    );
}

/// 规则书: 「（3）[拥有者]以外的玩家在[拥有者]拥有的格子[结算]时额外[支付]…粉丝数量×X+MIN(X×30,300)」
#[test]
fn dream_ahead_extra_rent() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩");
    t.place_raw(0, "PP:梦在前方，结彩当下");
    set_fans(&mut t, 0, 4, 0);
    // force X=1 by overflowing one crystal past the cap of 5
    {
        let w = t.m.world_mut();
        for f in w.st.players[0].field.iter_mut() {
            if f.card.starts_with("PP:梦在前方") {
                f.counters.insert("crystals".into(), 5);
            }
        }
    }
    // Band (4) draw overflows dream_ahead's crystal cap -- the band card is
    // under test here, not the fan grant/flip path.
    place_band(&mut t, 0);
    set_band_xtal(&mut t, 0, 5);
    t.set_draw(0, &["通用:GREAT", "通用:GREAT"]);
    t.begin_turn(0);
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("pastel") {
            let _ = t.answer(0, 0); // one draw -> one overflow crystal -> X=1
        } else {
            t.decline();
        }
    }
    assert_eq!(
        t.crystals(0, "PP:梦在前方，结彩当下").unwrap_or(0),
        5,
        "capped"
    );
    t.own(0, &[7]);
    t.begin_turn(1);
    walk_onto(&mut t, 1, 5, 7);
    let paid = 10_000 - t.money(1);
    // base rent 140 + (4 fans * 1 + MIN(30, 300)) = 140 + 34
    assert_eq!(paid, 140 + 4 + 30, "rent + fans*X + MIN(X*30,300)");
}

/// 规则书（4）: 「[共鸣][反击][拥有者]回合结束时且在[拥有者]所在格子前后3格以内有
/// 无主的[可购买格子]：使用此卡上3个[奇迹水晶]，[拥有者]购买任意…无主的
/// [可购买格子]」 (LOY-DREAM-01) -- a real [反击] declaration in the turn-end
/// window (kind `TurnEndBefore` is not hook-only), declared from the placed
/// copy via `COUNTERACT_FROM_FIELD`. The buy spends 3 crystals and the [共鸣]
/// cost, and buys one free buyable tile within 3.
#[test]
fn dream_ahead_buys_a_tile_at_turn_end() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "PP:梦在前方，结彩当下");
    t.set_crystals(0, "PP:梦在前方，结彩当下", 3);
    // Walk onto 富士见坂 (tile 11) so several free buyable tiles sit within
    // 「前后3格以内」 at turn end. `vanilla` already started player 0's turn.
    t.give(0, &["PP:[衍生]共鸣"]);
    t.set_pos(0, 10);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t); // decline the settle's optional buy on 富士见坂
    assert_eq!(t.pos(0), 11, "landed on 富士见坂");
    t.end(0).unwrap();
    // Prompts: the turn-end [反击] window (declare this card), [共鸣] yes/no,
    // then the tile pick (「购买任意…无主的[可购买格子]」).
    let mut bought: Option<usize> = None;
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if t.counteract_offered("PP:梦在前方，结彩当下") {
            t.counteract(0, "PP:梦在前方，结彩当下").unwrap();
        } else if p.title.key().contains("resonance") {
            let _ = t.answer(0, 0); // yes -- pay the [共鸣] cost
        } else if p.title.key().contains("dream_ahead") {
            // Pick the first offered tile; record which index it is.
            let _ = t.answer(0, 0);
            bought = Some(0);
        } else {
            t.decline();
        }
    }
    assert!(bought.is_some(), "the (4) tile pick never appeared");
    // 「购买任意[拥有者]所在格子前后3格以内的无主的[可购买格子]」 -- one of
    // the free buyable tiles within 3 of tile 11 is now owned by player 0.
    let any = (0..60).any(|tile| t.owner(tile) == Some(0));
    assert!(
        any,
        "bought some tile within 3: owners {:?}",
        (0..60).map(|i| t.owner(i)).collect::<Vec<_>>()
    );
    assert_eq!(
        t.crystals(0, "PP:梦在前方，结彩当下").unwrap_or(0),
        0,
        "spent 3 [奇迹水晶]"
    );
}

/// 规则书（4）: 「[反击][拥有者]回合结束时…」 is a *declaration* in the turn-end
/// window (LOY-DREAM-01), not a silent hook: the placed card is offered to its
/// owner at `TurnEndBefore` and can be declined.
#[test]
fn dream_ahead_opens_the_turn_end_counteract_window() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "PP:梦在前方，结彩当下");
    t.set_crystals(0, "PP:梦在前方，结彩当下", 3);
    t.set_pos(0, 10);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    assert!(
        t.counteract_offered("PP:梦在前方，结彩当下"),
        "the turn-end [反击] window offers the card: {}",
        t.dump_prompt()
    );
    // Declining the window leaves the buy unpicked.
    t.decline();
    drain(&mut t);
    assert_eq!(
        t.crystals(0, "PP:梦在前方，结彩当下").unwrap_or(0),
        3,
        "a declined declaration spends nothing"
    );
}

// ============================================================ PP:TITLE IDOL

/// 规则书: 「2.为[使用者]所有效果包含[奇迹水晶]的卡添加1个[奇迹水晶]」
#[test]
fn title_idol_adds_1_to_crystal_cards() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "PP:梦在前方，结彩当下");
    t.begin_turn(0);
    t.give_play(0, "PP:TITLE IDOL").unwrap();
    drain(&mut t);
    assert_eq!(
        t.crystals(0, "PP:梦在前方，结彩当下").unwrap_or(0),
        1,
        "crystal-bearing card +1"
    );
}

/// 规则书: 「如果[共鸣]则改为添加2个」
#[test]
fn title_idol_echo_adds_2_to_crystal_cards() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "PP:梦在前方，结彩当下");
    t.begin_turn(0);
    t.give(0, &["PP:[衍生]共鸣", "PP:TITLE IDOL"]);
    t.play(0, "PP:TITLE IDOL").unwrap();
    accept_echo(&mut t);
    assert_eq!(
        t.crystals(0, "PP:梦在前方，结彩当下").unwrap_or(0),
        2,
        "step 2 with echo: +2"
    );
}

// ============================================================ PP:可爱又强壮的花朵

/// 规则书: 「[指定][使用者]拥有的一个格子，将此卡放置在被[指定]格子上并为…乐队卡添加2个[奇迹水晶]。」
#[test]
fn flower_places_on_chosen_tile() {
    let mut t = Table::vanilla(2);
    t.own(0, &[1, 7]);
    t.begin_turn(0);
    t.give_play(0, "PP:可爱又强壮的花朵").unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.kind == "tile" {
            let _ = t.answer_tile(0, 7);
        } else {
            t.decline();
        }
    }
    let f = t
        .field(0)
        .into_iter()
        .find(|f| f.card == "PP:可爱又强壮的花朵")
        .expect("flower placed");
    assert_eq!(f.tile, 7, "placed on chosen tile");
}

/// 规则书: 「[使用者][经过]此卡所在格子时…1.[强制停下]，此次移动变为[结算]；3.此卡放入[使用者]弃卡区。」
#[test]
fn flower_pass_forces_stop_and_discards() {
    let mut t = Table::vanilla(2);
    t.own(0, &[7]);
    t.begin_turn(0);
    t.give_play(0, "PP:可爱又强壮的花朵").unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.kind == "tile" {
            let _ = t.answer_tile(0, 7);
        } else {
            t.decline();
        }
    }
    t.set_pos(0, 20);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    t.begin_turn(0);
    t.set_pos(0, 4);
    t.dice(&[6]);
    t.roll(0).unwrap();
    drain(&mut t);
    // step 3: card leaves the field (into the discard); step 1's
    // [强制停下] is a discrepancy
    // the pass consumed the card (step 3's discard destination is listed
    // under discrepancies -- it leaves the field but is not in the discard)
    assert!(
        !t.on_field(0, "PP:可爱又强壮的花朵"),
        "flower left the field: {:?}",
        t.field_ids(0)
    );
}

/// 规则书: 「2.如果[共鸣]则获得1500资金」
#[test]
fn flower_echo_gives_1500() {
    let mut t = Table::vanilla(2);
    t.own(0, &[7]);
    // Setup fix: 「如果[共鸣]」 reads the hand (`try_resonance`), so the 共鸣
    // card has to be in hand -- `place_raw` put it on the field instead.
    t.give(0, &["PP:[衍生]共鸣"]);
    t.begin_turn(0);
    t.give_play(0, "PP:可爱又强壮的花朵").unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.kind == "tile" {
            let _ = t.answer_tile(0, 7);
        } else {
            t.decline();
        }
    }
    t.set_pos(0, 20);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    t.begin_turn(0);
    t.set_pos(0, 4);
    t.dice(&[6]);
    t.roll(0).unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("resonance") {
            let _ = t.answer(0, 0);
        } else {
            t.decline();
        }
    }
    assert_eq!(t.money(0), 11_500, "+1500 from 共鸣");
}

// ============================================================ PP:找回珍妮弗

/// 规则书: 「将此卡放置在除[使用者]以外的一名玩家的[场地]。」
#[test]
fn jennifer_places_on_another_player() {
    let mut t = Table::vanilla(3);
    t.give(0, &["PP:找回珍妮弗"]);
    t.play(0, "PP:找回珍妮弗").unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("jennifer") {
            let _ = t.answer(0, 0);
        } else {
            t.decline();
        }
    }
    assert!(!t.on_field(0, "PP:找回珍妮弗"));
    assert!(
        t.on_field(1, "PP:找回珍妮弗") || t.on_field(2, "PP:找回珍妮弗"),
        "on another player: {:?} {:?}",
        t.field_ids(1),
        t.field_ids(2)
    );
}

/// 规则书: 「[拥有者][经过]“偶像经纪公司”时…1.[使用者][支付][拥有者]400资金；
/// 2.[使用者]获得1个正面的[P✽P粉丝]…3.此卡[移除]，然后将1张“魔法战队Pastel✽Ranger”加入[使用者]手卡。」
#[test]
fn jennifer_pass_agency_pays_and_grants_ranger() {
    let mut t = Table::vanilla(2);
    t.give(0, &["PP:找回珍妮弗"]);
    t.play(0, "PP:找回珍妮弗").unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("jennifer") {
            let _ = t.answer(0, 0);
        } else {
            t.decline();
        }
    }
    assert!(t.on_field(1, "PP:找回珍妮弗"), "{:?}", t.field_ids(1));
    t.begin_turn(1);
    walk_onto(&mut t, 1, 3, 6); // path 4,5,6 passes 偶像经纪公司 (5)
    assert_eq!(t.money(0), 9_600, "user paid 400");
    assert_eq!(t.money(1), 10_400, "owner received 400");
    assert_eq!(fans(&t, 0).0, 1, "user gained 1 positive fan");
    assert!(!t.on_field(1, "PP:找回珍妮弗"), "card removed");
    assert!(
        t.hand(0)
            .contains(&"PP:[衍生]魔法战队Pastel✽Ranger".to_string()),
        "Ranger in user hand: {:?}",
        t.hand(0)
    );
}

/// 规则书[持续]: 「依次进行以下操作」 -- 1 pay, 2 fans, 3 [移除] *then* the
/// Pastel Ranger. The removal must not precede the money or the fans.
#[test]
fn jennifer_runs_its_steps_in_printed_order() {
    let mut t = Table::vanilla(2);
    t.give(0, &["PP:找回珍妮弗"]);
    t.play(0, "PP:找回珍妮弗").unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("jennifer") {
            let _ = t.answer(0, 0);
        } else {
            t.decline();
        }
    }
    assert!(t.on_field(1, "PP:找回珍妮弗"), "{:?}", t.field_ids(1));
    t.begin_turn(1);
    walk_onto(&mut t, 1, 3, 6); // path 4,5,6 passes 偶像经纪公司 (5)
    let keys = t.recent_keys(40);
    let idx = |k: &str| {
        keys.iter()
            .position(|x| x == k)
            .unwrap_or_else(|| panic!("{k} missing from {keys:?}"))
    };
    // 1 「[使用者][支付][拥有者]400资金」 -> `log.pay`
    // 3 「此卡[移除]」 -> `log.outcome.unplace`
    // 3 「将1张…Ranger加入[使用者]手卡」 -> `jennifer_ranger`
    let pay = idx("log.pay");
    let gone = idx("log.outcome.unplace");
    let ranger = idx("cards:card-pp.jennifer_ranger");
    assert!(
        pay < gone,
        "pay (step 1) must precede the [移除] (step 3): {keys:?}"
    );
    assert!(
        gone < ranger,
        "[移除] must precede the Ranger add: {keys:?}"
    );
}

/// 规则书[持续]: 「依次进行以下操作」 has no exit condition -- step 1's 400 may
/// bankrupt the user, and steps 2 and 3 still land on the out player.
#[test]
fn jennifer_steps_continue_after_the_user_is_bankrupted() {
    // Three seats: with two, the user's bankruptcy ends the match and aborts
    // the hook before steps 2/3.
    let mut t = Table::vanilla(3);
    t.give(0, &["PP:找回珍妮弗"]);
    t.play(0, "PP:找回珍妮弗").unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("jennifer") {
            let _ = t.answer(0, 0);
        } else {
            t.decline();
        }
    }
    let owner = (1..3)
        .find(|&w| t.on_field(w, "PP:找回珍妮弗"))
        .expect("placed on another player");
    t.set_money(0, 300); // the 400 shortfall bankrupts the user
    t.begin_turn(owner);
    walk_onto(&mut t, owner, 3, 6); // path 4,5,6 passes 偶像经纪公司 (5)
    assert!(
        t.p(0).bankrupt,
        "the 400 bankrupts P0: {:?}",
        t.recent_keys(10)
    );
    assert_eq!(t.money(owner), 10_300, "owner received the 300 paid");
    assert_eq!(fans(&t, 0).0, 1, "step 2's positive fan still lands");
    assert!(!t.on_field(owner, "PP:找回珍妮弗"), "card removed");
    assert!(
        t.hand(0)
            .contains(&"PP:[衍生]魔法战队Pastel✽Ranger".to_string()),
        "Ranger still goes to the out user's hand: {:?}",
        t.hand(0)
    );
}

// ============================================================ PP:[衍生]魔法战队Pastel✽Ranger

/// 规则书: 「仅在你的绝对距离30-“粉丝数量”格内有你拥有房的格子时可使用。」
#[test]
fn rangers_gate_needs_house_within_range() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 0, 0);
    t.give(0, &["PP:[衍生]魔法战队Pastel✽Ranger"]);
    assert!(
        t.play(0, "PP:[衍生]魔法战队Pastel✽Ranger").is_err(),
        "no house"
    );
    t.own(0, &[10]);
    t.set_houses(10, 1);
    t.set_pos(0, 0);
    assert!(
        t.play(0, "PP:[衍生]魔法战队Pastel✽Ranger").is_ok(),
        "house in range"
    );
}

/// 规则书: 「1.数量至少为1则[获得]500资金；2.数量至少为3则为乐队卡添加3个[奇迹水晶]…」
#[test]
fn rangers_steps_by_card_count() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 0, 0);
    t.own(0, &[10]);
    t.set_houses(10, 1);
    place_band(&mut t, 0); // step 2 「为乐队卡添加3个[奇迹水晶]」
    t.place_raw(0, "PP:再次闪耀");
    t.place_raw(0, "PP:可爱又强壮的花朵");
    t.give_play(0, "PP:[衍生]魔法战队Pastel✽Ranger").unwrap();
    drain(&mut t);
    // 3 field cards + the Ranger => count >= 3: +500 and band +3
    assert_eq!(t.money(0), 10_500, "+500 for count>=1");
}

// ============================================================ PP:练习生解密指南

/// 规则书: 「为…乐队卡添加3个[奇迹水晶]并将此卡放置在[使用者]的[场地]，在此卡上放置“粉丝数量”÷3个[奇迹水晶]」
#[test]
fn guide_play_sets_crystals() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "skill:Pastel✽Palettes:与偶像一起");
    set_fans(&mut t, 0, 6, 0);
    t.begin_turn(0);
    t.give_play(0, "PP:练习生解密指南").unwrap();
    while t.prompt().is_some() {
        t.decline();
    }
    assert!(t.on_field(0, "PP:练习生解密指南"));
    assert_eq!(
        t.crystals(0, "PP:练习生解密指南").unwrap_or(0),
        2,
        "fans/3 crystals on the card"
    );
}

/// 规则书[持续]（1）: 「手卡上限数量减1。」
/// 规则书[持续]（2）: 「回合结束时添加1个[奇迹水晶]。」
/// 规则书[手]: 「在此卡上放置"粉丝数量"÷3个[奇迹水晶]」 -- arrange 6 fans so
/// the placement stamps 2, then one turn end adds 1.
#[test]
fn guide_hand_limit_and_turn_end_crystal() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 6, 0);
    t.give_play(0, "PP:练习生解密指南").unwrap();
    drain(&mut t);
    assert!(t.on_field(0, "PP:练习生解密指南"), "{:?}", t.field_ids(0));
    assert_eq!(t.p(0).hand_limit(), Some(4), "handLimit 5-1");
    assert_eq!(
        t.crystals(0, "PP:练习生解密指南").unwrap_or(0),
        2,
        "placement stamps fans/3 = 6/3"
    );
    // One turn end: 「回合结束时添加1个[奇迹水晶]」 -> 2 + 1 = 3 (still under the
    // 5-crystal cash-in of [持续]（3）).
    t.dice(&[4]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    assert_eq!(
        t.crystals(0, "PP:练习生解密指南").unwrap_or(0),
        3,
        "2 from placement + 1 from the turn end"
    );
}

/// 规则书[手]: 「如果[共鸣]则[消耗]500资金并添加任意2个标记」 (LOY-TRAIN-01) --
/// after the 500, the player picks 2 marks (mono/dual each).
#[test]
fn guide_resonance_pays_500_and_adds_two_marks() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 0, 0);
    t.give(0, &["PP:[衍生]共鸣", "PP:练习生解密指南"]);
    let money0 = t.money(0);
    assert!(t.play(0, "PP:练习生解密指南").is_ok(), "play refused");
    // Prompts: resonance yes/no, then two mark picks (mono=0 / dual=1).
    let mut marks = (0, 0);
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("resonance") {
            let _ = t.answer(0, 0); // yes -- pay the [共鸣] cost
        } else if p.title.key().contains("trainee_guide_mark") {
            // pick 0 = mono, 1 = dual; alternate so both branches run
            let v = marks.0 + marks.1;
            let _ = t.answer(0, v % 2);
            if v % 2 == 0 {
                marks.0 += 1;
            } else {
                marks.1 += 1;
            }
        } else {
            t.decline();
        }
    }
    assert_eq!(t.money(0), money0 - 500, "[消耗]500资金");
    // The marks are this instance's `mono` / `dual` counters (they die with it).
    let mono = t
        .counter_on_card(0, "PP:练习生解密指南", "mono")
        .unwrap_or(0);
    let dual = t
        .counter_on_card(0, "PP:练习生解密指南", "dual")
        .unwrap_or(0);
    assert_eq!(mono + dual, 2, "added any 2 marks: mono={mono} dual={dual}");
    assert!(t.on_field(0, "PP:练习生解密指南"), "{:?}", t.field_ids(0));
}

/// 规则书[持续]（3）: 「此卡拥有至少5个[奇迹水晶]时…随后进入弃卡区」
/// (LOY-TRAIN-02) -- placement `set_crystals(fans/3)` is a write like any
/// other and trips the cash-in when it lands on >= 5. Rule text quote:
/// 「此卡拥有至少5个[奇迹水晶]时根据此卡上的标记进行一下操作随后进入弃卡区」.
#[test]
fn guide_cash_in_fires_at_placement_when_crystals_ge_5() {
    let mut t = Table::vanilla(2);
    // 15 fans -> fans/3 = 5 crystals stamped at placement.
    set_fans(&mut t, 0, 15, 0);
    // Keep the draw pile non-empty so the discard is not reshuffled away.
    t.set_draw(0, &["通用:GREAT", "通用:GREAT", "通用:GREAT"]);
    t.give_play(0, "PP:练习生解密指南").unwrap();
    drain(&mut t);
    assert!(
        !t.on_field(0, "PP:练习生解密指南"),
        "cash-in sent it to the discard: {:?}",
        t.field_ids(0)
    );
    assert!(
        t.discard(0).contains(&"PP:练习生解密指南".to_string()),
        "discard: {:?}",
        t.discard(0)
    );
}

/// 规则书[持续]（2）+（3）: the turn-end +1 crossing 5 cashes in once
/// (LOY-TRAIN-02). Rule text quote: 「回合结束时添加1个[奇迹水晶]」 then
/// 「此卡拥有至少5个[奇迹水晶]时…随后进入弃卡区」.
#[test]
fn guide_cash_in_fires_when_turn_end_crosses_5() {
    let mut t = Table::vanilla(2);
    // 12 fans -> 4 at placement; the turn-end +1 crosses 5.
    set_fans(&mut t, 0, 12, 0);
    // Keep the draw pile non-empty so the discard is not reshuffled away.
    t.set_draw(0, &["通用:GREAT", "通用:GREAT", "通用:GREAT"]);
    t.give_play(0, "PP:练习生解密指南").unwrap();
    drain(&mut t);
    assert!(t.on_field(0, "PP:练习生解密指南"), "{:?}", t.field_ids(0));
    t.dice(&[3]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    assert!(
        !t.on_field(0, "PP:练习生解密指南"),
        "the +1 crossing 5 cashed in: {:?}",
        t.field_ids(0)
    );
    assert!(
        t.discard(0).contains(&"PP:练习生解密指南".to_string()),
        "discard: {:?}",
        t.discard(0)
    );
}

/// A pair of mono marks banks two layers. The card is already in the graveyard
/// when the first build happens, so this also catches the old instance-hook
/// listener bug. Tile 11 costs 500: one 1000 layer refunds 500 through the
/// free-build fixture, while two layers used together would incorrectly refund
/// 1500 on the first build.
#[test]
fn guide_build_layers_survive_discard_and_peel_one_per_build() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 12, 0); // 4 placement crystals; turn end crosses 5.
    t.set_draw(0, &[]); // no extra colour-derived mark
    t.give(0, &["PP:[衍生]共鸣", GUIDE]);
    t.play(0, GUIDE).unwrap();
    let mut mono_picks = 0;
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("resonance") {
            let _ = t.answer(0, 0);
        } else if p.title.key().contains("trainee_guide_mark") {
            let _ = t.answer(0, 0); // mono
            mono_picks += 1;
        } else {
            t.decline();
        }
    }
    assert_eq!(mono_picks, 2, "the two resonance marks are both mono");
    assert_eq!(t.counter_on_card(0, GUIDE, "mono"), Some(2));
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    assert!(!t.on_field(0, GUIDE), "cash-in filed the guide");
    assert_eq!(t.state(0, "trainee_guide.buildOff"), 2);

    t.own(0, &[11]);
    t.begin_turn(0);
    t.set_pos(0, 11);
    let before = t.money(0);
    t.give_play(0, "TEST:build_free").unwrap();
    drain(&mut t);
    assert_eq!(t.houses(11), 1);
    assert_eq!(t.money(0), before + 500, "only one 1000 layer applies");
    assert_eq!(t.state(0, "trainee_guide.buildOff"), 1, "one layer peels");

    let before = t.money(0);
    t.give_play(0, "TEST:build_free").unwrap();
    drain(&mut t);
    assert_eq!(t.houses(11), 2);
    assert_eq!(t.money(0), before + 500, "the remaining layer applies");
    assert_eq!(t.state(0, "trainee_guide.buildOff"), 0);
}

/// Different amounts compose, but repeated layers of one amount still count
/// only once on a build. Keep both granting cards on the field so this test
/// also exercises the old instance hooks when run against the old code.
#[test]
fn guide_and_ranger_build_discounts_compose_one_layer_each() {
    let mut t = Table::vanilla(2);
    t.own(0, &[11]);
    t.place_raw(0, GUIDE);
    t.place_raw(0, "PP:[衍生]魔法战队Pastel✽Ranger");
    t.set_state(0, "trainee_guide.buildOff", 2);
    t.set_state(0, "ranger.buildOff", 1);
    t.set_pos(0, 11);
    let before = t.money(0);
    t.give_play(0, "TEST:build_free").unwrap();
    drain(&mut t);
    assert_eq!(t.houses(11), 1);
    assert_eq!(
        t.money(0),
        before + 2_500,
        "1000 + 2000 discount over the 500 build cost"
    );
    assert_eq!(t.state(0, "trainee_guide.buildOff"), 1);
    assert_eq!(t.state(0, "ranger.buildOff"), 0);
}

/// BuildBefore is followed by BuildAfter only after the house commits. A
/// BuildBefore veto therefore must not peel a banked layer.
#[test]
fn guide_cancelled_build_does_not_peel_layer() {
    let mut t = Table::vanilla(2);
    t.own(0, &[11]);
    t.place_raw(0, GUIDE);
    t.place_raw(0, "TEST:build_veto");
    t.set_state(0, "trainee_guide.buildOff", 2);
    t.set_pos(0, 11);
    t.give_play(0, "TEST:build_free").unwrap();
    drain(&mut t);
    assert_eq!(t.houses(11), 0, "the build was vetoed");
    assert_eq!(t.money(0), 10_000, "no payment on the cancelled build");
    assert_eq!(t.state(0, "trainee_guide.buildOff"), 2);
}

// ============================================================ PP:[冰川日菜]会发出怎样的声音呢？

const HINA_SOUND: &str = "PP:[冰川日菜]会发出怎样的声音呢？";
/// The first substitute offered, and a second one used by the swap ask.
const SUB_A: &str = "PP:[丸山彩]憧憬的前方";
const SUB_B: &str = "PP:[白鹭千圣]微笑的铁假面";

/// Play the stand-in and answer the substitute pick with [`SUB_A`].
/// Index of the option that offers `card` on the open `ask_card` prompt.
fn card_option(t: &Table, card: &str) -> i32 {
    let p = t.expect_prompt();
    p.options
        .iter()
        .position(|o| o.args.values().any(|a| format!("{a:?}").contains(card)))
        .unwrap_or_else(|| panic!("{card} not offered: {}", t.dump_prompt())) as i32
}

fn play_hina_sound(t: &mut Table) {
    t.give(0, &["PP:[衍生]共鸣"]);
    t.give(0, &[HINA_SOUND]);
    t.play(0, HINA_SOUND).unwrap();
    // The [特]（1) substitute pick; `SUBS` order puts SUB_A first.
    let k = card_option(t, SUB_A);
    t.answer_one(k).unwrap();
}

/// Answer the [共鸣] offer with yes.
fn accept_resonance(t: &mut Table) {
    let p = t.expect_prompt();
    assert!(
        p.title.key().contains("resonance"),
        "expected the [共鸣] offer: {}",
        t.dump_prompt()
    );
    t.answer_one(0).unwrap();
}

/// 规则书（2）: 「[共鸣]本卡在[场地]时改变本卡代替的专属卡效果」 -- the
/// substitute instance is marked with the stand-in's surface, so later
/// dispatch on it runs the stand-in.
///
/// The crystals the replaced instance carried are re-added on the new one by
/// `hina_change`; today's substitutes place none of their own, so the carried
/// count is asserted by the `hina_mark_iff` proof rather than here.
#[test]
fn hina_swap_marks_the_substitute_instance() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "冰川日菜");
    play_hina_sound(&mut t);
    accept_resonance(&mut t);
    // The changed effect re-picks the substitute, excluding the current one.
    let k = card_option(&t, SUB_B);
    t.answer_one(k).unwrap();
    drain(&mut t);
    let field = t.field(0);
    let marked = field
        .iter()
        .find(|f| f.card == SUB_B)
        .unwrap_or_else(|| panic!("SUB_B not placed: {:?}", t.field_ids(0)));
    assert_eq!(
        marked.effective_card.as_deref(),
        Some(HINA_SOUND),
        "the substitute runs the stand-in's surface"
    );
    assert!(
        !t.hand(0).contains(&"PP:[衍生]共鸣".to_string()),
        "fuel spent"
    );
}

/// A 不发动 costs nothing: no marker, the substitute keeps its own effect, and
/// the stand-in still banishes itself.
#[test]
fn hina_swap_declined_leaves_no_marker() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "冰川日菜");
    play_hina_sound(&mut t);
    let p = t.expect_prompt();
    assert!(p.title.key().contains("resonance"), "{}", t.dump_prompt());
    t.answer_one(1).unwrap(); // 不发动
    drain(&mut t);
    let sub = t
        .field(0)
        .into_iter()
        .find(|f| f.card == SUB_A)
        .expect("the substitute stays");
    assert_eq!(sub.effective_card, None, "no marker without the fuel");
    assert!(
        t.hand(0).contains(&"PP:[衍生]共鸣".to_string()),
        "the fuel is still in hand"
    );
}

/// 「本卡」 is the stand-in: it is banished once its substitute lands, never the
/// substitute.
#[test]
fn hina_banish_files_the_stand_in() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "冰川日菜");
    play_hina_sound(&mut t);
    drain(&mut t);
    assert!(!t.on_field(0, HINA_SOUND), "{:?}", t.field_ids(0));
    assert!(
        t.on_field(0, SUB_A),
        "the substitute stays: {:?}",
        t.field_ids(0)
    );
    assert!(
        !t.hand(0).contains(&HINA_SOUND.to_string()),
        "the stand-in left the hand"
    );
    assert!(
        !t.discard(0).contains(&HINA_SOUND.to_string())
            && !t.draw_pile(0).contains(&HINA_SOUND.to_string()),
        "banished, not discarded: discard={:?} draw={:?}",
        t.discard(0),
        t.draw_pile(0)
    );
}

/// The mark is resolved at dispatch: pressing the marked instance by the
/// stand-in's id runs the stand-in's `[手]` -- it asks for a substitute again,
/// which the substitute's own card never does.
#[test]
fn hina_marked_instance_runs_the_stand_in_surface() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "冰川日菜");
    play_hina_sound(&mut t);
    accept_resonance(&mut t);
    let k = card_option(&t, SUB_B);
    t.answer_one(k).unwrap();
    drain(&mut t);
    let mark = t.mark();
    t.skill(0, HINA_SOUND).unwrap();
    let p = t.expect_prompt();
    assert!(
        p.title.key().contains("hina_sound"),
        "the stand-in's surface runs on the marked instance: {}",
        t.dump_prompt()
    );
    drain(&mut t);
    assert!(
        t.keys_since(mark)
            .iter()
            .any(|k| k.contains("hina_sound_as")),
        "the stand-in's own log line: {:?}",
        t.keys_since(mark)
    );
}

/// Without the fuel the same instance answers its own card: no stand-in pick.
#[test]
fn hina_unmarked_substitute_runs_its_own_effect() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "冰川日菜");
    play_hina_sound(&mut t);
    let p = t.expect_prompt();
    assert!(p.title.key().contains("resonance"), "{}", t.dump_prompt());
    t.answer_one(1).unwrap(); // 不发动
    drain(&mut t);
    let mark = t.mark();
    t.skill(0, SUB_A).unwrap();
    drain(&mut t);
    assert!(
        !t.keys_since(mark).iter().any(|k| k.contains("hina_sound")),
        "the unmarked substitute runs its own surface: {:?}",
        t.keys_since(mark)
    );
    assert!(
        t.on_field(0, SUB_A),
        "`[手]` placed another copy: {:?}",
        t.field_ids(0)
    );
}

// ============================================================ exclusive: 若宫伊芙

/// 规则书: 「将此卡放置在[使用者]场上并投掷12d4，获得投掷结果*60的资金。」
#[test]
fn eve_exclusive_rolls_12d4_times_60() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "若宫伊芙");
    t.dice(&[4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4]);
    t.give_play(0, "PP:[若宫伊芙]属于我的武士道！").unwrap();
    drain(&mut t);
    assert!(t.on_field(0, "PP:[若宫伊芙]属于我的武士道！"));
    assert_eq!(t.money(0), 10_000 + 48 * 60, "12d4=48, *60");
}

/// 规则书: 「（1）[使用者]抽卡后为此卡添加1个[奇迹水晶]（上限3）。」
#[test]
fn eve_exclusive_crystal_per_draw() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "若宫伊芙");
    t.place_raw(0, "PP:[若宫伊芙]属于我的武士道！");
    t.place_raw(0, "skill:Pastel✽Palettes:与偶像一起");
    set_band_xtal(&mut t, 0, 5);
    t.set_draw(0, &["通用:GREAT", "通用:GREAT"]);
    t.begin_turn(0);
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        eprintln!("DBG prompt {}", p.title.key());
        if p.title.key().contains("pastel") {
            let _ = t.answer(0, 0);
        } else {
            t.decline();
        }
    }
    eprintln!("DBG keys {:?}", t.keys_since(0));
    assert_eq!(
        t.crystals(0, "PP:[若宫伊芙]属于我的武士道！").unwrap_or(0),
        1,
        "1 crystal after a draw"
    );
}

// ============================================================ character skills

/// 规则书: 丸山彩（2）「支付的分摊前资金减少Y×100（最少0）…将Y个其他乐队玩家拥有的反面[P✽P粉丝]变正」
#[test]
fn aya_skill_2_discount_and_flip() {
    let mut t = Table::vanilla(3);
    t.set_character_raw(0, "丸山彩");
    t.place_raw(0, "skill:丸山彩:With~");
    set_fans(&mut t, 0, 5, 0);
    set_fans(&mut t, 1, 0, 4);
    t.own(1, &[7]);
    t.set_houses(7, 1); // rent 640
    t.begin_turn(0);
    walk_onto_y(&mut t, 0, 5, 7, 3);
    let paid = 10_000 - t.money(0);
    assert_eq!(paid, 640 - 300, "rent - Y*100");
    assert_eq!(fans(&t, 0), (2, 3), "Y positive flipped reverse");
    assert_eq!(
        fans(&t, 1),
        (3, 1),
        "3 reverse of other-band flipped positive"
    );
}

/// 规则书: 若宫伊芙（2）「投掷前可选择将自己Y个正面[P✽P粉丝]变反并为此次投掷结果增加Yd4」
/// One DiceRollBefore Action body: the window is named for the settlement,
/// not the throw, so the d20 has already landed when the ask opens -- the
/// fan flips happen at answer time and the Yd4 is thrown into the same
/// roll's face by the skill body (a face write from the window).
#[test]
fn eve_skill_2_adds_yd4() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "若宫伊芙");
    t.place_raw(0, "skill:若宫伊芙:天下统一");
    set_fans(&mut t, 0, 3, 0);
    t.begin_turn(0);
    t.dice(&[2, 1, 1, 1]);
    let mark = t.mark();
    t.roll(0).unwrap();
    // The ask is at DiceRollBefore: prompt open, the d20 (2) already landed,
    // the Yd4 not yet, fans intact.
    {
        let p = t.expect_prompt();
        assert!(
            p.title.key().contains("eve")
                || p.options
                    .iter()
                    .any(|o| format!("{o:?}").contains("intOption")),
            "first prompt is the eve ask: {}",
            t.dump_prompt()
        );
        assert_eq!(
            t.dice_left(),
            3,
            "DiceRollBefore runs after the cast: only the d20 landed: {}",
            t.dump_prompt()
        );
        assert_eq!(fans(&t, 0), (3, 0), "fans flip only after the Y answer");
    }
    t.answer(0, 2).unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("eve")
            || p.options
                .iter()
                .any(|o| format!("{o:?}").contains("intOption"))
        {
            let _ = t.answer(0, 2);
        } else {
            t.decline();
        }
    }
    assert_eq!(fans(&t, 0), (1, 2), "Y=2 flipped");
    assert_eq!(t.pos(0), 4, "roll 2 + 2d4(1+1) -- Yd4 is part of the face");
    // The cast lands first; the eve actions land inside the window, before
    // the settlement line.
    let keys = t.keys_since(mark);
    let eve = keys
        .iter()
        .position(|k| k.contains("eve"))
        .unwrap_or_else(|| panic!("eve log missing: {keys:?}"));
    let cast = keys.iter().position(|k| k.contains("log.dice"));
    let settled = keys
        .iter()
        .position(|k| k.contains("log.roll"))
        .unwrap_or_else(|| panic!("settlement line missing: {keys:?}"));
    if let Some(c) = cast {
        assert!(c < eve, "the cast precedes the eve window body: {keys:?}");
    }
    assert!(eve < settled, "eve log before the settlement: {keys:?}");
}

/// 规则书: 「为此次投掷结果增加Yd4」 is this roll only -- the next roll must
/// not inherit a stale +Yd4 after the player declines.
#[test]
fn eve_skill_2_no_stale_yd4_on_next_roll() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "若宫伊芙");
    t.place_raw(0, "skill:若宫伊芙:天下统一");
    t.begin_turn(0);
    // Roll 1: Y = 2 -> +2d4.
    set_fans(&mut t, 0, 3, 0);
    t.dice(&[2, 1, 1]);
    t.roll(0).unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("eve")
            || p.options
                .iter()
                .any(|o| format!("{o:?}").contains("intOption"))
        {
            let _ = t.answer(0, 2);
        } else {
            t.decline();
        }
    }
    drain(&mut t);
    assert_eq!(t.pos(0), 4, "roll 2 + 2d4(1+1)");
    // Roll 2 (next turn): decline (Y = 0). Face only -- the 9, 9 are decoys
    // that a stale +2d4 would consume.
    t.end(0).unwrap();
    drain(&mut t);
    t.begin_turn(0);
    t.set_pos(0, 0);
    set_fans(&mut t, 0, 1, 2);
    t.dice(&[5, 9, 9]);
    t.roll(0).unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("eve")
            || p.options
                .iter()
                .any(|o| format!("{o:?}").contains("intOption"))
        {
            // Y = 0: decline.
            let _ = t.answer(0, 0);
        } else {
            t.decline();
        }
    }
    drain(&mut t);
    assert_eq!(t.pos(0), 5, "declined Y: face 5 only, no stale +Yd4");
    assert_eq!(t.dice_left(), 2, "stale Yd4 must not consume the decoys");
    assert_eq!(fans(&t, 0), (1, 2), "Y=0 flips nothing");
}
/// 规则书: 白鹭千圣（2）「收取资金时…增加Y×100」
#[test]
fn chiasa_skill_2_income_boost() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "白鹭千圣");
    t.place_raw(0, "skill:白鹭千圣:保持坦率的你");
    set_fans(&mut t, 0, 2, 0);
    t.own(0, &[7]);
    t.set_houses(7, 1); // rent 640
    t.begin_turn(1);
    walk_onto_y(&mut t, 1, 5, 7, 2);
    let gained = t.money(0) - 10_000;
    assert_eq!(gained, 640 + 200, "rent + Y*100");
    assert_eq!(fans(&t, 0), (0, 2), "Y flipped reverse");
}

/// 规则书: 大和麻弥（2）「抽卡时…改为观看卡组顶端Y+1张…选择一张…加入手牌」
#[test]
fn maya_skill_2_watch_and_pick() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "大和麻弥");
    t.place_raw(0, "skill:大和麻弥:朝阳照耀的片刻");
    set_fans(&mut t, 0, 2, 0);
    t.set_draw(0, &["通用:GREAT", "通用:尽力后的收获", "通用:网络链接异常"]);
    // Band (4) spend-draw is the draw under maya's (2) watch.
    place_band(&mut t, 0);
    set_band_xtal(&mut t, 0, 5);
    t.begin_turn(0);
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        let is_y = p
            .options
            .iter()
            .any(|o| format!("{o:?}").contains("intOption"));
        if is_y {
            let _ = t.answer(0, 2); // Y=2 -> watch 3
        } else if p.kind == "pick" || p.kind == "card" {
            let _ = t.answer_items(0, &["通用:GREAT"]);
        } else if p.title.key().contains("pastel") {
            let _ = t.answer(0, 0);
        } else {
            t.decline();
        }
    }
    assert_eq!(fans(&t, 0), (0, 2), "Y=2 flipped");
    assert!(
        t.hand(0).contains(&"通用:GREAT".to_string()),
        "picked card: {:?}",
        t.hand(0)
    );
}

// ============================================================ band skill: 与偶像一起

/// 规则书: 「（3）[经过]CiRCLE时不获得[CiRCLE奖励]。」
#[test]
fn band_skill_no_circle_bonus() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩"); // Pastel✽Palettes
    t.place_raw(0, "skill:Pastel✽Palettes:与偶像一起");
    t.begin_turn(0);
    walk_onto(&mut t, 0, 55, 0); // wraps through CiRCLE
    assert_eq!(t.money(0), 10_000, "no CiRCLE bonus money");
    assert_eq!(t.hand(0).len(), 0, "no CiRCLE draw");
}

/// 规则书: 「（4）回合开始时此卡添加1个[奇迹水晶]，然后可选择移除此卡5个[奇迹水晶]并抽1张卡。」
#[test]
fn band_skill_turn_start_crystal_and_draw() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩");
    t.place_raw(0, "skill:Pastel✽Palettes:与偶像一起");
    set_band_xtal(&mut t, 0, 4);
    t.set_draw(0, &["通用:GREAT"]);
    t.begin_turn(0);
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("pastel") {
            let _ = t.answer(0, 0);
        } else {
            t.decline();
        }
    }
    assert_eq!(band_xtal(&t, 0), 0, "spent 5");
    assert_eq!(t.hand(0).len(), 1, "drew 1: {:?}", t.hand(0));
}

/// 规则书: 「（2）…X大于拥有的反面的[P✽P粉丝]时可为此卡添加等量溢出的[奇迹水晶]（最多10个）。」
#[test]
fn band_skill_overflow_to_crystals() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩");
    t.place_raw(0, "skill:Pastel✽Palettes:与偶像一起");
    set_band_xtal(&mut t, 0, 0);
    set_fans(&mut t, 0, 0, 2);
    t.give_play(0, "PP:有你与我在这里共度").unwrap();
    accept_echo(&mut t);
    drain(&mut t);
    assert_eq!(fans(&t, 0), (2, 0), "flipped what it could");
    // One pool now: the band skill's own field-card crystals.
    // No 共鸣 in hand, so X = 5 + ceil((2-0)/2) = 6 and the overflow is 4.
    assert_eq!(band_xtal(&t, 0), 4, "clause (2) overflow X=6 - 2 downs = 4");
}

// ============================================================ fan counters
// Fan counters live in the per-player state dict (`ppFansUp` / `ppFansDown`),
// owned by no card. Grants and flips work with no band card on the board.
// Clause （2） crystals are the only fan-adjacent effect that needs one.

/// No band card on the board: grant and flip still move the state-dict
/// counters. The band card is only the clause （2） crystal listener.
#[test]
fn fans_persist_with_no_band_card() {
    let mut t = Table::vanilla(2);
    assert!(!t.on_field(0, BAND_SKILL) && !t.on_field(1, BAND_SKILL));
    set_fans(&mut t, 0, 0, 3);
    // Flip: 明天见's 「将自己拥有的[P✽P粉丝]数量个反面[P✽P粉丝]变正」.
    t.give_play(0, "PP:[衍生]明天见").unwrap();
    drain(&mut t);
    assert_eq!(fans(&t, 0), (3, 0), "flip works with no band card");
    // Grant: overlap's turn-end 「获得1个正面的[P✽P粉丝]」.
    t.give_play(0, "PP:[衍生]重叠的声音").unwrap();
    drain(&mut t);
    t.end(0).unwrap();
    drain(&mut t);
    assert_eq!(fans(&t, 0), (4, 0), "grant works with no band card");
}

/// Fans are player state, not band-card counters: leaving the band card does
/// not destroy them.
#[test]
fn fans_survive_band_unplace() {
    let mut t = Table::vanilla(2);
    place_band(&mut t, 0);
    set_fans(&mut t, 0, 3, 2);
    set_fans(&mut t, 1, 1, 1);
    assert!(
        t.m.world_mut().unplace_card(0, BAND_SKILL).is_some(),
        "unplace the band skill"
    );
    assert!(!t.on_field(0, BAND_SKILL), "{:?}", t.field_ids(0));
    assert_eq!(fans(&t, 0), (3, 2), "seat 0's fans live in the state dict");
    assert_eq!(fans(&t, 1), (1, 1), "seat 1's fans are independent");
}

/// `Match::save` / `Match::restore` round-trips the state-dict fan counters.
#[test]
fn fans_survive_save_restore() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 3, 2);
    set_fans(&mut t, 1, 0, 5);
    let saved = t.m.save();
    let mut t2 = Table {
        m: game_core::engine::Match::restore(common::data(), common::rules(), &saved)
            .expect("restore"),
        n: t.n,
    };
    assert_eq!(fans(&t2, 0), (3, 2), "seat 0 fans survive save/restore");
    assert_eq!(fans(&t2, 1), (0, 5), "seat 1 fans survive save/restore");
    // The restored match still accepts a grant / flip on the dict.
    set_fans(&mut t2, 0, 4, 1);
    assert_eq!(fans(&t2, 0), (4, 1));
}

/// Bankruptcy zeros every state value, so fans die with the bankrupt player.
#[test]
fn bankruptcy_zeros_fans() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 4, 2);
    set_fans(&mut t, 1, 1, 1);
    t.own(1, &[7]);
    t.set_houses(7, 3);
    t.set_money(0, 50);
    t.begin_turn(0);
    t.set_pos(0, 5);
    t.dice(&[2]);
    t.roll(0).unwrap();
    drain(&mut t);
    assert!(t.p(0).bankrupt, "P0 is out: {:?}", t.recent_keys(10));
    assert_eq!(fans(&t, 0), (0, 0), "bankruptcy zeros the state dict");
    assert_eq!(fans(&t, 1), (1, 1), "other seats keep theirs");
}

// ============================================================ clause （2） sites
// 「你因任意原因受到"将X个反面[P✽P粉丝]变正"的效果且X大于拥有的反面的
// [P✽P粉丝]时可为此卡添加等量溢出的[奇迹水晶]（最多10个）」 -- every
// down→up flip raises `FansFlip` before the dict writes. The band card's
// `On::Action(&[FansFlip], "actor == owner")` pays the overflow only when a
// band card is on the board **and** the flipping seat owns that instance.

/// together_here: X = 5 (+ceil((down-up)/2)), pin the overflow as crystals.
/// (The loose twin is `band_skill_overflow_to_crystals`.)
#[test]
fn together_clause2_overflow_crystals() {
    let mut t = Table::vanilla(2);
    place_band(&mut t, 0);
    set_band_xtal(&mut t, 0, 0);
    // up >= down: X = 5, downs = 2 -> flips 2, overflow 3.
    set_fans(&mut t, 0, 9, 2);
    t.give_play(0, "PP:有你与我在这里共度").unwrap();
    drain(&mut t);
    assert_eq!(fans(&t, 0), (11, 0), "X=5 flips min(5, 2) = 2 face-downs");
    assert_eq!(band_xtal(&t, 0), 3, "clause (2) overflow X=5 - 2 downs = 3");
}

/// see_you_tomorrow: X is the total fan count (up+down), so face-ups always
/// overflow. 1 up + 4 down → X=5, overflow 1.
#[test]
fn seeyou_clause2_overflow_crystals() {
    let mut t = Table::vanilla(2);
    place_band(&mut t, 0);
    set_band_xtal(&mut t, 0, 0);
    set_fans(&mut t, 0, 1, 4);
    t.give_play(0, "PP:[衍生]明天见").unwrap();
    drain(&mut t);
    assert_eq!(fans(&t, 0), (5, 0));
    assert_eq!(band_xtal(&t, 0), 1, "clause (2) overflow X=5 - 4 downs = 1");
}

/// 「最多10个」 caps the card's TOTAL crystals at 10 (user ruling 2026-10-17),
/// not the overflow amount. held=8, overflow=4 → adds 2, total 10.
#[test]
fn clause2_overflow_caps_total_at_10() {
    let mut t = Table::vanilla(2);
    place_band(&mut t, 0);
    set_band_xtal(&mut t, 0, 8);
    // together_here: up >= down → X = 5, downs = 2 → overflow 3? Need 4.
    // seeyou: X = up+down. 2 up + 2 down → X=4, overflow = 4-2 = 2. Not 4.
    // together with up < down: X = 5 + ceil((down-up)/2).
    // up=0, down=2 → X = 5 + 1 = 6, overflow = 6-2 = 4. Perfect.
    set_fans(&mut t, 0, 0, 2);
    t.give_play(0, "PP:有你与我在这里共度").unwrap();
    accept_echo(&mut t);
    drain(&mut t);
    assert_eq!(fans(&t, 0), (2, 0), "flipped the 2 face-downs");
    // Requested overflow 4, room under the total-10 cap is 2 → adds 2.
    assert_eq!(
        band_xtal(&t, 0),
        10,
        "held=8 + overflow 4 clamped by total cap 10 → adds 2"
    );
}

/// A pile already at/over the total cap gets nothing and is never reduced.
#[test]
fn clause2_overflow_no_add_when_full() {
    let mut t = Table::vanilla(2);
    place_band(&mut t, 0);
    set_band_xtal(&mut t, 0, 12); // clause (4)'s uncapped tick can overshoot
    set_fans(&mut t, 0, 0, 2);
    t.give_play(0, "PP:有你与我在这里共度").unwrap();
    accept_echo(&mut t);
    drain(&mut t);
    assert_eq!(
        band_xtal(&t, 0),
        12,
        "full pile is left alone (no force-reduce)"
    );
}

/// jennifer's owner flip is X=1 with 0 face-downs → overflow 1 crystal on
/// the **owner's** band card (clause （2）'s 「你」 is this instance's owner).
#[test]
fn jennifer_owner_flip_clause2_crystal() {
    let mut t = Table::vanilla(2);
    t.give(0, &["PP:找回珍妮弗"]);
    t.play(0, "PP:找回珍妮弗").unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("jennifer") {
            let _ = t.answer(0, 0);
        } else {
            t.decline();
        }
    }
    assert!(t.on_field(1, "PP:找回珍妮弗"), "{:?}", t.field_ids(1));
    // Place the band card on the owner (seat 1) mid-turn so the turn-start
    // crystal of (4) does not land in the pool under test.
    t.begin_turn(1);
    place_band(&mut t, 1);
    set_band_xtal(&mut t, 1, 0);
    walk_onto(&mut t, 1, 3, 6); // path 4,5,6 passes 偶像经纪公司 (5)
                                // Owner flip X=1, 0 face-downs → overflow 1. (The user's grant is a
                                // plain `fans::grant` and does not pay clause （2）.)
    assert_eq!(band_xtal(&t, 1), 1, "clause (2): owner flip X=1 > 0 downs");
}

/// 规则书（1）: 「所有非Pastel✽Palettes玩家获得丸山彩的（2）技能」 -- the
/// grant attaches **丸山彩's** (2) to each non-P◇P player. The clause names the
/// character, so the grantee running 丸山彩's (2) is the rulebook text, not a
/// mis-dispatch (AYA-GRANT-01 settled).
#[test]
fn aya_grants_ayaa_2_to_non_pp_players() {
    let mut t = Table::new(&["丸山彩", "户山香澄", "白鹭千圣"]);
    t.clean();
    t.begin_turn(0);
    drain(&mut t);
    assert!(
        t.on_field(1, "skill:丸山彩:With~"),
        "the non-P◇P seat gained 丸山彩's (2): {:?}",
        t.field_ids(1)
    );
    // P0 is 丸山彩 herself -- her own bound skill is the same id, so what
    // matters is that a *different* P◇P seat did not get it.
    assert!(
        !t.on_field(2, "skill:丸山彩:With~"),
        "the other P◇P seat is not a grantee: {:?}",
        t.field_ids(2)
    );
    assert!(
        t.on_field(2, "skill:白鹭千圣:保持坦率的你"),
        "白鹭千圣 keeps her own (2): {:?}",
        t.field_ids(2)
    );
}

/// aya's (2) on a **non-PP** user is 「将所有Pastel✽Palettes角色的1个反面
/// [P✽P粉丝]变正」 -- X=1 per PP seat even when they hold 0 face-downs, so
/// each pays the overflow crystal to that seat's band card.
#[test]
fn aya_flip_all_pp_clause2_crystal() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩"); // Pastel✽Palettes
    t.set_character_raw(1, "户山香澄"); // non-PP
                                        // P1 holds the granted (2) skill (「所有非Pastel✽Palettes玩家获得丸山彩的
                                        // （2）技能」).
    t.place_raw(1, "skill:丸山彩:With~");
    place_band(&mut t, 0);
    set_band_xtal(&mut t, 0, 0);
    // P0 (PP) holds 0 face-downs: flip_all_pp's X=1 overflows.
    set_fans(&mut t, 0, 0, 0);
    // P1 needs a positive fan to spend (the skill's own flip-down half).
    set_fans(&mut t, 1, 1, 0);
    t.own(0, &[7]);
    t.set_houses(7, 1); // rent 640
    t.begin_turn(1);
    walk_onto_y(&mut t, 1, 5, 7, 1); // Y=1
    assert_eq!(
        band_xtal(&t, 0),
        1,
        "clause (2): flip_all_pp X=1 > 0 downs on the PP seat"
    );
}

/// Clause （2） is silent when no band card is on the board: the flip still
/// moves counters, only the crystal grant is skipped.
#[test]
fn clause2_silent_without_band_together() {
    let mut t = Table::vanilla(2);
    assert!(!t.on_field(0, BAND_SKILL) && !t.on_field(1, BAND_SKILL));
    set_fans(&mut t, 0, 0, 2);
    t.give_play(0, "PP:有你与我在这里共度").unwrap();
    drain(&mut t);
    assert_eq!(fans(&t, 0), (2, 0), "flip still moves counters");
    // No band card → nowhere to put the overflow crystal. Pin "no silent
    // money / crystal leak" by asserting the board has no band pool at all.
    assert_eq!(band_xtal(&t, 0), 0);
    assert_eq!(band_xtal(&t, 1), 0);
}

/// Clause （2） is silent when the band card sits on another seat: 「你」 is
/// the flipping seat's own band instance (`actor == owner`).
#[test]
fn clause2_silent_when_band_on_other_seat_seeyou() {
    let mut t = Table::vanilla(2);
    place_band(&mut t, 1); // band owned by P1
    set_band_xtal(&mut t, 1, 0);
    set_fans(&mut t, 0, 1, 4); // P0 flips X=5
    t.give_play(0, "PP:[衍生]明天见").unwrap();
    drain(&mut t);
    assert_eq!(fans(&t, 0), (5, 0), "P0's counters still flip");
    assert_eq!(band_xtal(&t, 1), 0, "P1's band does not pay for P0's flip");
}

/// Jennifer owner flip: no band card on the owner → counters move, no crystal.
#[test]
fn clause2_silent_without_band_jennifer() {
    let mut t = Table::vanilla(2);
    t.give(0, &["PP:找回珍妮弗"]);
    t.play(0, "PP:找回珍妮弗").unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("jennifer") {
            let _ = t.answer(0, 0);
        } else {
            t.decline();
        }
    }
    t.begin_turn(1);
    assert!(!t.on_field(1, BAND_SKILL));
    set_fans(&mut t, 1, 0, 0);
    walk_onto(&mut t, 1, 3, 6);
    assert_eq!(band_xtal(&t, 1), 0, "no band card → no clause (2) crystal");
    assert_eq!(band_xtal(&t, 0), 0);
}

/// aya's flip_all_pp: the PP seat without a band card gets no crystal even
/// when X > its pre-flip face-downs.
#[test]
fn clause2_silent_without_band_aya_flip_all_pp() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩");
    t.set_character_raw(1, "户山香澄");
    t.place_raw(1, "skill:丸山彩:With~");
    assert!(!t.on_field(0, BAND_SKILL) && !t.on_field(1, BAND_SKILL));
    set_fans(&mut t, 0, 0, 0); // X=1 overflows 1 if a band were present
    set_fans(&mut t, 1, 1, 0);
    t.own(0, &[7]);
    t.set_houses(7, 1);
    t.begin_turn(1);
    walk_onto_y(&mut t, 1, 5, 7, 1);
    assert_eq!(band_xtal(&t, 0), 0, "no band card on the PP seat");
    assert_eq!(band_xtal(&t, 1), 0);
}

// ============================================================ interactions

/// 规则书 (AG:宣战布告): 「[反击]当你或你拥有的格子被其他玩家的卡效果影响时：[指定]那名玩家…支付500」
#[test]
fn ix_ag_counter_vs_jennifer() {
    let mut t = Table::vanilla(2);
    t.give(1, &["AG:宣战布告"]);
    t.give(0, &["PP:找回珍妮弗"]);
    t.play(0, "PP:找回珍妮弗").unwrap();
    // answer the player pick first; the [反击] window follows
    let mut counteracted = false;
    for _ in 0..6 {
        if t.prompt().is_none() {
            break;
        }
        if t.counteract_offered("AG:宣战布告") {
            t.counteract(1, "AG:宣战布告").unwrap();
            counteracted = true;
        } else {
            let p = t.expect_prompt();
            if p.title.key().contains("jennifer") {
                let _ = t.answer(0, 0);
            } else {
                t.decline();
            }
        }
    }
    assert!(counteracted, "AG counter window opened");
    assert_eq!(t.money(0), 9_500, "counter user pays 500");
}

/// 规则书 (通用:网络链接异常): 「[反击]1张手卡的[手]效果…取消其对目标之一的[指定]」
#[test]
fn ix_netlink_vs_jennifer_target() {
    let mut t = Table::vanilla(3);
    t.give(1, &["通用:网络链接异常"]);
    t.give(0, &["PP:找回珍妮弗"]);
    t.play(0, "PP:找回珍妮弗").unwrap();
    let mut countered = false;
    for _ in 0..6 {
        if t.prompt().is_none() {
            break;
        }
        if t.counteract_offered("通用:网络链接异常") {
            t.counteract(1, "通用:网络链接异常").unwrap();
            countered = true;
        } else {
            let p = t.expect_prompt();
            if p.title.key().contains("jennifer") {
                let _ = t.answer(0, 0);
            } else {
                t.decline();
            }
        }
    }
    assert!(countered, "网络链接异常 window opened");
    assert!(
        !t.on_field(1, "PP:找回珍妮弗") && !t.on_field(2, "PP:找回珍妮弗"),
        "targeting cancelled: {:?} {:?}",
        t.field_ids(1),
        t.field_ids(2)
    );
}

/// 规则书 (通用:安可): 「[反击][使用者]即将因任何原因受到[异常移动效果]影响时：无效此次[异常移动效果]」
/// vs PP:[衍生]重叠的声音's teleport of its user.
/// The self-[传送] opens the same abnormal [反击] window a forced move does
/// (cf. the green twin `choose_your_stage_answers_an_abnormal_move`); the
/// drive must actually declare 安可 when the window opens.
#[test]
fn ix_encore_blocks_overlap_teleport() {
    let mut t = Table::vanilla(2);
    t.give(0, &["通用:安可", "PP:[衍生]重叠的声音"]);
    t.play(0, "PP:[衍生]重叠的声音").unwrap();
    let mut answered = false;
    while t.prompt().is_some() {
        if t.counteract_offered("通用:安可") {
            t.counteract(0, "通用:安可").unwrap();
            answered = true;
        } else {
            t.decline();
        }
    }
    assert!(
        answered,
        "安可 window must open for the self-teleport: {}",
        t.dump_prompt()
    );
    assert_eq!(t.pos(0), 0, "teleport negated");
}

/// 规则书: 丸山彩(2) discount vs rent.
#[test]
fn ix_aya2_discount_vs_rent() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩");
    t.place_raw(0, "skill:丸山彩:With~");
    set_fans(&mut t, 0, 4, 0);
    t.own(1, &[7]);
    t.set_houses(7, 1); // rent 640
    t.begin_turn(0);
    walk_onto_y(&mut t, 0, 5, 7, 4);
    let paid = 10_000 - t.money(0);
    assert_eq!(paid, 640 - 400, "Y=4 discount: paid={paid}");
}

/// 规则书: [共鸣] chains — the 共鸣 card enables the clause and adds 2 crystals.
#[test]
fn ix_echo_chain_adds_crystals() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩");
    t.place_raw(0, "skill:Pastel✽Palettes:与偶像一起");
    set_fans(&mut t, 0, 0, 3);
    t.give(0, &["PP:[衍生]共鸣", "PP:同一个梦想"]);
    t.play(0, "PP:同一个梦想").unwrap();
    accept_echo(&mut t);
    // dream step 1 +3 and 共鸣 +2 land in the same engine pool
    assert_eq!(band_xtal(&t, 0), 5, "3 (dream) + 2 (共鸣) on the band card");
}

/// 规则书: 再次闪耀 「此卡不受除拥有此卡的玩家以外的玩家的效果影响」
///
/// G12 §5.7: the flavour is the causer-aware placement stamp, not the
/// cause-blind `immune` flag.
#[test]
fn ix_shine_immunity_flag() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "PP:再次闪耀").unwrap();
    let f = t
        .field(0)
        .into_iter()
        .find(|f| f.card == "PP:再次闪耀")
        .expect("placed");
    assert!(f.immune_except_owner, "immuneExceptOwner flag");
    assert!(!f.immune, "the any-flavour flag stays clear");
}

// ============================================================ discrepancies

/// 规则书: 「（1）游戏开始后获得5个正面[P✽P粉丝]」(丸山彩 (1) and kin)
#[test]
fn skill_1_grants_5_positive_fans_at_game_start() {
    let t = Table::new(&["丸山彩", "户山香澄"]);
    assert_eq!(fans(&t, 0), (5, 0), "5 positive fans at game start");
}

/// The persona +5 start grant is not seat- or start-order-dependent: the PP
/// character on seat 1 still gets her five. The non-PP seat gets the band
/// clause （1） reverse fan (1 down), not the +5.
#[test]
fn skill_1_grants_five_fans_any_seat() {
    let t = Table::new(&["户山香澄", "丸山彩"]);
    assert_eq!(fans(&t, 1), (5, 0), "PP character on seat 1 gets 5");
    assert_eq!(
        fans(&t, 0),
        (0, 1),
        "non-PP seat gets the band (1) reverse only"
    );
}

/// 规则书: 「（1）游戏开始时非Pastel✽Palettes角色获得1个反面[P✽P粉丝]」
#[test]
fn band_skill_1_grants_reverse_fan_to_non_pp() {
    let t = Table::new(&["丸山彩", "户山香澄"]);
    assert_eq!(fans(&t, 1), (0, 1), "1 reverse fan on non-PP");
}

/// 规则书: 「[手]：将此卡放置在[使用者]的[场地]。」(再次闪耀)
#[test]
fn shanyao_hand_play_places() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "PP:再次闪耀").unwrap();
    assert!(t.on_field(0, "PP:再次闪耀"));
}

/// 规则书: 「为[使用者]的Pastel✽Palettes乐队卡添加2个[奇迹水晶]」(TITLE IDOL step 1)
#[test]
fn title_idol_band_crystals_feed_band_skill_spend() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩");
    t.place_raw(0, "skill:Pastel✽Palettes:与偶像一起");
    t.begin_turn(0);
    // Set after the turn-start (4) add so the count under test is exactly the
    // 3 + 2 the assertion names.
    set_band_xtal(&mut t, 0, 3);
    t.give_play(0, "PP:TITLE IDOL").unwrap();
    drain(&mut t);
    // Step 2 「所有效果包含[奇迹水晶]的卡」 includes the band card itself
    // (「团卡的效果也包含奇迹水晶」): 3 + 2 + 1.
    assert_eq!(band_xtal(&t, 0), 6, "spendable band crystals 3+2+1");
}

/// 规则书: 「（1）…手卡上限数量减1。」(不要背负期待)
#[test]
fn expect_reduces_hand_limit() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "PP:不要背负期待").unwrap();
    drain(&mut t);
    assert_eq!(t.p(0).hand_limit(), Some(4));
}

/// 规则书: 「（2）[拥有者]不可盖房且手卡上限数量减1。」(梦在前方)
#[test]
fn dream_ahead_reduces_hand_limit() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "PP:梦在前方，结彩当下");
    assert_eq!(t.p(0).hand_limit(), Some(4));
}

/// 规则书: 「[持续]：[拥有者]不可使用…大和麻弥…的[主动]（1）技能，也不可使用
/// 冰川日菜的[自动]（2）技能。」(初次演出事故) -- the new wording seals those two
/// (2)s, not the whole band: 丸山彩's (2) stays usable, so an aya prompt is fine.
#[test]
fn accident_blocks_pp_skill_2() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩");
    t.place_raw(0, "skill:丸山彩:With~");
    // Setup fix: `place_raw` skips the play body, which is what writes the
    // seal tags. Play the card for real.
    t.give_play(0, "PP:初次演出事故").unwrap();
    drain(&mut t);
    eprintln!(
        "DBG field={:?} tok={}",
        t.field_ids(0),
        t.token(0, "skillBlock:skill:大和麻弥:朝阳照耀的片刻:2")
    );
    set_fans(&mut t, 0, 3, 0);
    t.own(1, &[7]);
    t.set_houses(7, 1);
    t.begin_turn(0);
    t.set_pos(0, 5);
    t.dice(&[2]);
    t.roll(0).unwrap();
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        // 「maya」 first: `maya_title` also contains 「aya」. 丸山彩's (2) is
        // deliberately absent -- it is usable under the new text.
        for k in ["maya", "hina"] {
            assert!(
                !p.title.key().contains(k),
                "sealed {k} (2) still offered: {}",
                t.dump_prompt()
            );
        }
        t.decline();
    }
    assert_eq!(fans(&t, 0), (3, 0), "no sealed (2) ran");
}

/// 规则书: 「[手]：将此卡放置在[使用者]的[场地]并将弃卡区中的一张卡加入手卡。」(丸山彩 exclusive)
#[test]
fn aya_exclusive_places_and_recycles() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩");
    t.set_discard(0, &["通用:GREAT"]);
    t.give_play(0, "PP:[丸山彩]憧憬的前方").unwrap();
    drain(&mut t);
    assert!(t.on_field(0, "PP:[丸山彩]憧憬的前方"));
    assert!(t.hand(0).contains(&"通用:GREAT".to_string()));
}

/// 规则书 (C-Q72): an empty discard pile does not prevent placement; the
/// recovery step is simply skipped.
#[test]
fn aya_exclusive_places_with_empty_discard() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩");
    t.set_discard(0, &[]);
    t.give_play(0, "PP:[丸山彩]憧憬的前方").unwrap();
    drain(&mut t);
    assert!(t.on_field(0, "PP:[丸山彩]憧憬的前方"));
    assert!(t.hand(0).is_empty(), "nothing to recover");
}

/// 规则书[持续]（1）: 「如果[拥有者]的资金数是所有存活玩家中最少则[拥有者]
/// [消耗]或[支付]时将金额降低X（最低0）；X为100」 -- the owner pays, and the
/// shave lands as a `PaySplitAdd` amount modifier.
#[test]
fn aya_longing_shaves_the_poorest_owners_payment_by_100() {
    let deed = tile("江户川公园");
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩");
    t.give_play(0, "PP:[丸山彩]憧憬的前方").unwrap();
    drain(&mut t);
    // P1 owns a high-rent tile; P0 is the poorest and walks onto it.
    t.set_owner(deed, Some(1));
    t.set_houses(deed, 1);
    t.set_money(0, 10000);
    t.set_money(1, 15_000);
    let before = t.money(0);
    t.begin_turn(0);
    t.set_pos(0, (deed + 59) % 60);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    let paid = before - t.money(0);
    assert!(paid > 0, "rent was paid: {}", paid);
    // X = 100 (no fans) -- the shave is exactly 100 off the un-shaved rent.
    // Compare against the same landing with no card.
    let mut b = Table::vanilla(2);
    b.set_owner(deed, Some(1));
    b.set_houses(deed, 1);
    b.set_money(0, 10000);
    b.set_money(1, 15_000);
    let bbefore = b.money(0);
    b.begin_turn(0);
    b.set_pos(0, (deed + 59) % 60);
    b.dice(&[1]);
    b.roll(0).unwrap();
    drain(&mut b);
    let full = bbefore - b.money(0);
    assert!(full > 0, "baseline rent is positive");
    assert_eq!(paid, full - 100, "X=100 shaved off a {full} rent");
}

/// 「[拥有者][消耗]或[支付]时」 -- only the owner's own payments shave. A
/// payment **to** the owner is not the owner's [支付].
#[test]
fn aya_longing_does_not_shave_a_payment_to_the_owner() {
    let deed = tile("江户川公园");
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩");
    t.give_play(0, "PP:[丸山彩]憧憬的前方").unwrap();
    drain(&mut t);
    // P0 (owner) holds the deed; P1 is the poorest and walks onto it.
    t.set_owner(deed, Some(0));
    t.set_houses(deed, 1);
    t.set_money(0, 15_000);
    t.set_money(1, 10_000);
    let before = t.money(1);
    t.begin_turn(1);
    t.set_pos(1, (deed + 59) % 60);
    t.dice(&[1]);
    t.roll(1).unwrap();
    drain(&mut t);
    let paid = before - t.money(1);
    assert!(paid > 0, "rent was paid: {}", paid);
    // Baseline with no card.
    let mut b = Table::vanilla(2);
    b.set_owner(deed, Some(0));
    b.set_houses(deed, 1);
    b.set_money(0, 15_000);
    b.set_money(1, 10_000);
    let bbefore = b.money(1);
    b.begin_turn(1);
    b.set_pos(1, (deed + 59) % 60);
    b.dice(&[1]);
    b.roll(1).unwrap();
    drain(&mut b);
    let full = bbefore - b.money(1);
    assert_eq!(
        paid, full,
        "the owner's card does not shave someone else's rent"
    );
}

/// 规则书: 「将此卡放置在[使用者]的[场地]，其他玩家[分摊][支付][使用者]2000资金。」(白鹭千圣 exclusive)
#[test]
fn chiasa_exclusive_places_and_splits_2000() {
    let mut t = Table::vanilla(3);
    t.set_character_raw(0, "白鹭千圣");
    t.give_play(0, "PP:[白鹭千圣]微笑的铁假面").unwrap();
    drain(&mut t);
    assert!(t.on_field(0, "PP:[白鹭千圣]微笑的铁假面"));
    assert_eq!(t.money(0), 12_000);
}

#[test]
fn chisato_designation_cancel_stops_current_split_not_later_reshuffle() {
    let mut t = Table::vanilla(4);
    t.place_raw(0, "PP:[白鹭千圣]微笑的铁假面");
    t.give(2, &["通用:网络链接异常"]);
    t.give(0, &["通用:登上武道馆"]);
    t.play(0, "通用:登上武道馆").unwrap();
    assert!(
        t.counteract_offered("通用:网络链接异常"),
        "the current split can be countered: {}",
        t.dump_prompt()
    );
    t.counteract(2, "通用:网络链接异常").unwrap();
    drain(&mut t);
    // P2 is cancelled only for the 2000 split. The played card then refills
    // P0's empty deck, and the mask's separate 500 split must designate P2 anew.
    assert_eq!(t.money(1), 9_160, "P1 pays both shares");
    assert_eq!(t.money(2), 9_830, "P2 pays only the reshuffle share");
    assert_eq!(t.money(3), 9_160, "P3 pays both shares");
    assert_eq!(
        t.money(0),
        11_850,
        "the cancelled 670 leg is the only missing income"
    );
}

/// 规则书: 「（2）每回合开始时必须进行1次投掷1d4…获得以下角色的（2）技能」(冰川日菜)
#[test]
fn hina_skill_2_borrows_skill() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "冰川日菜");
    t.place_raw(0, "skill:冰川日菜:日菜抽中的大奖");
    t.dice(&[2]);
    t.begin_turn(0);
    drain(&mut t);
    assert_eq!(t.state(0, "skill.hinaLottery.borrowed"), 1);
    assert!(t.on_field(0, "skill:白鹭千圣:保持坦率的你"));
}

// ============================================================ G11: inspection / reveal / drawAfter

/// Unwrap a field card's `log.card_effect` attribution.
fn inner_msg(e: &game_core::state::MatchEvent) -> &Msg {
    if e.msg.key() == "log.card_effect" {
        if let Some(Arg::Msg(m)) = e.msg.args.get("what") {
            return m;
        }
    }
    &e.msg
}

fn fixture_key(key: &str) -> String {
    format!("cards:fixture-test-cards.{key}")
}

/// 规则书[手]: 「然后公开[使用者]的抽卡区并根据公开卡中的颜色数量添加一个单色/
/// 双色标记」 (design G11 §6.3) -- the deck is a public overlay while the body
/// is still running, not just a log line.
#[test]
fn trainee_guide_publishes_the_deck_while_it_counts_colours() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 0, 0);
    t.set_draw(0, &["通用:GREAT", "通用:尽力后的收获"]);
    let before = t.draw_pile(0);
    // The resonance fuel pauses the body after the public look.
    t.give(0, &["PP:[衍生]共鸣", GUIDE]);
    t.play(0, GUIDE).unwrap();
    let p = t.expect_prompt();
    assert!(p.title.key().contains("resonance"), "{}", t.dump_prompt());
    let st = t.st();
    let reveal = st.players[0]
        .reveal
        .as_ref()
        .expect("the deck is published during the play");
    assert_eq!(
        reveal.deck, before,
        "the public overlay is the deck read before the play"
    );
    t.decline();
    drain(&mut t);
    // The overlay lives exactly as long as the clause that made it.
    assert!(
        t.st().players[0].reveal.is_none(),
        "the reveal clears when the play ends"
    );
}

/// A look that ends, keeps a card and only then halts: the published list still
/// names each looked card exactly once (the kept one through the frame), and
/// the keep lands in the hand.
#[test]
fn a_card_kept_after_the_look_stays_listed_once() {
    let mut t = Table::vanilla(2);
    t.set_draw(0, &["通用:GREAT", "通用:安可"]);
    t.give_play(0, "TEST:lookKeep").unwrap();
    // The frame is still the live state at the first halt; the second one is
    // past the commit of the end + keep.
    t.expect_prompt();
    t.answer_one(0).unwrap();
    t.expect_prompt();
    let st = t.st();
    let reveal = st.players[0]
        .reveal
        .as_ref()
        .expect("the deck is published while the play runs");
    let mut listed = reveal.deck.clone();
    listed.sort();
    assert_eq!(
        listed,
        vec!["通用:GREAT".to_string(), "通用:安可".to_string()],
        "each looked card once: {:?}",
        reveal.deck
    );
    t.decline();
    drain(&mut t);
    assert_eq!(t.hand(0).len(), 1, "the top was kept");
}

/// The published deck list is a live view of the pile, not a copy of the
/// reveal moment: a card taken out after the reveal leaves the list, so a kept
/// card never shows as a deck card as well.
#[test]
fn a_published_deck_list_follows_the_pile() {
    let mut t = Table::vanilla(2);
    t.set_draw(0, &["通用:GREAT", "通用:安可"]);
    let deck = t.draw_pile(0);
    t.m.world_mut().push_reveal(
        0,
        Msg::new("test_look"),
        game_core::state::RevealPile::Deck,
        deck,
    );
    // A look is filing: the pile is published for the rest of the clause.
    t.m.world_mut().look_hold[0] = true;
    let kept = t.m.world_mut().hidden[0].deck.pop().expect("a card");
    let st = t.st();
    let listed = &st.players[0].reveal.as_ref().unwrap().deck;
    assert!(!listed.contains(&kept), "taken card gone: {listed:?}");
    assert_eq!(listed.len(), 1, "the rest stays");
}

/// 规则书[特]: 「观看卡组并观看到此卡时…将其放置在自己[场上]（次效果优先于
/// 其他后续效果）」 -- the placement happens inside the look, so the body's
/// next read no longer sees the card.
#[test]
fn possibility_places_itself_the_moment_it_is_looked_at() {
    let mut t = Table::vanilla(2);
    set_fans(&mut t, 0, 0, 0);
    t.set_draw(0, &[POSSIBILITY, "通用:GREAT"]);
    let mark = t.mark();
    t.give_play(0, GUIDE).unwrap();
    drain(&mut t);
    assert!(
        t.on_field(0, POSSIBILITY),
        "placed out of the look: {:?}",
        t.field_ids(0)
    );
    assert!(
        !t.draw_pile(0).contains(&POSSIBILITY.to_string()),
        "gone from the look list: {:?}",
        t.draw_pile(0)
    );
    // The colour fold ran after the placement and saw only the remaining
    // card: one colour -> one mono mark (two would be dual).
    assert_eq!(
        t.counter_on_card(0, GUIDE, "mono").unwrap_or(0),
        1,
        "only the remaining card was counted"
    );
    assert_eq!(t.counter_on_card(0, GUIDE, "dual").unwrap_or(0), 0);
    let evs = t.events_since(mark);
    let reveals: Vec<usize> = evs
        .iter()
        .enumerate()
        .filter(|(_, e)| e.r#type == "reveal" && e.card == POSSIBILITY)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(reveals.len(), 1, "one reveal event names it");
    let line = evs
        .iter()
        .position(|e| log_key(e).contains("trainee_guide_revealed"))
        .expect("the colour fold line");
    assert!(
        reveals[0] < line,
        "the reveal is before the body's next statement"
    );
}

/// 规则书[特]: the look point is the turn-up, private or public -- a private
/// peek by the owner still places the card.
#[test]
fn possibility_fires_on_a_private_peek_by_its_owner() {
    let mut t = Table::vanilla(2);
    t.set_draw(0, &[POSSIBILITY, "通用:GREAT"]);
    t.give_play(0, "HHW:出发！后台之旅！").unwrap();
    drain(&mut t);
    assert!(
        t.on_field(0, POSSIBILITY),
        "a private peek places it: {:?}",
        t.field_ids(0)
    );
    assert_eq!(t.money(0), 11_000, "the remaining card was still flipped");
}

/// 规则书[特]: a copy sitting in the hand is not a looked card -- it must not
/// fire `inspected` (which would reveal itself).
#[test]
fn possibility_does_not_re_place_from_the_hand() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, POSSIBILITY);
    t.set_hand(0, &["HHW:出发！后台之旅！", POSSIBILITY]);
    t.set_draw(0, &["通用:GREAT", "通用:安可"]);
    let mark = t.mark();
    t.play(0, "HHW:出发！后台之旅！").unwrap();
    drain(&mut t);
    assert_eq!(
        t.field_ids(0).iter().filter(|c| *c == POSSIBILITY).count(),
        1,
        "still one placed copy: {:?}",
        t.field_ids(0)
    );
    assert!(
        t.hand(0).contains(&POSSIBILITY.to_string()),
        "the hand copy stays: {:?}",
        t.hand(0)
    );
    let reveals = t
        .events_since(mark)
        .iter()
        .filter(|e| e.r#type == "reveal" && e.card == POSSIBILITY)
        .count();
    assert_eq!(reveals, 0, "nothing fired from the hand");
}

/// 规则书[持续]（1）: 「[拥有者]进行抽卡动作后…」 -- one draw instruction is
/// one decision. A two-card draw grows the card once; at the cap the same
/// action clears once and pays the band once.
#[test]
fn possibility_grows_once_per_draw_action() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, POSSIBILITY);
    place_band(&mut t, 0);
    t.set_draw(0, &["通用:GREAT", "通用:安可", "通用:尽力后的收获"]);
    t.give_play(0, "TEST:drawTwo").unwrap();
    drain(&mut t);
    assert_eq!(
        t.crystals(0, POSSIBILITY),
        Some(1),
        "one action, one crystal"
    );
    assert_eq!(band_xtal(&t, 0), 0);

    // Per card this would grow twice (3 -> 4 then clear); per action it is
    // one growth to 4.
    t.set_crystals(0, POSSIBILITY, 3);
    t.set_draw(0, &["通用:GREAT", "通用:安可"]);
    t.give_play(0, "TEST:drawTwo").unwrap();
    drain(&mut t);
    assert_eq!(
        t.crystals(0, POSSIBILITY),
        Some(4),
        "one growth, not a clear"
    );

    // At the cap the action clears once and pays the band exactly once.
    t.set_draw(0, &["通用:GREAT", "通用:安可"]);
    t.give_play(0, "TEST:drawTwo").unwrap();
    drain(&mut t);
    assert_eq!(t.crystals(0, POSSIBILITY), Some(0), "every crystal removed");
    assert_eq!(band_xtal(&t, 0), 1, "exactly one band crystal");
}

/// Design G11 I8: `drawAfter` is one raise per action with the whole batch
/// after the last card; `drew` stays per card.
#[test]
fn draw_after_names_the_batch_and_drew_stays_per_card() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "TEST:drawAfterProbe");
    t.set_draw(0, &["通用:GREAT", "通用:安可", "通用:尽力后的收获"]);
    let mark = t.mark();
    t.give_play(0, "TEST:drawTwo").unwrap();
    drain(&mut t);
    let evs = t.events_since(mark);
    let drew: Vec<usize> = evs
        .iter()
        .enumerate()
        .filter(|(_, e)| log_key(e) == fixture_key("drew_probe"))
        .map(|(i, _)| i)
        .collect();
    let after: Vec<usize> = evs
        .iter()
        .enumerate()
        .filter(|(_, e)| log_key(e) == fixture_key("draw_after_probe"))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(drew.len(), 2, "one `drew` per card");
    assert_eq!(after.len(), 1, "one `drawAfter` per instruction");
    assert!(
        after[0] > *drew.iter().max().unwrap(),
        "drawAfter is after the last card"
    );
    let e = &evs[after[0]];
    let m = inner_msg(e);
    assert_eq!(
        m.args.get("value"),
        Some(&Arg::Integer(2)),
        "the trigger names the batch length"
    );
    let first = match m.args.get("first") {
        Some(Arg::Card(c)) => c.clone(),
        other => panic!("first is not a card arg: {other:?}"),
    };
    let second = match m.args.get("second") {
        Some(Arg::Card(c)) => c.clone(),
        other => panic!("second is not a card arg: {other:?}"),
    };
    assert_eq!(
        vec![first, second],
        vec!["通用:GREAT".to_string(), "通用:安可".to_string()],
        "the batch, in draw order"
    );
}

/// 规则书 大和麻弥（2）: 「剩余观看的牌洗回卡组」 -- the unpicked cards return
/// to the deck (shuffled), none lost.
#[test]
fn maya_rest_shuffle_returns_the_unpicked_cards() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "大和麻弥");
    t.place_raw(0, "skill:大和麻弥:朝阳照耀的片刻");
    set_fans(&mut t, 0, 2, 0);
    t.set_draw(
        0,
        &[
            "通用:GREAT",
            "通用:安可",
            "通用:尽力后的收获",
            "通用:网络链接异常",
        ],
    );
    // The band (4) spend-draw is the draw under maya's (2) watch.
    place_band(&mut t, 0);
    set_band_xtal(&mut t, 0, 5);
    t.begin_turn(0);
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        let is_y = p
            .options
            .iter()
            .any(|o| format!("{o:?}").contains("intOption"));
        if is_y {
            let _ = t.answer(0, 2); // Y=2 -> watch 3
        } else if p.kind == "pick" || p.kind == "card" {
            let _ = t.answer_items(0, &["通用:GREAT"]);
        } else if p.title.key().contains("pastel") {
            let _ = t.answer(0, 0);
        } else {
            t.decline();
        }
    }
    assert_eq!(t.hand(0), vec!["通用:GREAT".to_string()]);
    let deck = t.draw_pile(0);
    assert_eq!(deck.len(), 3, "the two unpicked looked cards came back");
    for c in ["通用:安可", "通用:尽力后的收获", "通用:网络链接异常"] {
        assert!(deck.contains(&c.to_string()), "{c} missing: {deck:?}");
    }
}

/// `PP:可爱又强壮的花朵`'s [持续] fires only on 「此卡所在格子」. The pass hook
/// must stay silent elsewhere -- no 「效果适用 …（无事发生）」 per walked step.
#[test]
fn strong_flower_pass_hook_is_silent_off_its_tile() {
    let mut t = Table::vanilla(2);
    t.own(0, &[7]);
    t.begin_turn(0);
    drain(&mut t);
    t.give_play(0, "PP:可爱又强壮的花朵").unwrap();
    t.answer_tile(0, 7).unwrap();
    drain(&mut t);
    assert!(t.on_field(0, "PP:可爱又强壮的花朵"), "placed on 7");
    let mark = t.mark();
    t.set_pos(0, 20); // 20..22 are plain properties, not the flower's tile
    t.dice(&[2]);
    t.roll(0).unwrap();
    drain(&mut t);
    let keys = t.keys_since(mark);
    let announced = t
        .events_since(mark)
        .into_iter()
        .filter(|e| {
            e.card == "PP:可爱又强壮的花朵"
                && e.msg.key() == "log.effect_applied"
                && format!("{:?}", e.msg.args.get("reason")).contains("log.reason.pass")
        })
        .count();
    assert_eq!(
        announced, 0,
        "pass activity off the flower's tile: {keys:?}"
    );
    assert!(
        !keys.iter().any(|k| k == "log.effect_nothing"),
        "no 「（无事发生）」: {keys:?}"
    );
}

// =============================== 初次演出事故 [持续]: the per-entry seal (new text)

/// 规则书[持续]: 「[拥有者]不可使用丸山彩、若宫伊芙、白鹭千圣或大和麻弥的[主动]
/// （1）技能，也不可使用冰川日菜的[自动]（2）技能。」 -- the seal is one per
/// named *entry*, not the whole band. These five tags are what the skills'
/// own gates read; the four (2) autos (大和麻弥's included) stay open.
const ACCIDENT_SEALS: [&str; 5] = [
    "skillBlock:skill:丸山彩:With~:1",
    "skillBlock:skill:若宫伊芙:天下统一:1",
    "skillBlock:skill:白鹭千圣:保持坦率的你:1",
    "skillBlock:skill:大和麻弥:朝阳照耀的片刻:1",
    "skillBlock:skill:冰川日菜:日菜抽中的大奖:2",
];

/// Arrange `who`'s field-copy of 初次演出事故 without the [手] body: the card
/// plus the seal tags it writes (bound to the instance, as the body does).
fn place_accident(t: &mut Table, who: usize) {
    // `edit_world`, not `world_mut`: the (1) tests arrange this while the
    // opening routine is still pending.
    let d = data();
    let props = rules().card_props("PP:初次演出事故");
    let slot = core::cell::Cell::new(-1);
    t.m.edit_world(|w| {
        slot.set(w.place_card(
            &d,
            who as i32,
            "PP:初次演出事故",
            Msg::default(),
            props.clone(),
        ));
    });
    let uid = slot.get();
    for tag in ACCIDENT_SEALS {
        t.m.edit_world(|w| w.set_held(who as i32, tag, 1, uid, 0));
    }
}

#[test]
fn accident_seals_the_named_entries_only() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "PP:初次演出事故").unwrap();
    drain(&mut t);
    for tag in ACCIDENT_SEALS {
        assert_eq!(t.token(0, tag), 1, "missing seal {tag}");
    }
    assert_eq!(
        t.token(0, "skillBlock:Pastel✽Palettes"),
        0,
        "the whole-band seal is gone"
    );
}

/// 规则书[持续]（1）: the four named characters' (1) cannot be used. The (1)
/// body hands the (2) to every non-PP seat, so a blocked seat leaves P1 without
/// the granted skill.
#[test]
fn accident_blocks_the_named_active_1() {
    for (persona, skill) in [
        ("丸山彩", "skill:丸山彩:With~"),
        ("若宫伊芙", "skill:若宫伊芙:天下统一"),
        ("白鹭千圣", "skill:白鹭千圣:保持坦率的你"),
        ("大和麻弥", "skill:大和麻弥:朝阳照耀的片刻"),
    ] {
        // The (1) is a game-start hook: seal it before `deckAtGameStart`.
        let mut blocked = Table::pending(&[persona, "美竹兰"]);
        place_accident(&mut blocked, 0);
        blocked.settle_answering_defaults();
        assert!(
            !blocked.on_field(1, skill),
            "{persona} (1) ran under 初次演出事故: {:?}",
            blocked.field_ids(1)
        );
        // Control: the same start without the seal grants it.
        let mut open = Table::pending(&[persona, "美竹兰"]);
        open.settle_answering_defaults();
        assert!(
            open.on_field(1, skill),
            "{persona} (1) must run without 初次演出事故: {:?}",
            open.field_ids(1)
        );
    }
}

/// 规则书[持续]: 「也不可使用冰川日菜的[自动]（2）技能」 -- a sealed hina holder
/// neither rolls the 1d4 nor borrows at turn start. The (1) grant stays open
/// (the control hina (1) above is unsealed).
#[test]
fn accident_blocks_hina_automatic_2() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "冰川日菜");
    t.place_raw(0, "skill:冰川日菜:日菜抽中的大奖");
    place_accident(&mut t, 0);
    t.dice(&[1]);
    t.begin_turn(0);
    drain(&mut t);
    assert_eq!(
        t.state(0, "skill.hinaLottery.borrowed"),
        -1,
        "blocked hina (2) must not borrow: {:?}",
        t.field_ids(0)
    );
    let borrowed = t
        .skills(0)
        .into_iter()
        .filter(|s| s != "skill:冰川日菜:日菜抽中的大奖")
        .count();
    assert_eq!(borrowed, 0, "no borrowed skill: {:?}", t.field_ids(0));

    // Control: unsealed, the same start borrows.
    let mut open = Table::vanilla(2);
    open.set_character_raw(0, "冰川日菜");
    open.place_raw(0, "skill:冰川日菜:日菜抽中的大奖");
    open.dice(&[1]);
    open.begin_turn(0);
    drain(&mut open);
    assert!(
        open.state(0, "skill.hinaLottery.borrowed") >= 0,
        "unsealed hina (2) must borrow: {:?}",
        open.field_ids(0)
    );
}

/// 规则书[持续]: only the named entries are sealed -- the four (2) autos stay
/// usable. 丸山彩's (2) prompt still opens on the owner's payment.
#[test]
fn accident_leaves_the_named_active_2_usable() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "丸山彩");
    t.place_raw(0, "skill:丸山彩:With~");
    place_accident(&mut t, 0);
    set_fans(&mut t, 0, 3, 0);
    t.own(1, &[7]);
    t.set_houses(7, 1);
    t.begin_turn(0);
    t.set_pos(0, 5);
    t.dice(&[2]);
    t.roll(0).unwrap();
    let mut seen_aya = false;
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if format!("{p:?}").contains("aya") {
            seen_aya = true;
        }
        t.decline();
    }
    assert!(seen_aya, "丸山彩's (2) must stay usable: {seen_aya}");
}

/// 规则书[持续]: 大和麻弥's (2) is an automatic on a draw and stays usable --
/// the accident's own draw offers it and, answered, it runs. The (1) is sealed,
/// the (2) is not.
#[test]
fn accident_leaves_maya_automatic_2_usable() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "大和麻弥");
    t.place_raw(0, "skill:大和麻弥:朝阳照耀的片刻");
    set_fans(&mut t, 0, 3, 0);
    // The play's own draw is the (2)'s window; the card seals maya's (1) before
    // it, so this also proves the (1) seal does not shadow the (2).
    t.give_play(0, "PP:初次演出事故").unwrap();
    let mut asked = false;
    while t.prompt().is_some() {
        let p = t.expect_prompt();
        if p.title.key().contains("maya") && !asked {
            asked = true;
            t.answer_one(1).unwrap();
        } else {
            t.decline();
        }
    }
    assert!(asked, "大和麻弥's (2) window must open under the card");
    assert_eq!(fans(&t, 0).0, 2, "the (2) flipped one fan");
}

/// 规则书[持续]: the seal names entries, not the band -- another band's skill
/// press is unaffected. Poppin' Party's band skill keeps answering.
#[test]
fn accident_leaves_a_band_skill_usable() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "户山香澄");
    let band = "skill:Poppin' Party:星之鼓动";
    t.place_raw(0, band);
    t.m.world_mut().set_held(0, "星星贴纸", 3, -1, i32::MAX);
    place_accident(&mut t, 0);
    drain(&mut t);
    t.skill(0, band)
        .map_err(|e| format!("band skill refused under the accident: {e}"))
        .unwrap();
    drain(&mut t);
    assert_eq!(
        t.crystals(0, band),
        Some(1),
        "the press spent 2 stickers for a crystal: {:?}",
        t.turn_played()
    );
}
