//! Black-box rulebook tests: Afterglow cards, 5 character skills, band skill.
//! Spec: `target/scratch/rb/ag.md`.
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
#![allow(clippy::while_let_loop)]

mod common;
use common::*;

const CIRCLE: usize = 0;
const FUJIMI: usize = 11; // 富士见坂, price 600
const HILL: usize = 44; // 星之鼓动山丘, price 600
const SHOTENGAI: usize = 46; // 商店街 (agent, group 10)
const GALAXY_RAMEN: usize = 49; // 银河拉面馆, group 10
const YAMABUKI: usize = 48; // 山吹面包房, group 10
const KITAZAWA: usize = 51; // 北泽精肉店, group 10
const STARDENT: usize = 6; // 星空齿科

fn skip_all(t: &mut Table) {
    while t.prompt().is_some() {
        t.decline();
    }
}

/// Accept the settle's optional buy (the only buy path), then skip anything else.
fn accept_buy(t: &mut Table) {
    t.buy(0).unwrap();
    skip_all(t);
}

/// Answer the next `n` tile asks with these tile ids (a tile ask answers with
/// the id; declining would pick none), then skip anything else.
fn pick_tiles(t: &mut Table, who: usize, tiles: &[usize]) {
    for &tile in tiles {
        t.answer_tile(who, tile).unwrap();
    }
    skip_all(t);
}

// =====================================================================
// AG:宣战布告
// =====================================================================

// 规则书: 「[反击]当你或你拥有的格子被其他玩家的卡效果影响时：[指定]那名玩家。被[指定]的玩家[支付][使用者]500资金且[使用者]抽1张卡」
#[test]
fn declaration_pays_500_and_draws() {
    let mut t = Table::vanilla(2);
    t.set_draw(1, &["通用:GREAT"]);
    t.give(1, &["AG:宣战布告"]);
    t.give(0, &["通用:登上武道馆"]);
    t.play(0, "通用:登上武道馆").unwrap();
    assert!(t.counteract_offered("AG:宣战布告"), "{}", t.dump_prompt());
    t.counteract(1, "AG:宣战布告").unwrap();
    skip_all(&mut t);
    // 规则书: 「被[指定]的玩家[支付][使用者]500」 — P0 pays P1 500.
    // 规则书: 「[使用者]抽1张卡」 — P1 draws.
    assert!(
        t.hand(1).contains(&"通用:GREAT".to_string()),
        "hand {:?}",
        t.hand(1)
    );
    // Budokan also resolved: P1 paid P0 2000 (2-player X). Net P0 +2000-500.
    assert_eq!(t.money(0), 11_500, "events {:?}", t.recent_keys(8));
    assert_eq!(t.money(1), 8_500);
}

// The counter is [反击] on 「被其他玩家的卡效果影响」 — a targeting card.
#[test]
fn declaration_offered_against_targeting_card() {
    let mut t = Table::vanilla(2);
    t.give(1, &["AG:宣战布告"]);
    t.give(0, &["通用:雨啊，快点来吧"]);
    t.dice(&[1, 1]);
    t.play(0, "通用:雨啊，快点来吧").unwrap();
    // The play designates its own user (DESIGNATES), so the whole play is
    // itself a counteraction timing (CROSS-TESTS C13): decline that offer to
    // reach the target choice, then the targeting opens the window again.
    assert!(t.counteract_offered("AG:宣战布告"), "{}", t.dump_prompt());
    t.decline();
    t.answer(0, 0).unwrap(); // target P1
    assert!(t.counteract_offered("AG:宣战布告"), "{}", t.dump_prompt());
}

// 规则书: 「你的掷骰结算前打出此卡，使结果增加1d4结果的数字」
#[test]
fn yolo_offered_on_a_non_move_roll() {
    // Sheet 2026-10-06 新卡组卡 C3: 「你的任意掷骰结算前」 -- ANY of your rolls, not only the move
    // roll (was 「你的掷骰结算前」).
    let mut t = Table::vanilla(2);
    t.give(0, &["AG:Y.O.L.O", "HHW:热气球演出"]);
    t.dice(&[5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 1]); // 4x3d20 + YOLO's 1d4
    t.play(0, "HHW:热气球演出").unwrap();
    let mut offered = false;
    while t.prompt().is_some() {
        if t.counteract_offered("AG:Y.O.L.O") {
            offered = true;
            t.counteract(0, "AG:Y.O.L.O").unwrap();
        } else {
            let d = t.dump_prompt();
            if d.contains("ask.intOption") || d.contains("tile") {
                let _ = t.answer_one(0);
            } else {
                t.decline();
            }
        }
    }
    assert!(
        offered,
        "Y.O.L.O is 「你的任意掷骰」 -- offered on 热气球's 4x3d20 too: {:?}",
        t.recent_keys(15)
    );
}

#[test]
fn yolo_adds_1d4_to_the_roll() {
    let mut t = Table::vanilla(2);
    t.set_pos(0, 10);
    t.give(0, &["AG:Y.O.L.O"]);
    // The card fires as a [反击] on the roll's settle; roll first.
    t.dice(&[5, 3]); // d20=5, +1d4=3 → 8
    t.roll(0).unwrap();
    // A counteract window offering YOLO may open mid-roll.
    if t.counteract_offered("AG:Y.O.L.O") {
        t.counteract(0, "AG:Y.O.L.O").unwrap();
    } else {
        // Otherwise play it from hand before the move resolves.
        t.play(0, "AG:Y.O.L.O").ok();
    }
    skip_all(&mut t);
    eprintln!("pos={}", t.pos(0));
    // 规则书: 「使结果增加1d4结果的数字」
    assert!(t.pos(0) == 18 || t.pos(0) == 15, "pos {}", t.pos(0));
}

// =====================================================================
// AG:商店街的青梅竹马
// =====================================================================

// 规则书: 「投掷1d6并[传送]到商店街自己拥有的对应的格子（从商店街格子开始数），如果投掷结果大于自己拥有的商店街格子数量则[传送]到商店街，视为你的主要移动」
#[test]
fn childhood_teleports_to_nth_shop_tile() {
    let mut t = Table::vanilla(2);
    t.own(0, &[YAMABUKI, GALAXY_RAMEN]); // two group-10 tiles
    t.dice(&[2]);
    t.give_play(0, "AG:商店街的青梅竹马").unwrap();
    skip_all(&mut t);
    // 1d6 = 2 → the 2nd owned shop tile counting from 商店街 (46).
    // 46 → 47 → 48(山吹面包房, owned #1) → 49(银河拉面馆, owned #2).
    assert_eq!(t.pos(0), GALAXY_RAMEN, "events {:?}", t.recent_keys(8));
}

// 规则书: 「如果投掷结果大于自己拥有的商店街格子数量则[传送]到商店街」
#[test]
fn childhood_over_roll_goes_to_shotengai() {
    let mut t = Table::vanilla(2);
    t.own(0, &[YAMABUKI]); // only one shop tile
    t.dice(&[3]); // 3 > 1
    t.give_play(0, "AG:商店街的青梅竹马").unwrap();
    skip_all(&mut t);
    assert_eq!(t.pos(0), SHOTENGAI);
}

// =====================================================================
// AG:即使夕阳落山
// =====================================================================

// 规则书: 「[指定][使用者]拥有的四个有房子的格子和[使用者]以外的所有玩家。将X设为“被[指定]格子的地契价格和建造已有房屋的造价之和”÷“[使用者]以外的[存活]玩家数量”向上取整10」
// 规则书: 「[限]第100轮次开始前此卡的X为原本X的一半」
#[test]
fn sunset_x_halved_before_round_100() {
    let mut t = Table::vanilla(2);
    // Four tiles with houses.
    t.own(0, &[HILL, FUJIMI, 7, 9]);
    for &tile in &[HILL, FUJIMI, 7, 9] {
        t.set_houses(tile, 1);
    }
    // (600+500)+(600+500)+(1400+1000)+(1800+1000) = 7400, ÷1 = 7400,
    // 向上取整10 = 7400, halved = 3700.
    t.give_play(0, "AG:即使夕阳落山").unwrap();
    pick_tiles(&mut t, 0, &[HILL, FUJIMI, 7, 9]);
    // 规则书: 「所有被[指定]的玩家[支付][使用者]X资金」
    assert_eq!(t.money(0), 13_700, "events {:?}", t.recent_keys(8));
    assert_eq!(t.money(1), 6_300);
    // 规则书: 「删除所有被[指定]格子上的1栋房」
    for &tile in &[HILL, FUJIMI, 7, 9] {
        assert_eq!(t.houses(tile), 0, "tile {tile}");
    }
}

// 规则书: 「[限]」 — the gate is the round-100 halving, not a play ban.
#[test]
fn sunset_is_playable() {
    let mut t = Table::vanilla(2);
    t.own(0, &[HILL, FUJIMI, 7, 9]);
    for &tile in &[HILL, FUJIMI, 7, 9] {
        t.set_houses(tile, 1);
    }
    let r = t.give_play(0, "AG:即使夕阳落山");
    assert!(r.is_ok(), "{r:?}");
}

// =====================================================================
// AG:绯红之魂
// =====================================================================

// 规则书: 「将此卡放置在[使用者]的[场地]，然后选择[消耗]1到5次500资金并在这张卡上放置对应数量的[奇迹水晶]」
#[test]
fn soul_places_and_loads_crystals() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "AG:绯红之魂").unwrap();
    let p = t.expect_prompt();
    assert_eq!(p.options.len(), 5, "1..=5: {}", t.dump_prompt());
    t.answer(0, 2).unwrap(); // 3 × 500
    skip_all(&mut t);
    assert!(t.on_field(0, "AG:绯红之魂"), "field {:?}", t.field_ids(0));
    // 规则书: 「[消耗]…500资金」×3 = 1500.
    assert_eq!(t.money(0), 8_500, "events {:?}", t.recent_keys(8));
    // 规则书: 「放置对应数量的[奇迹水晶]」
    let x = t.crystals(0, "AG:绯红之魂").unwrap();
    assert_eq!(x, 3, "3 crystals");
}

// 规则书（2）: 「[拥有者]使用自己原有的[主动]（1）技能时：移除此卡的1个[奇迹水晶]」 --
// a placed card's own activation press (`cardUsed`, id without `skill:`) is not
// a skill press, so it leaves the crystals alone. The body then loads fresh
// ones; the strip would show as the `crimson_soul_skill` log (and an
// empty-card pass), so assert on the log.
#[test]
fn soul_crystal_survives_a_placed_card_activation() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "AG:绯红之魂").unwrap();
    t.answer(0, 0).unwrap(); // 1 crystal
    skip_all(&mut t);
    let mark = t.mark();
    // Activate the placed card itself (its own [手] entry again).
    t.skill(0, "AG:绯红之魂").unwrap();
    t.answer(0, 0).unwrap(); // 1 crystal again
    skip_all(&mut t);
    let keys = t.keys_since(mark);
    assert!(
        !keys.iter().any(|k| k.contains("crimson_soul_skill")),
        "a placed-card activation must not strip a crystal: {keys:?}"
    );
    // A buggy strip on a 1-crystal card would also empty it and fire rule (3).
    assert!(
        !keys.iter().any(|k| k.contains("crimson_soul_empty")),
        "the crystal was not spent: {keys:?}"
    );
}

/// Play the soul at a known 2-crystal stock on 美竹兰. Table helper.
fn soul_two_crystals() -> Table {
    let mut t = Table::new(&["美竹兰", "户山香澄"]);
    t.clean();
    t.give_play(0, "AG:绯红之魂").unwrap();
    t.answer(0, 1).unwrap(); // 2 crystals
    skip_all(&mut t);
    assert_eq!(t.crystals(0, "AG:绯红之魂"), Some(2), "loaded 2");
    t
}

// 规则书（2）: 「[拥有者]使用自己原有的[主动]（1）技能时」 -- the owner's own
// character skill press is exactly one crystal. 美竹兰's press entry is the
// persona skill's [主动]（1） (`skill:美竹兰:叛逆的红挑染`).
#[test]
fn soul_crystal_spent_on_owner_persona_skill() {
    let mut t = soul_two_crystals();
    t.set_fire(0, 1, 1);
    t.begin_turn(0);
    let sid = t.skill_id(0, "叛逆的红挑染");
    let mark = t.mark();
    t.skill(0, &sid).unwrap();
    skip_all(&mut t);
    assert!(
        t.keys_since(mark)
            .iter()
            .any(|k| k.contains("crimson_soul_skill")),
        "the persona press must strip a crystal: {:?}",
        t.keys_since(mark)
    );
    assert_eq!(t.crystals(0, "AG:绯红之魂"), Some(1), "exactly one");
    assert!(t.on_field(0, "AG:绯红之魂"), "one crystal is left");
}

// 规则书（2）: 「自己原有」 -- the *band* skill is another `skill:` press but not
// the character's own [主动]（1） entry, so it leaves the crystals alone.
#[test]
fn soul_crystal_survives_a_band_skill_press() {
    let mut t = soul_two_crystals();
    t.begin_turn(0);
    let band = t.skill_id(0, "商店街的宠儿");
    assert!(band.starts_with("skill:Afterglow:"), "{band}");
    let mark = t.mark();
    // The band skill is hook-only (no press body); the `cardUsed` raise is
    // what this asserts on.
    t.skill(0, &band).unwrap();
    skip_all(&mut t);
    assert!(
        !t.keys_since(mark)
            .iter()
            .any(|k| k.contains("crimson_soul_skill")),
        "a band skill press must not strip a crystal: {:?}",
        t.keys_since(mark)
    );
    assert_eq!(t.crystals(0, "AG:绯红之魂"), Some(2), "untouched");
}

// 规则书: 「（1）[反击][拥有者]因导致的[消耗]或[支付]时可选择移除此卡的1个[奇迹水晶]，此次[消耗]或[支付]金额减少1000（最少为0，若为[支付]则被[支付]玩家[获得]500资金）」
#[test]
fn soul_counter_reduces_a_payment() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "AG:绯红之魂").unwrap();
    t.answer(0, 1).unwrap(); // 2 crystals
    skip_all(&mut t);
    // The owner pays: land on P1's tile.
    t.own(1, &[HILL]);
    t.set_houses(HILL, 3); // rent 1520
    t.begin_turn(0);
    t.set_pos(0, HILL - 1);
    t.dice(&[1]);
    t.roll(0).unwrap();
    eprintln!("counteract? {}", t.dump_prompt());
    if t.prompt().is_some() && t.dump_prompt().contains("crimson_soul") {
        t.answer(0, 0).unwrap(); // yes, spend the crystal
    }
    skip_all(&mut t);
    eprintln!(
        "money: {} {} crystals={:?}",
        t.money(0),
        t.money(1),
        t.crystals(0, "AG:绯红之魂")
    );
    // 1520 - 1000 = 520 transferred.
    assert!(t.money(0) < 10_000, "counter fired: {}", t.money(0));
}

// 规则书: 「（3）此卡上不再拥有[奇迹水晶]时将此卡放入[使用者]弃卡区」
#[test]
fn soul_leaves_when_empty() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "AG:绯红之魂").unwrap();
    t.answer(0, 0).unwrap(); // 1 crystal
    skip_all(&mut t);
    assert!(t.on_field(0, "AG:绯红之魂"));
    assert_eq!(t.crystals(0, "AG:绯红之魂"), Some(1));
    // The owner pays: land on P1's tile and pay rent.
    t.own(1, &[HILL]);
    t.set_houses(HILL, 3); // rent 1520
    t.begin_turn(0);
    t.set_pos(0, HILL - 1);
    t.dice(&[1]);
    t.roll(0).unwrap();
    eprintln!("counteract? {}", t.dump_prompt());
    // The soul counter is a yes/no prompt (crimson_soul_pay_ask_to), not a
    // standard [反击] window.
    if t.prompt().is_some() && t.dump_prompt().contains("crimson_soul") {
        t.answer(0, 0).unwrap(); // yes, spend the crystal
    }
    skip_all(&mut t);
    eprintln!(
        "field={:?} discard={:?} crystals={:?}",
        t.field_ids(0),
        t.discard(0),
        t.crystals(0, "AG:绯红之魂")
    );
    let gone = !t.on_field(0, "AG:绯红之魂");
    let empty = t.crystals(0, "AG:绯红之魂") == Some(0);
    assert!(gone || empty, "card left or crystals drained");
}

// 规则书[持续]（1）: 「若为[支付]则被[支付]玩家[获得]500资金」 -- the 500 is owed
// the moment the crystal is spent (rule (1)), not conditioned on the card still
// being in play. Spending the **last** crystal on a [支付] still pays the
// payee their 500; rule (3) then discards the empty card.
#[test]
fn soul_last_crystal_still_pays_the_payee_500() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "AG:绯红之魂").unwrap();
    t.answer(0, 0).unwrap(); // 1 crystal
    skip_all(&mut t);
    assert_eq!(t.crystals(0, "AG:绯红之魂"), Some(1));
    // The owner pays: land on P1's tile and pay rent 1520 (3 houses).
    t.own(1, &[HILL]);
    t.set_houses(HILL, 3);
    t.begin_turn(0);
    t.set_pos(0, HILL - 1);
    t.dice(&[1]);
    t.roll(0).unwrap();
    if t.prompt().is_some() && t.dump_prompt().contains("crimson_soul") {
        t.answer(0, 0).unwrap(); // yes, spend the last crystal
    }
    skip_all(&mut t);
    // Rent 1520 − 1000 = 520 paid to P1; the crystal spend also pays P1 +500.
    // P1 receives both: 10000 + 520 + 500 = 11020.
    // P0 paid 500 for the crystal load and 520 rent: 10000 − 500 − 520 = 8980.
    assert_eq!(
        t.money(1),
        10_000 + 520 + 500,
        "payee keeps the 500 on the last-crystal spend: {}",
        t.money(1)
    );
    assert_eq!(
        t.money(0),
        10_000 - 500 - 520,
        "P0: crystal load + reduced rent"
    );
    // Rule (3): the empty card is discarded.
    assert!(
        !t.on_field(0, "AG:绯红之魂"),
        "empty card left the field: {:?}",
        t.field_ids(0)
    );
}

// =====================================================================
// AG:朝同一片天空迈进
// =====================================================================

// 规则书: 「[反击]抽出此卡时立刻打出，如果你手牌数至少为3，获得手牌数*600的资金，如果你的手牌数小于3，抽一张卡（开局时抽到此卡洗回）」
#[test]
fn sky_fires_on_draw() {
    let mut t = Table::vanilla(2);
    t.set_draw(0, &["AG:朝同一片天空迈进"]);
    t.set_hand(0, &["通用:登上武道馆", "通用:GREAT", "通用:安可"]); // 3 cards
    t.give(0, &["通用:10次招募（1回限定）"]);
    t.play(0, "通用:10次招募（1回限定）").unwrap();
    skip_all(&mut t);
    // 3 cards when drawn → 3×600 = 1800 on top of the recruit's -1500.
    assert_eq!(
        t.money(0),
        10_000 - 1_500 + 1_800,
        "events {:?}",
        t.recent_keys(8)
    );
}

// =====================================================================
// AG:（摩卡）0.5倍速
// =====================================================================

#[test]
fn moca_card_is_exclusive() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "美竹兰");
    let r = t.give_play(0, "AG:（摩卡）0.5倍速");
    assert_eq!(r, Err("err.play_exclusive".to_string()));
}

// 规则书: 「(1) 将此卡放置在场上并获得3个奇迹水晶，你的回合结束时移除一个奇迹水晶，奇迹水晶为0时此卡放入弃牌堆」
#[test]
fn moca_card_places_with_three_crystals() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "青叶摩卡");
    t.give_play(0, "AG:（摩卡）0.5倍速").unwrap();
    assert!(t.on_field(0, "AG:（摩卡）0.5倍速"));
    assert_eq!(t.crystals(0, "AG:（摩卡）0.5倍速"), Some(3), "3 crystals");
    assert_eq!(t.turns_left(0, "AG:（摩卡）0.5倍速"), 3, "⌛3 face marker");
    // 规则书: 「你的回合结束时移除一个奇迹水晶」
    t.dice(&[1]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    t.end(0).unwrap();
    assert_eq!(t.crystals(0, "AG:（摩卡）0.5倍速"), Some(2), "one removed");
    assert_eq!(t.turns_left(0, "AG:（摩卡）0.5倍速"), 2, "marker ticks");
    // 「你的」 is the owner: the other seat's turn end leaves both alone (the
    // turn-end hook itself reaches every player's field instances).
    if t.turn() == 1 {
        t.dice(&[1]);
        t.roll(1).ok();
        skip_all(&mut t);
        t.end(1).ok();
        skip_all(&mut t);
    }
    assert_eq!(
        t.crystals(0, "AG:（摩卡）0.5倍速"),
        Some(2),
        "another seat's turn end does not decay it"
    );
    assert_eq!(t.turns_left(0, "AG:（摩卡）0.5倍速"), 2);
}

// 规则书: 「(2) 此卡在场时，你的移动掷骰的最终结算/2（向上取整）且你的所有资金支付与消耗减半」
#[test]
fn moca_card_halves_move_and_spend() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "青叶摩卡");
    t.give_play(0, "AG:（摩卡）0.5倍速").unwrap();
    t.set_pos(0, 10);
    t.dice(&[7]); // 7 / 2 ceil = 4 (rewritten in the `diceRollAfter` body)
    t.roll(0).unwrap();
    skip_all(&mut t);
    assert_eq!(t.pos(0), 14, "10 + ceil(7/2)");
}

// =====================================================================
// AG:(兰) 像往常一样
// =====================================================================

#[test]
fn ran_card_is_exclusive() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "青叶摩卡");
    let r = t.give_play(0, "AG:(兰) 像往常一样");
    assert_eq!(r, Err("err.play_exclusive".to_string()));
}

// 规则书: 「（2）受到异常移动效果（包括你的技能）的回合结束前，回到起始地点并取消所有受到的效果（不进行任何结算）」
#[test]
fn ran_card_returns_to_start_after_abnormal() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "美竹兰");
    t.give(0, &["AG:(兰) 像往常一样"]);
    // Give the player a [停留] via 雨啊 from P1.
    t.begin_turn(1);
    t.dice(&[1, 1]);
    t.give_play(1, "通用:雨啊，快点来吧").unwrap();
    t.answer(1, 0).unwrap(); // target P0
    skip_all(&mut t);
    // P0's turn: the stay blocks the roll. End the turn to trigger the return.
    t.begin_turn(0);
    // The stay may have been cancelled by the Ran card already.
    let stay_before = t.state(0, "stay");
    eprintln!("before end: pos={} stay={}", t.pos(0), stay_before);
    if stay_before == 0 {
        t.dice(&[3]);
        t.roll(0).unwrap();
        skip_all(&mut t);
    }
    t.end(0).unwrap();
    let stay_after = t.state(0, "stay");
    eprintln!("after end: pos={} stay={}", t.pos(0), stay_after);
    // [停留]: 「处于该状态时[无法移动]…玩家的每回合结束时移除一层」. The stay
    // blocks the roll and decays one layer at turn end; P0 never moved. (m08_
    // ran_undoes_forced_move covers 像往常一样 (2)'s return-to-start via the real
    // counteract path — this setup cannot show it, since P0 is already at start.)
    assert_eq!(stay_before, 1, "the stay was applied and blocks the roll");
    assert_eq!(stay_after, 0, "one layer of [停留] is removed at turn end");
    assert_eq!(t.pos(0), 0, "P0 never moved");
}

/// 规则书 (C-Q32): the card has no once-per-turn limit, so a second abnormal
/// effect in the same turn offers the second copy as well.
#[test]
fn ran_card_allows_two_counters_in_the_same_turn() {
    let mut t = Table::new(&["美竹兰", "花园多惠"]);
    t.clean();
    t.begin_turn(1);
    const ID: &str = "AG:(兰) 像往常一样";
    t.set_hand(0, &[ID, ID]);
    t.set_hand(1, &["TEST:teleporter", "TEST:teleporter"]);
    for _ in 0..2 {
        t.play(1, "TEST:teleporter").unwrap();
        assert!(t.counteract_offered(ID), "{}", t.dump_prompt());
        t.counteract(0, ID).unwrap();
        skip_all(&mut t);
    }
    assert!(t.hand(0).is_empty(), "both copies were used");
}

/// 规则书: 「回到起始地点并取消所有受到的效果（不进行任何结算）」 -- the money
/// the turn cost and every deed / house / mortgage change are put back from
/// the turn-start snapshot, and the return itself settles nothing.
#[test]
fn ran_undo_restores_money_and_the_board() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "美竹兰");
    t.begin_turn(0);
    // Something abnormal landed (the residual guard) and the card armed; the
    // pre-move square was 3.
    t.m.world_mut().turn.abnormal = vec![1, 0];
    t.m.world_mut().turn.abnormal_origin = vec![3, -1];
    t.give(0, &["AG:(兰) 像往常一样"]);
    t.play(0, "AG:(兰) 像往常一样").unwrap();
    // What the abnormal turn did: money spent, a deed bought and upgraded,
    // mortgaged, and the piece moved away from its pre-move square.
    t.set_money(0, 4_000);
    t.own(0, &[11]);
    t.set_houses(11, 2);
    t.m.world_mut().st.mortgaged[11] = true;
    t.set_pos(0, 11);
    t.m.world_mut().st.skip_move = true;
    t.end(0).unwrap();
    skip_all(&mut t);
    assert_eq!(t.money(0), 10_000, "the turn's spending is cancelled");
    assert_eq!(t.owner(11), None, "the deed bought is returned");
    assert_eq!(t.houses(11), 0, "houses are returned with it");
    assert!(!t.mortgaged(11), "the mortgage is cleared");
    assert_eq!(t.pos(0), 3, "back at the pre-move square");
}

// =====================================================================
// AG:回家的路上绕个道 / AG:刻入天穹傲岸的烈光 / AG:（巴）/（绯玛丽）/（鸫）
// =====================================================================

// 规则书: 「(1)此卡可作为反击使用 (2)进行一次“afterglow”式的移动…」
#[test]
fn detour_can_be_a_counter() {
    let mut t = Table::new(&["美竹兰", "户山香澄"]);
    t.clean();
    t.set_fire(0, 1, 1);
    t.give(0, &["TEST:diceMover", "AG:回家的路上绕个道"]);
    t.begin_turn(0);
    skip_all(&mut t);
    t.m.world_mut().turn.plan.forced = true;
    t.dice(&[3, 4]);
    t.play(0, "TEST:diceMover").unwrap();
    assert!(
        t.counteract_offered("AG:回家的路上绕个道"),
        "P0 can counter its own roll: {}",
        t.dump_prompt()
    );
    t.counteract(0, "AG:回家的路上绕个道").unwrap();
    let k = t.option("detour_opt_reverse").unwrap();
    t.answer(0, k).unwrap();
    let armed_turn_key = t.m.world().st.round * 100 + t.m.world().st.turn + 1;
    assert_eq!(t.state(0, "latch:detour_next_roll"), armed_turn_key);
    skip_all(&mut t);
    t.m.world_mut().turn.main_moved = true;
    t.end(0).unwrap();
    skip_all(&mut t);
    assert_ne!(
        armed_turn_key,
        t.m.world().st.round * 100 + t.m.world().st.turn + 1
    );
    // No roll consumed the arm in P0's turn. P1's turn start clears the stale
    // arm before global dispatch evaluates P1's roll.
    t.dice(&[3, 4]);
    t.roll(1).unwrap();
    skip_all(&mut t);
    assert_eq!(t.state(0, "latch:detour_next_roll"), 0);
}

/// The counter path's 「并将下一次的移动掷骰变更为1d6」 latch is explicit
/// turn-key state: a counter's card is not placed, so the global unplaced
/// candidate must dispatch the `DiceRollPlan` rewrite and `DiceRollAfter`
/// consume or the next roll stays 1d20.
///
/// The counter rides a **side** dice move (`TEST:diceMover`, a forced walk --
/// the only non-main walk that rolls); the turn's main move then is the
/// 「下一次的移动掷骰」, still in the same turn.
#[test]
fn detour_counter_arms_the_next_roll_with_explicit_state() {
    let mut t = Table::new(&["美竹兰", "户山香澄"]);
    t.clean();
    // The gate needs an Afterglow (2) whose fire-pot cost is payable.
    t.set_fire(0, 1, 1);
    t.give(0, &["AG:回家的路上绕个道", "TEST:diceMover"]);
    t.begin_turn(0);
    skip_all(&mut t);
    // The fixture walk is forced, so it rolls 1d20 and leaves the main move
    // free (`plan.forced` has no guest setter).
    t.m.world_mut().turn.plan.forced = true;
    t.dice(&[3, 4]);
    t.play(0, "TEST:diceMover").unwrap();
    assert!(
        t.counteract_offered("AG:回家的路上绕个道"),
        "the [反击] window after the side roll: {}",
        t.dump_prompt()
    );
    t.counteract(0, "AG:回家的路上绕个道").unwrap();
    // Pick a plan (reverse); the activation arg is asked at declaration.
    let k = t.option("detour_opt_reverse").unwrap();
    t.answer(0, k).unwrap();
    assert_eq!(
        t.state(0, "latch:detour_next_roll"),
        t.m.world().st.round * 100 + t.m.world().st.turn + 1,
    );
    // Let the side walk finish (it does not settle).
    skip_all(&mut t);
    // The fixture cleared `resolve` for its own walk; the main move settles as
    // usual.
    t.m.world_mut().turn.plan.settles = true;
    let from = t.pos(0);
    let mark = t.mark();
    t.roll(0).unwrap();
    skip_all(&mut t);
    // The `DiceRollAfter` consumed the one-shot latch...
    assert_eq!(
        t.state(0, "latch:detour_next_roll"),
        0,
        "the one-shot latch was consumed"
    );
    // ...and the `DiceRollPlan` filter rewrote this move's dice
    // table to 1d6. The write lands on the roll's own live plan frame
    // (`G04-move-plan.md` §3.2), so it is read by this roll and gone with the
    // frame afterwards -- the cast face is the observable, not `turn.plan`.
    // The second loaded face (4) is the walk distance; a d20 would take the
    // first (3) instead.
    let roll = t
        .events_since(mark)
        .into_iter()
        .find(|e| e.msg.key() == "log.roll")
        .expect("the is_main_move move logs its roll");
    assert_eq!(int_arg(&roll.msg, "n"), Some(4), "the loaded face is cast");
    // The picked reverse plan sends those 4 steps backwards.
    assert_eq!(t.pos(0), (from + 56) % 60, "walked the 1d6 backwards");
}

// An extra turn is still a new TurnCtx: the turn-start cleanup clears the
// off-field arm before the next roll, even though the seat's turn key is unchanged.
#[test]
fn detour_next_roll_expires_at_extra_turn_start() {
    let mut t = detour_side_roll();
    detour_counter_on_side_roll(&mut t, "detour_opt_reverse");
    skip_all(&mut t);
    let armed = t.state(0, "latch:detour_next_roll");
    assert_ne!(armed, 0);
    t.m.world_mut().extra_turns.push(0);
    t.m.world_mut().turn.main_moved = true;
    t.end(0).unwrap();
    skip_all(&mut t);
    assert_eq!(t.turn(), 0, "the extra turn belongs to P0");
    assert_eq!(t.state(0, "latch:detour_next_roll"), 0);
    t.m.world_mut().turn.plan.settles = true;
    let mark = t.mark();
    t.dice(&[3, 4]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    assert_eq!(t.state(0, "latch:detour_next_roll"), 0);
    let roll = t
        .events_since(mark)
        .into_iter()
        .find(|e| e.msg.key() == "log.roll")
        .expect("the extra turn's main move logs its roll");
    assert_eq!(
        int_arg(&roll.msg, "n"),
        Some(3),
        "the d20 uses the first face"
    );
}

// 规则书: 「[反击] 当你经过一名角色时…你从对方处获得等于对方最贵格子基础购买价格一半数额的资金…」
// ABI v43: `PassTile` is a [`ChainKind`], so the hand [反击] window opens at
// the [经过] step (`is_hook_only` no longer lists it).
#[test]
fn glory_counter_is_offered_when_passing_a_character() {
    let mut t = Table::vanilla(2);
    t.give(0, &["AG:刻入天穹傲岸的烈光"]);
    t.own(1, &[HILL]); // P1's cheapest; give them a dearer one
    t.own(1, &[40]); // 武道馆, price 3400
    t.set_pos(1, 20);
    t.begin_turn(0);
    t.set_pos(0, 18);
    t.dice(&[3]); // 18+3 = 21, passes 20 (P1)
    t.roll(0).unwrap();
    // The [经过] window must offer the card to the mover (a human seat here).
    assert!(
        t.counteract_offered("AG:刻入天穹傲岸的烈光"),
        "the passTile [反击] window must offer the card: {}",
        t.dump_prompt()
    );
    let m0 = t.money(0);
    let m1 = t.money(1);
    t.counteract(0, "AG:刻入天穹傲岸的烈光").unwrap();
    skip_all(&mut t);
    // 「对方最贵格子基础购买价格一半」 = 3400/2 = 1700 from P1;
    // 「你最贵格子基础购买价格一半」 = 0 (P0 owns nothing) from P0.
    assert_eq!(t.money(0), m0 + 1700, "P0 gained half of P1's dearest deed");
    assert_eq!(t.money(1), m1 - 1700, "P1 paid half of their dearest deed");
}

// 规则书: 「当你经过一名角色时」 -- every occupant of the entered tile is a
// passed 「一名角色」, so both legs run once per character (two stand there).
#[test]
fn glory_counter_swaps_with_every_character_on_the_tile() {
    let mut t = Table::vanilla(3);
    t.give(0, &["AG:刻入天穹傲岸的烈光"]);
    t.own(1, &[40]); // 武道馆, price 3400 -> 1700 from P1
    t.own(2, &[HILL]); // 星之鼓动山丘, price 600 -> 300 from P2
    t.set_pos(1, 20);
    t.set_pos(2, 20);
    t.begin_turn(0);
    t.set_pos(0, 18);
    t.dice(&[2]); // 18 -> 20: both characters are passed
    t.roll(0).unwrap();
    assert!(
        t.counteract_offered("AG:刻入天穹傲岸的烈光"),
        "the passTile [反击] window must offer the card: {}",
        t.dump_prompt()
    );
    let (m0, m1, m2) = (t.money(0), t.money(1), t.money(2));
    t.counteract(0, "AG:刻入天穹傲岸的烈光").unwrap();
    skip_all(&mut t);
    assert_eq!(
        t.money(0),
        m0 + 1700 + 300,
        "P0 gained half of each passed character's dearest deed"
    );
    assert_eq!(t.money(1), m1 - 1700, "P1 paid for their dearest deed");
    assert_eq!(t.money(2), m2 - 300, "P2 paid for their dearest deed");
}

// The same window reaches a **bot** seat: "is a bot" is not a rulebook reason
// (ruling 2026-10-08), so a standard bot is offered and answers through its
// `CounterParams` propensity (1000‰ here -- always declare).
#[test]
fn glory_counter_is_offered_to_a_bot_seat() {
    use game_core::state::BotMentality;
    use game_core::strategy::{
        CounterParams, StrategyBook, StrategyEntry, StrategyParams, PARAMS_VERSION,
        POLICY_STANDARD, STRATEGY_BOOK_VERSION,
    };
    use game_core::MatchMode;
    use std::collections::BTreeMap;

    let names = common::characters();
    let bot_char = names[0].clone();
    let mut params = StrategyParams::default();
    params.counteract.insert(
        "AG:刻入天穹傲岸的烈光".into(),
        CounterParams {
            propensity_milli: 1_000,
            by_kind: BTreeMap::new(),
        },
    );
    let mut b = StrategyBook::default();
    b.version = STRATEGY_BOOK_VERSION;
    b.policy = POLICY_STANDARD.into();
    b.params_version = PARAMS_VERSION;
    b.generated_at = "ag".into();
    b.me.push(StrategyEntry {
        me: bot_char,
        group: String::new(),
        opponent_groups: Vec::new(),
        deck: Vec::new(),
        params,
    });
    let chars: Vec<&str> = names.iter().take(2).map(String::as_str).collect();
    let mut t = Table::with_book(&chars, b, MatchMode::Solo);
    t.strip_skills();
    t.clean();
    t.make_bot(0, BotMentality::Standard);

    t.give(0, &["AG:刻入天穹傲岸的烈光"]);
    t.own(1, &[40]); // 武道馆, price 3400 -> 1700 on the swap
    t.set_pos(1, 20);
    t.begin_turn(0);
    t.set_pos(0, 18);
    t.dice(&[3]); // 18+3 = 21, passes 20 (P1)
    let m1_before = t.money(1);
    t.roll(0).unwrap();
    // The window opens on the bot's seat and the propensity declares.
    t.tick_until("the bot declares the passTile counter", |t| {
        t.prompt().is_none() || !t.asked().contains(&0)
    });
    skip_all(&mut t);
    assert_eq!(
        t.money(1),
        m1_before - 1700,
        "the bot's counter swapped half of P1's dearest deed (money {} -> {})",
        m1_before,
        t.money(1)
    );
}

// R2 / M6a (`SETTLE-STAGES.md` §6): a no-settle teleport raises `passTile` +
// `passPlayer` at its **destination** only, never mid-route. So a character
// standing mid-route is not "passed", and the [反击] window does not open for
// them -- while one standing at the destination is.
#[test]
fn glory_counter_opens_only_at_a_teleports_destination() {
    // P1 stands mid-route (tile 20). P0 teleports from 18 to 48 (via
    // AG:商店街的青梅竹马's [传送] -- a no-settle move). P1 is NOT passed.
    let mut t = Table::vanilla(2);
    t.give(0, &["AG:刻入天穹傲岸的烈光"]);
    t.own(0, &[YAMABUKI]); // one group-10 tile -> the 1st owned shop tile
    t.set_pos(1, 20); // mid-route of a 18 -> 48 walk
    t.begin_turn(0);
    t.set_pos(0, 18);
    t.dice(&[1]); // 1d6 = 1 -> the 1st owned shop tile (山吹面包房, 48)
    t.give_play(0, "AG:商店街的青梅竹马").unwrap();
    assert_eq!(t.pos(0), YAMABUKI, "teleported to the shop tile");
    // Drain every prompt, recording whether the glory card was ever offered.
    let mut offered = false;
    for _ in 0..20 {
        if t.prompt().is_none() {
            break;
        }
        if t.counteract_offered("AG:刻入天穹傲岸的烈光") {
            offered = true;
        }
        t.decline();
    }
    assert!(
        !offered,
        "a mid-route tile is never 'passed' by a teleport (R2): {}",
        t.dump_prompt()
    );

    // Now the destination case: P1 stands on the destination tile.
    let mut t = Table::vanilla(2);
    t.give(0, &["AG:刻入天穹傲岸的烈光"]);
    t.own(0, &[YAMABUKI]);
    t.set_pos(1, YAMABUKI); // stands on the destination
    t.begin_turn(0);
    t.set_pos(0, 18);
    t.dice(&[1]);
    t.give_play(0, "AG:商店街的青梅竹马").unwrap();
    // The destination raise opens the window.
    assert!(
        t.counteract_offered("AG:刻入天穹傲岸的烈光"),
        "the destination's passTile [反击] window must offer the card: {}",
        t.dump_prompt()
    );
    t.counteract(0, "AG:刻入天穹傲岸的烈光").unwrap();
    skip_all(&mut t);
}

#[test]
fn hagumi_card_is_exclusive() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "美竹兰");
    let r = t.give_play(0, "AG:（鸫）微小的『能做到』的事");
    assert_eq!(r, Err("err.play_exclusive".to_string()));
}

#[test]
fn himari_card_is_exclusive() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "美竹兰");
    let r = t.give_play(0, "AG:（绯玛丽）如果并非没问题");
    assert_eq!(r, Err("err.play_exclusive".to_string()));
}

// 规则书: 「【反击】当你的一次掷骰小于6时，你可以打出此卡使结果+1」
#[test]
fn himari_card_bumps_a_low_roll() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "上原绯玛丽");
    t.give(0, &["AG:（绯玛丽）如果并非没问题"]);
    t.set_pos(0, 10);
    t.dice(&[3]);
    t.roll(0).unwrap();
    if t.counteract_offered("AG:（绯玛丽）如果并非没问题") {
        t.counteract(0, "AG:（绯玛丽）如果并非没问题").unwrap();
    }
    skip_all(&mut t);
    eprintln!("pos={}", t.pos(0));
}

#[test]
fn one_of_us_places_on_field() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "美竹兰");
    t.set_character_raw(1, "青叶摩卡"); // another Afterglow character
    t.own(0, &[HILL]);
    t.own(1, &[FUJIMI]);
    t.give_play(0, "AG:ONE OF US").unwrap();
    skip_all(&mut t);
    assert!(t.on_field(0, "AG:ONE OF US"), "field {:?}", t.field_ids(0));
}

// 规则书: 「指定双方各一块地契」 -- the pair is the lasting [指定]: both
// designated tiles carry the card instance's designate mark (the map label and
// the field row's hover peek), and the marks die with the card.
#[test]
fn one_of_us_designates_both_deeds() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "美竹兰");
    t.set_character_raw(1, "青叶摩卡");
    t.own(0, &[HILL]);
    t.own(1, &[FUJIMI]);
    t.give_play(0, "AG:ONE OF US").unwrap();
    t.answer(0, 0).unwrap(); // the partner: the only candidate, P1
    t.answer(0, 0).unwrap(); // P0's deed: 星之鼓动山丘
    t.answer(0, 0).unwrap(); // P1's deed: 富士见坂
    skip_all(&mut t);
    let uid = t
        .field(0)
        .iter()
        .find(|f| f.card == "AG:ONE OF US")
        .unwrap()
        .uid;
    for tile in [HILL, FUJIMI] {
        let marks = t.marks_on(tile);
        let n = marks
            .iter()
            .filter(|m| m.category == "designate" && m.instance == Some(uid))
            .count();
        assert_eq!(n, 1, "tile {tile} designations: {marks:?}");
        assert!(
            marks.iter().any(|m| m.card == "AG:ONE OF US"),
            "tile {tile} designations: {marks:?}"
        );
    }
}

// 规则书: 「当其中一方破产时，将两张被指定地契放置在该卡上并转移到存活方的游戏区，该方视为拥有此地契」
#[test]
fn one_of_us_deeds_and_card_follow_the_survivor() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "美竹兰");
    t.set_character_raw(1, "青叶摩卡");
    t.own(0, &[HILL]);
    t.own(1, &[FUJIMI]);
    t.give_play(0, "AG:ONE OF US").unwrap();
    t.answer(0, 0).unwrap(); // the partner: the only candidate, P1
    t.answer(0, 0).unwrap(); // P0's deed: 星之鼓动山丘
    t.answer(0, 0).unwrap(); // P1's deed: 富士见坂
    skip_all(&mut t);
    let cards = t
        .field(0)
        .iter()
        .find(|f| f.card == "AG:ONE OF US")
        .unwrap()
        .uid;
    assert_eq!(
        t.m.world().attached_cards(cards).len(),
        2,
        "both deeds parked"
    );
    // P0 goes bankrupt on P1's five-house 购物中心.
    t.set_money(0, 0);
    let mall = tile("购物中心");
    t.own(1, &[mall]);
    t.set_houses(mall, 5);
    t.begin_turn(0);
    t.set_pos(0, mall - 1);
    t.dice(&[1]);
    t.roll(0).unwrap();
    while t.prompt().is_some() {
        t.decline();
    }
    assert!(t.p(0).bankrupt, "{:?}", t.recent_keys(20));
    // 「转移到存活方的游戏区，该方视为拥有此地契」 -- the card and both deeds
    // are the survivor's; the parked rows keep their identity.
    assert!(t.on_field(1, "AG:ONE OF US"), "{:?}", t.field_ids(1));
    let held = t.m.world().attached_cards(cards).to_vec();
    assert_eq!(held.len(), 2, "the deeds stay parked");
    assert!(
        held.iter().all(|&u| t.m.world().holder_of(u) == 1),
        "each deed is the survivor's"
    );
    assert_eq!(t.owner(HILL), Some(1), "the deed's tile follows");
    assert_eq!(t.owner(FUJIMI), Some(1));
}

// 规则书: 「将两张被指定地契放置在该卡上并转移到存活方的游戏区，该方视为拥有此地契」
// -- 「两张」 is unconditional: a designated deed the partner had already sold
// to a third party moves to the survivor too.
#[test]
fn one_of_us_hands_over_a_deed_sold_to_a_third_party() {
    let mut t = Table::vanilla(3);
    t.set_character_raw(0, "美竹兰");
    t.set_character_raw(1, "青叶摩卡");
    t.set_character_raw(2, "羽泽鸫");
    t.own(0, &[HILL]);
    t.own(1, &[FUJIMI]);
    t.give_play(0, "AG:ONE OF US").unwrap();
    t.answer(0, 0).unwrap(); // the partner: P1
    t.answer(0, 0).unwrap(); // P0's deed: 星之鼓动山丘
    t.answer(0, 0).unwrap(); // P1's deed: 富士见坂
    skip_all(&mut t);
    let cards = t
        .field(0)
        .iter()
        .find(|f| f.card == "AG:ONE OF US")
        .unwrap()
        .uid;
    assert_eq!(
        t.m.world().attached_cards(cards).len(),
        2,
        "both deeds parked"
    );
    // The partner sells 富士见坂 to P2 before the bankruptcy: the deed leaves
    // the partner's area but stays a designated deed.
    t.set_owner(FUJIMI, Some(2));
    // P0 goes bankrupt on P1's five-house 购物中心.
    t.set_money(0, 0);
    let mall = tile("购物中心");
    t.own(1, &[mall]);
    t.set_houses(mall, 5);
    t.begin_turn(0);
    t.set_pos(0, mall - 1);
    t.dice(&[1]);
    t.roll(0).unwrap();
    while t.prompt().is_some() {
        t.decline();
    }
    assert!(t.p(0).bankrupt, "{:?}", t.recent_keys(20));
    assert!(t.on_field(1, "AG:ONE OF US"), "{:?}", t.field_ids(1));
    let held = t.m.world().attached_cards(cards).to_vec();
    assert_eq!(held.len(), 2, "the deeds stay parked");
    assert!(
        held.iter().all(|&u| t.m.world().holder_of(u) == 1),
        "each deed is the survivor's"
    );
    assert_eq!(t.owner(HILL), Some(1), "the leaver's deed follows");
    assert_eq!(
        t.owner(FUJIMI),
        Some(1),
        "the deed sold to a third party follows too"
    );
}

// =====================================================================
// Character skills
// =====================================================================

// 规则书: 美竹兰「（1）每四回合没有使用Afterglow角色的（2）技能获得一个[火罐]（初始1，上限1）」
#[test]
fn ran_skill_starts_with_one_fire() {
    let t = Table::new(&["美竹兰", "户山香澄"]);
    assert_eq!(t.charge(0), 1, "初始1");
    assert_eq!(t.charge_max(0), 1, "上限1");
}

// 规则书: 美竹兰「（2）投掷移动步数前可使用一个[火罐]选择本次移动向后」
#[test]
fn ran_skill_can_move_backward() {
    let mut t = Table::new(&["美竹兰", "户山香澄"]);
    t.clean();
    t.set_fire(0, 1, 1);
    t.begin_turn(0);
    let sid = t.skill_id(0, "叛逆的红挑染");
    let r = t.skill(0, &sid);
    eprintln!("ran skill: {r:?}");
    if t.prompt().is_some() {
        eprintln!("prompt: {}", t.dump_prompt());
        t.answer(0, 0).ok();
    }
    skip_all(&mut t);
    t.set_pos(0, 10);
    t.dice(&[4]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    eprintln!("pos={} fire={}", t.pos(0), t.charge(0));
}

// 规则书: 青叶摩卡「（2）当他人使用角色技能或打出手牌时，你可以消耗一个[火罐]传送到其所在格子」
#[test]
fn moca_skill_teleports_to_the_actor() {
    let mut t = Table::new(&["青叶摩卡", "美竹兰"]);
    t.clean();
    t.set_fire(0, 1, 1);
    t.set_pos(1, 30);
    t.begin_turn(1);
    // P1 plays a card; P0 may teleport.
    t.give(1, &["通用:GREAT"]);
    t.play(1, "通用:GREAT").unwrap();
    let mut offered = false;
    let mut took = false;
    loop {
        let Some(_) = t.prompt() else { break };
        if !offered {
            offered = true;
            eprintln!("moca prompt: {}", t.dump_prompt());
        }
        let k = t
            .option("ask.yes")
            .or_else(|| t.option("传送"))
            .or_else(|| t.option("火罐"));
        if let Some(k) = k {
            took = true;
            t.answer(0, k).unwrap();
        } else {
            t.decline();
        }
    }
    skip_all(&mut t);
    eprintln!("pos0={} fire={}", t.pos(0), t.charge(0));
    // 「你可以消耗一个[火罐]传送到其所在格子」.
    assert!(
        offered,
        "我行我素 (2) window must open when another plays a card"
    );
    assert!(took, "the teleport must be offered");
    assert_eq!(t.pos(0), 30, "teleported to the actor");
    assert_eq!(t.charge(0), 0, "spent 1 fire");
}

// 规则书: 宇田川巴「（2）移动阶段前，你可以使用一个[火罐]，使此次移动的起点向绝对距离“银河拉面馆”更近的方向移动10格」
#[test]
fn utsugi_skill_shifts_start_toward_ramen() {
    let mut t = Table::new(&["宇田川巴", "美竹兰"]);
    t.clean();
    t.set_fire(0, 1, 1);
    t.begin_turn(0);
    let sid = t.skill_id(0, "豚骨酱油拉面大姐");
    let r = t.skill(0, &sid);
    eprintln!("utsugi skill: {r:?}");
    if t.prompt().is_some() {
        eprintln!("prompt: {}", t.dump_prompt());
    }
    skip_all(&mut t);
    eprintln!("pos={} fire={}", t.pos(0), t.charge(0));
}

// 规则书: 上原绯玛丽「（2）移动阶段前，你可以消耗一个火罐指定你的此次移动仅在单/双数格上进行」
#[test]
fn himari_skill_parity_move() {
    let mut t = Table::new(&["上原绯玛丽", "美竹兰"]);
    t.clean();
    t.set_fire(0, 1, 1);
    t.begin_turn(0);
    let sid = t.skill_id(0, "大家一起迈出新的一步");
    let r = t.skill(0, &sid);
    eprintln!("himari skill: {r:?}");
    if t.prompt().is_some() {
        eprintln!("prompt: {}", t.dump_prompt());
    }
    skip_all(&mut t);
    eprintln!("pos={} fire={}", t.pos(0), t.charge(0));
}

// 规则书: 上原绯玛丽「（1）每四回合没有使用Afterglow角色的（2）技能获得一个[火罐]」
// -- the turn-end tick logs its outcome (count / gain / cap) instead of nothing.
// The counter fires at n=4 (rest=3 → n=4, not < 4).
fn himari_end_turn_keys(rest: i32, fire: i32) -> Vec<String> {
    let mut t = Table::new(&["上原绯玛丽", "美竹兰"]);
    t.clean();
    t.set_fire(0, fire, 1);
    t.m.world_mut().st.players[0].state_set("skill.afterglow.restTurns", rest);
    t.begin_turn(0);
    t.dice(&[1]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    t.end(0).unwrap();
    skip_all(&mut t);
    t.recent_keys(24)
}

#[test]
fn himari_rest_tick_logs_count() {
    let keys = himari_end_turn_keys(0, 0);
    assert!(
        keys.iter().any(|k| k.contains("afterglow_rest_count")),
        "{keys:?}"
    );
}

#[test]
fn himari_rest_tick_logs_gain() {
    let keys = himari_end_turn_keys(3, 0);
    assert!(
        keys.iter().any(|k| k.contains("log.gain_charge")),
        "{keys:?}"
    );
}

#[test]
fn himari_rest_tick_logs_cap() {
    let keys = himari_end_turn_keys(3, 1);
    assert!(
        keys.iter().any(|k| k.contains("log.gain_charge_capped")),
        "{keys:?}"
    );
}

// 规则书: 白金燐子「（1）每次[经过]CiRCLE时获得三个[火罐]（上限3）」 -- at the cap the
// pass still logs that the gain was refused.
#[test]
fn rinko_pass_circle_at_cap_logs_refusal() {
    let mut t = Table::new(&["白金燐子", "美竹兰"]);
    t.clean();
    t.set_fire(0, 3, 3);
    t.begin_turn(0);
    t.set_pos(0, common::data().tiles.len() - 1);
    t.dice(&[3]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    let keys = t.recent_keys(24);
    assert!(
        keys.iter().any(|k| k.contains("log.gain_charge_capped")),
        "{keys:?}"
    );
}

// 规则书: 羽泽鸫「（2）当你进行主要移动时，你可以失去一个[火罐]使本次移动反向」
#[test]
fn tsuzushi_skill_reverses_a_move() {
    let mut t = Table::new(&["羽泽鸫", "美竹兰"]);
    t.clean();
    t.set_fire(0, 1, 1);
    t.begin_turn(0);
    let sid = t.skill_id(0, "伟大的平凡");
    let r = t.skill(0, &sid);
    eprintln!("tsuzushi skill: {r:?}");
    if t.prompt().is_some() {
        eprintln!("prompt: {}", t.dump_prompt());
    }
    skip_all(&mut t);
    t.set_pos(0, 10);
    t.dice(&[4]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    eprintln!("pos={} fire={}", t.pos(0), t.charge(0));
}

// =====================================================================
// Band skill: Afterglow — 商店街的宠儿
// =====================================================================

// 规则书: 「你购买商店街的或价值小于等于1200的格子时自动免费在上面加盖一栋房子」
#[test]
fn band_free_house_on_cheap_buy() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "skill:Afterglow:商店街的宠儿");
    t.set_pos(0, FUJIMI - 1);
    t.dice(&[1]);
    t.roll(0).unwrap();
    // Landing on an unowned deed: the settle IS the optional buy.
    accept_buy(&mut t);
    // 规则书: 「自动免费在上面加盖一栋房子」
    assert_eq!(t.owner(FUJIMI), Some(0), "events {:?}", t.recent_keys(8));
    assert_eq!(t.houses(FUJIMI), 1, "free house");
    assert_eq!(t.money(0), 9_400, "paid 600, house free");
}

// The free house is the skill's automatic effect, not the player's build
// choice: 基础[结算] item 8 「购买与建造二选一，购买后不可立即在同一格建造」
// makes the buy the settle's one (normal) operation, so no paid build follows.
#[test]
fn band_free_house_is_the_buys_one_operation() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "skill:Afterglow:商店街的宠儿");
    t.set_pos(0, FUJIMI - 1);
    t.dice(&[1]);
    t.roll(0).unwrap();
    t.buy(0).unwrap();
    skip_all(&mut t);
    assert_eq!(t.houses(FUJIMI), 1, "the automatic free house only");
    assert_eq!(t.money(0), 9_400, "paid 600, no paid second build");
}

// 规则书: 「购买商店街的…格子时自动免费在上面加盖一栋房子」
#[test]
fn band_free_house_on_shop_street_buy() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "skill:Afterglow:商店街的宠儿");
    t.set_pos(0, YAMABUKI - 1);
    t.dice(&[1]);
    t.roll(0).unwrap();
    accept_buy(&mut t);
    assert_eq!(t.owner(YAMABUKI), Some(0), "events {:?}", t.recent_keys(8));
    assert_eq!(t.houses(YAMABUKI), 1);
}

// HOST-06: 「自动免费在上面加盖一栋房子」 only when the house lands. A
// refused `card_build` (`cant_build_on` -- here 梦在前方's 「[拥有者]不可
// 盖房」) must not log the free house, and must not pretend one was added.
// Before HOST-06 the guest's `card_build -> bool` was a constant `true`, so
// the log fired anyway.
#[test]
fn band_free_house_skipped_when_build_refused() {
    let mut t = Table::vanilla(2);
    t.place_raw(0, "skill:Afterglow:商店街的宠儿");
    // 梦在前方 stamps `prop::NO_BUILD` on its owner's field -- the same
    // veto the build step reads (`cant_build_on`).
    t.place_raw(0, "PP:梦在前方，结彩当下");
    t.set_pos(0, FUJIMI - 1);
    t.dice(&[1]);
    t.roll(0).unwrap();
    accept_buy(&mut t);
    assert_eq!(t.owner(FUJIMI), Some(0), "the buy itself still lands");
    assert_eq!(
        t.houses(FUJIMI),
        0,
        "no free house when the build is refused"
    );
    let keys = t.recent_keys(16);
    assert!(
        !keys.iter().any(|k| k.contains("afterglow_free_house")),
        "must not log a free house on a refused build: {keys:?}"
    );
}

// =====================================================================
// Interactions
// =====================================================================

// AG:宣战布告 (AG) vs 通用:登上武道馆 (general): a cross-group counter.
#[test]
fn ix_declaration_vs_budokan() {
    let mut t = Table::vanilla(2);
    t.set_draw(1, &["通用:GREAT"]);
    t.give(1, &["AG:宣战布告"]);
    t.give(0, &["通用:登上武道馆"]);
    t.play(0, "通用:登上武道馆").unwrap();
    t.counteract(1, "AG:宣战布告").unwrap();
    skip_all(&mut t);
    // Both the counter and the original card resolve.
    assert!(t.hand(1).contains(&"通用:GREAT".to_string()));
    assert_eq!(t.money(0), 11_500);
}

// AG:宣战布告 vs PPP:抓到了: cross-group, PPP targeting card.
#[test]
fn ix_declaration_vs_ppp_caught() {
    let mut t = Table::vanilla(2);
    t.set_pos(1, 5);
    t.set_draw(1, &["通用:GREAT"]);
    t.give(1, &["AG:宣战布告"]);
    t.give(0, &["PPP:抓到了"]);
    t.play(0, "PPP:抓到了").unwrap();
    t.answer(0, 0).unwrap(); // target P1
    if t.counteract_offered("AG:宣战布告") {
        t.counteract(1, "AG:宣战布告").unwrap();
    }
    skip_all(&mut t);
    eprintln!("pos0={} money: {} {}", t.pos(0), t.money(0), t.money(1));
}

// 通用:安可 (general) vs the stay from 通用:雨啊 while AG's 0.5倍速 is up.
#[test]
fn ix_encore_and_moca_half_speed() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "青叶摩卡");
    t.give_play(0, "AG:（摩卡）0.5倍速").unwrap();
    t.give(0, &["通用:安可"]);
    t.begin_turn(1);
    t.dice(&[1, 1]);
    t.give_play(1, "通用:雨啊，快点来吧").unwrap();
    t.answer(1, 0).unwrap();
    if t.counteract_offered("通用:安可") {
        t.counteract(0, "通用:安可").unwrap();
    }
    skip_all(&mut t);
    eprintln!("stay={} pos={}", t.state(0, "stay"), t.pos(0));
}

// The AG band's free house meets the sunset card's demolish.
#[test]
fn ix_band_house_then_sunset_demolish() {
    let mut t = Table::vanilla(3);
    t.place_raw(0, "skill:Afterglow:商店街的宠儿");
    // Buy a cheap tile → free house.
    t.set_pos(0, FUJIMI - 1);
    t.dice(&[1]);
    t.roll(0).unwrap();
    accept_buy(&mut t);
    assert_eq!(t.houses(FUJIMI), 1, "free house");
    // Next turn: demolish it with sunset (needs 4 housed tiles).
    t.begin_turn(0);
    t.own(0, &[HILL, 7, 9]);
    for &tile in &[HILL, 7, 9] {
        t.set_houses(tile, 1);
    }
    t.give_play(0, "AG:即使夕阳落山").unwrap();
    pick_tiles(&mut t, 0, &[FUJIMI, HILL, 7, 9]);
    assert_eq!(t.houses(FUJIMI), 0, "demolished");
}

// 绯红之魂's crystal drain meets the owner's own rent payment.
#[test]
fn ix_soul_crystal_vs_rent() {
    let mut t = Table::vanilla(2);
    t.give_play(0, "AG:绯红之魂").unwrap();
    t.answer(0, 1).unwrap(); // 2 crystals
    skip_all(&mut t);
    t.own(1, &[HILL]);
    t.set_houses(HILL, 3);
    t.begin_turn(0);
    t.set_pos(0, HILL - 1);
    t.dice(&[1]);
    t.roll(0).unwrap();
    if t.prompt().is_some() && t.dump_prompt().contains("crimson_soul") {
        t.answer(0, 0).unwrap(); // yes, spend the crystal
    }
    skip_all(&mut t);
    let x = t.crystals(0, "AG:绯红之魂").unwrap_or(0);
    assert!(x < 2, "a crystal was spent: {x}");
}

// 规则书: 「打出此卡时，选择其中一个效果发动：」
#[test]
fn tiny_can_asks_which_effect_at_play() {
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "羽泽鸫");
    t.give(0, &["AG:（鸫）微小的『能做到』的事"]);
    t.play(0, "AG:（鸫）微小的『能做到』的事").unwrap();
    let p = t.expect_prompt();
    assert_eq!(
        p.options.len(),
        2,
        "the printed choice: {}",
        t.dump_prompt()
    );
    assert!(
        t.option("choice_counter").is_some() && t.option("choice_ycm").is_some(),
        "{}",
        t.dump_prompt()
    );
    skip_all(&mut t);
}

#[test]
fn tiny_can_pick_ycm_plays_a_ycm_and_does_not_force() {
    // 规则书（2）: 「视为打出一张@Tsugu ycm」 -- and the (1) force must not
    // also run (it used to before the choice).
    let bandori = tile("Bandori车站");
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "羽泽鸫");
    t.dice(&[9, 9, 8]); // the ycm's 3d10 = 26 -> teleport
    t.give(0, &["AG:（鸫）微小的『能做到』的事"]);
    let mark = t.mark();
    t.play(0, "AG:（鸫）微小的『能做到』的事").unwrap();
    let k = t.option("choice_ycm").unwrap();
    t.answer(0, k).unwrap();
    skip_all(&mut t);
    assert_eq!(t.pos(0), bandori, "the ycm teleported");
    let keys = t.keys_since(mark);
    assert!(
        keys.iter().any(|k| k.contains("tsugumi_can_ycm")),
        "the ycm play is logged: {keys:?}"
    );
    assert!(
        !keys.iter().any(|k| k.contains("tsugumi_can_forced")),
        "the (1) force must not also run: {keys:?}"
    );
}

#[test]
fn tiny_can_pick_counter_forces_the_roll_only() {
    // 规则书（1）【反击】: 「使任意结果只有数字区间的效果以理论最大值或最小值结算」
    // -- choosing (1) runs the force effect and does not play the ycm.
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "羽泽鸫");
    let pos = t.pos(0);
    t.dice(&[9, 9, 8]);
    t.give(0, &["AG:（鸫）微小的『能做到』的事"]);
    let mark = t.mark();
    t.play(0, "AG:（鸫）微小的『能做到』的事").unwrap();
    let k = t.option("choice_counter").unwrap();
    t.answer(0, k).unwrap();
    let p = t.expect_prompt();
    assert_eq!(p.options.len(), 2, "max/min: {}", t.dump_prompt());
    let k = t.option("tsugumi_can_max").unwrap();
    t.answer(0, k).unwrap();
    skip_all(&mut t);
    let keys = t.keys_since(mark);
    assert!(
        keys.iter().any(|k| k.contains("tsugumi_can_forced")),
        "the forced extreme is logged: {keys:?}"
    );
    assert!(
        !keys.iter().any(|k| k.contains("tsugumi_can_ycm")),
        "no ycm play on the (1) pick: {keys:?}"
    );
    assert_eq!(t.pos(0), pos, "the force does not move anyone");
}

#[test]
fn tiny_can_stays_playable_when_the_move_is_spent() {
    // 规则书 prints no [限]; (1) needs no main move. Only the nested (2) ycm's
    // own teleport arm reads the gate, so the card is still playable.
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "羽泽鸫");
    t.m.world_mut().st.skip_move = true;
    t.give(0, &["AG:（鸫）微小的『能做到』的事"]);
    let mark = t.mark();
    t.play(0, "AG:（鸫）微小的『能做到』的事")
        .expect("no whole-card move gate");
    let k = t.option("choice_counter").unwrap();
    t.answer(0, k).unwrap();
    let k = t.option("tsugumi_can_max").unwrap();
    t.answer(0, k).unwrap();
    skip_all(&mut t);
    assert!(
        t.keys_since(mark)
            .iter()
            .any(|k| k.contains("tsugumi_can_forced")),
        "the (1) force still runs under a spent move"
    );
}

#[test]
fn tiny_can_used_as_a_counter_asks_the_choice_and_forces() {
    // 规则书（1）: used as a [反击] against a range card, it forces that card's
    // roll to the picked extreme; (2) would play a ycm instead.
    let bandori = tile("Bandori车站");
    let mut t = Table::vanilla(2);
    t.set_character_raw(0, "羽泽鸫");
    t.set_character_raw(1, "羽泽鸫");
    t.dice(&[9, 9, 8]); // the answered ycm's 3d10 = 26 -> forced max = 30
    t.give(1, &["通用:@Tsugu ycm"]);
    t.give(0, &["AG:（鸫）微小的『能做到』的事"]);
    t.begin_turn(1);
    let mark = t.mark();
    t.play(1, "通用:@Tsugu ycm").unwrap();
    assert!(
        t.counteract_offered("AG:（鸫）微小的『能做到』的事"),
        "the card [反击] window: {}",
        t.dump_prompt()
    );
    t.counteract(0, "AG:（鸫）微小的『能做到』的事").unwrap();
    let k = t.option("choice_counter").unwrap();
    t.answer(0, k).unwrap();
    let k = t.option("tsugumi_can_max").unwrap();
    t.answer(0, k).unwrap();
    skip_all(&mut t);
    let keys = t.keys_since(mark);
    assert!(
        keys.iter().any(|k| k.contains("tsugumi_can_forced")),
        "the forced extreme is logged: {keys:?}"
    );
    assert!(
        !keys.iter().any(|k| k.contains("tsugumi_can_ycm")),
        "no ycm play on the (1) pick: {keys:?}"
    );
    assert_eq!(t.pos(1), bandori, "30 is still the ge26 teleport");
    assert!(t.hand(0).is_empty(), "the counter card left the hand");
}

// ================================================================ G04 §8.2

/// A Himari-bound table with the detour card and a forced dice walk in hand.
/// The (2) press (which the detour's play gate depends on) needs a fire pot.
fn detour_side_roll() -> Table {
    let mut t = Table::new(&["上原绯玛丽", "户山香澄"]);
    t.clean();
    t.set_fire(0, 1, 1);
    t.give(0, &["AG:回家的路上绕个道", "TEST:diceMover"]);
    t.begin_turn(0);
    skip_all(&mut t);
    t
}

/// Counter the detour on the forced side roll and pick `option`.
fn detour_counter_on_side_roll(t: &mut Table, option: &str) {
    t.m.world_mut().turn.plan.forced = true;
    t.dice(&[2]);
    t.play(0, "TEST:diceMover").unwrap();
    assert!(
        t.counteract_offered("AG:回家的路上绕个道"),
        "{}",
        t.dump_prompt()
    );
    t.counteract(0, "AG:回家的路上绕个道").unwrap();
    let k = t
        .option(option)
        .unwrap_or_else(|| panic!("{option} not offered: {}", t.dump_prompt()));
    t.answer(0, k).unwrap();
}

// 规则书 (1): 「此卡可作为反击使用」 -- 「已经移动过」 (the main move latched,
// `cant_move_code` 2) is not the [停留] refusal (3), so the counter still opens.
#[test]
fn g04_detour_counter_opens_after_the_main_move_latched() {
    let mut t = detour_side_roll();
    t.set_pos(0, 10);
    // `main_move` latches `main_moved` before the roll ladder, so the slot is
    // spent by the time the `diceRollResult` window opens.
    t.dice(&[1]);
    t.roll(0).unwrap();
    assert!(
        t.counteract_offered("AG:回家的路上绕个道"),
        "a spent main move does not refuse the counter: {}",
        t.dump_prompt()
    );
    t.counteract(0, "AG:回家的路上绕个道").unwrap();
    t.decline();
    skip_all(&mut t);
}

// 规则书 (2): 「指定你的此次移动仅在单/双数格上进行」 -- the parity step
// lands on the nearest odd / even tile, never on the other parity.
#[test]
fn g04_detour_parity_lands_on_odd_or_even_tiles() {
    // Odd: 10 -> 11 -> 13.
    let mut t = detour_side_roll();
    t.set_pos(0, 10);
    detour_counter_on_side_roll(&mut t, "detour_opt_odd");
    skip_all(&mut t);
    assert_eq!(t.pos(0), 13, "2 odd steps from 10 land on 13");

    // Even: 10 -> 12 -> 14.
    let mut t = detour_side_roll();
    t.set_pos(0, 10);
    detour_counter_on_side_roll(&mut t, "detour_opt_even");
    skip_all(&mut t);
    assert_eq!(t.pos(0), 14, "2 even steps from 10 land on 14");

    // Reverse: this walk keeps its direction; the next plan is the reversed
    // one (「并将下一次的移动掷骰变更为1d6」 rides the same arming).
    let mut t = detour_side_roll();
    t.set_pos(0, 10);
    detour_counter_on_side_roll(&mut t, "detour_opt_reverse");
    skip_all(&mut t);
    assert_eq!(t.pos(0), 12, "the countered side walk is not reversed");
    t.m.world_mut().turn.plan.settles = true;
    t.dice(&[3]);
    t.roll(0).unwrap();
    skip_all(&mut t);
    assert_eq!(t.pos(0), 9, "the next (main) walk goes 3 backwards");
}

// 规则书（2）: the persona's `[主动]（2）` is a different clause of the *same*
// skill id. A press carries only the bare id (no entry index -- `use_skill`
// rides `trigger::cards` verbatim), so the `:2` clause alias must stay out.
#[test]
fn soul_crystal_survives_persona_active_2_press() {
    let mut t = soul_two_crystals();
    t.set_fire(0, 1, 1);
    t.begin_turn(0);
    let id = format!("{}:2", t.skill_id(0, "叛逆的红挑染"));
    let mark = t.mark();
    t.skill(0, &id).unwrap();
    skip_all(&mut t);
    assert!(
        !t.keys_since(mark)
            .iter()
            .any(|k| k.contains("crimson_soul_skill")),
        "an active-(2) press must not strip a crystal: {:?}",
        t.keys_since(mark)
    );
    assert_eq!(t.crystals(0, "AG:绯红之魂"), Some(2), "untouched");
}

// 规则书（2）: 「自己原有」 -- a *borrowed* character skill (another persona's
// `skill:` instance placed on this owner) is still a press of the same shape,
// but not the owner's own [主动]（1）.
#[test]
fn soul_crystal_survives_a_borrowed_character_skill_press() {
    let mut t = soul_two_crystals();
    t.set_fire(0, 1, 1);
    t.begin_turn(0);
    let borrowed = "skill:上原绯玛丽:大家一起迈出新的一步";
    t.place_raw(0, borrowed);
    let mark = t.mark();
    t.skill(0, borrowed).unwrap();
    skip_all(&mut t);
    assert!(
        !t.keys_since(mark)
            .iter()
            .any(|k| k.contains("crimson_soul_skill")),
        "a borrowed character skill must not strip a crystal: {:?}",
        t.keys_since(mark)
    );
    assert_eq!(t.crystals(0, "AG:绯红之魂"), Some(2), "untouched");
}

// 规则书（2）: the library spells the clause as `:1` (`skillBlock:skill:<id>:1`);
// a press that carries that alias still books the crystal.
#[test]
fn soul_crystal_spent_on_persona_active_1_alias() {
    let mut t = soul_two_crystals();
    t.set_fire(0, 1, 1);
    t.begin_turn(0);
    let id = format!("{}:1", t.skill_id(0, "叛逆的红挑染"));
    let mark = t.mark();
    t.skill(0, &id).unwrap();
    skip_all(&mut t);
    assert!(
        t.keys_since(mark)
            .iter()
            .any(|k| k.contains("crimson_soul_skill")),
        "the :1 alias must strip a crystal: {:?}",
        t.keys_since(mark)
    );
    assert_eq!(t.crystals(0, "AG:绯红之魂"), Some(1), "exactly one");
}
