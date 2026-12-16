//!
//! 规则书（docs/rulebook/cards.json, id `HHW:（花音）Wacha Mocha 啪嗒进行曲`）:
//! > （花音）Wacha Mocha 啪嗒进行曲：
//! > [持续]花音每次倒走时，为此卡添加1个[水母标记]。
//! > 运营阶段中，若此卡至少有9个[水母标记]：可以清除所有标记，依次进行以下操作：
//! > 1. [传送]到“水族馆”（4号格子）或“弦卷豪宅”（30号格子），视为本次[主要移动]（喊出呼诶诶～！）。
//! > 2. 将此卡置入弃卡区。
//!
use alloc::vec::Vec;

use card_sdk::abi::MoveKind;
use card_sdk::CardText;
use card_sdk::{ctx, key, para, sec, steps, Action, Activation, CardDef, Declared, Msg, On};

const ID: &str = "HHW:（花音）Wacha Mocha 啪嗒进行曲";
/// 「水母标记」.
const JELLY: &str = "水母标记";

pub const KANON_MARCH: CardDef = CardDef::new(
    "HHW:（花音）Wacha Mocha 啪嗒进行曲",
    &[
        // 「[场]」 is the hand play and only the placement. The jump is a placed
        // offer anchored at 「运营阶段中」 -- the phase's own closing hook,
        // `manageAfter` (行动阶段 6, raised once when 运营 ends: into the main
        // move, or on an end-turn from 运营). Its `declare` asks before the
        // body, so the question runs before anything is announced and a
        // decline is silent.
        On::Play("", Some(cant_place), place),
        On::Action(Action::ManageAfter(
            "card.placed && actor == owner",
            Some(can_jump),
            unused_body, // replaced by `declare_arg`
        ))
        .declare_arg(pick_jump, jump),
        // `move.dir < 0` is the direction clause; `moveAfter` fires once per move, not
        // once per tile.
        On::Action(Action::MoveAfter("card.placed && (actor == owner && move.kind != Teleport && move.dir < 0)", None, on_pass)),
    ],
).meta(&card_sdk::meta::CardMeta::new()
        .name(r#"Wacha Mocha 啪嗒进行曲"#)
        .raw_name(r#"[松原花音]Wacha Mocha 啪嗒进行曲"#)
        .tags(&[r#"持续"#])
        .text(CardText::of(&[sec(r#""#, &[para(r#"[持续]花音每次倒走时，为此卡添加1个[水母标记]。"#), para(r#"运营阶段中，若此卡至少有9个[水母标记]：可以清除所有标记，依次进行以下操作："#), steps(&[r#"[传送]到“水族馆”（4号格子）或“弦卷豪宅”（30号格子），视为本次[主要移动]（喊出呼诶诶～！）。"#, r#"将此卡置入弃卡区。"#])])]))
        // sheet cell F13
        .fields(&[("group", r#"Hello, Happy World!"#), ("owner", r#"松原花音"#)]));

/// Constructor placeholder: `.declare_arg` replaces the body (docs/ACTIVATION.md §2).
const fn unused_body(_player_id: i32) -> card_sdk::Asked {
    Ok(())
}

/// No separate placement effect is printed; placement is unconditional. The jump's
/// conditions are the offer's guard ([`can_jump`]) and its declare.
fn cant_place(_player_id: i32) -> Option<Msg> {
    None
}

/// 「若此卡至少有9个[水母标记]」; another card's claim on this move stands this
/// one down. The offer sits on 「运营阶段中」 (`manageAfter`), so the movement
/// gate does not stand it down -- a teleport is legal under [停留]/[晕眩]
/// (rules.txt 47 「无法使用非[传送]的移动效果」). The nested `manageAfter`
/// `run_planned_move` raises carries the stage is still 运营; the markers are
/// spent by then, so the second pass stands down.
fn can_jump(player_id: i32) -> bool {
    ctx::held_count(player_id, JELLY) >= 9 && !ctx::plan::is_claimed()
}

/// 「可以清除所有标记」 and 「[传送]到“水族馆”（4号格子）或“弦卷豪宅”（30号格子）」 -- asked at the
/// admission layer, so a decline leaves no body, no flash and no log. The pick
/// is the declaration's arg; the jump below acts on it.
fn pick_jump(player_id: i32) -> Declared<i32> {
    let a = ctx::tile_named("水族馆");
    let b = ctx::tile_named("弦卷豪宅");
    // 规则书: the printed indices are the fallback when a custom board renames
    // the two tiles.
    let a = if a >= 0 { a } else { 3 };
    let b = if b >= 0 { b } else { 29 };
    let pool: Vec<i32> = [a, b].into_iter().filter(|t| *t >= 0).collect();
    if pool.is_empty() {
        return Ok(Activation::Decline);
    }
    // `ask_tiles` carries a 「不选」 slot (it answers `-1`), so the one prompt is
    // both the 「可以」 and the destination pick -- `ask_tile` alone always
    // answers a tile and could not express the 不发动.
    let labels: Vec<Msg> = pool
        .iter()
        .map(|&t| Msg::new("ask.tileOption").tile("tile", t))
        .collect();
    let prices = vec![0i32; pool.len()];
    let pick = ctx::ask_tiles(
        player_id,
        &Msg::new(key!("kanon_march_title")),
        &Msg::new(key!("kanon_march_where")),
        &pool,
        &labels,
        &prices,
        -1,
    )?;
    if pick < 0 {
        Ok(Activation::Decline)
    } else {
        Ok(Activation::Arg(pick))
    }
}

/// 「[持续]花音每次倒走时，为此卡添加1个[水母标记]」 -- the placement. `place` keeps
/// the 9-cap.
fn place(player_id: i32) -> card_sdk::Asked {
    ctx::set_dest(ctx::Dest::Field, card_sdk::abi::ZoneChangeCause::Play);
    ctx::place_card(player_id, ID, &Msg::new(key!("kanon_march_note")));
    ctx::log(
        player_id,
        &Msg::new(key!("kanon_march_placed")).player_id("who", player_id),
    );
    ctx::add_held_by_name(player_id, JELLY, 0, 9)?;
    Ok(())
}

/// Applicability is the entry's condition (`move.dir < 0`).
fn on_pass(player_id: i32) -> card_sdk::Asked {
    // 规则书: 「花音每次倒走时，为此卡添加1个[水母标记]」
    ctx::add_held_by_name(player_id, JELLY, 1, 9)?;
    ctx::log(
        player_id,
        &Msg::new(key!("kanon_march_mark")).i("n", ctx::held_count(player_id, JELLY) as i64),
    );
    Ok(())
}

/// 「…视为本次[主要移动]（喊出呼诶诶～！），将此卡置入弃卡区」 -- the accepted
/// half. `pick` is the tile the declare already chose.
fn jump(player_id: i32, pick: i32) -> card_sdk::Asked {
    // The claim comes first: a declare's writes are dropped, and only an
    // accepted offer may claim the move for the other offers' guards.
    ctx::plan::claim();
    // 规则书: 「清除所有标记」 -- every 水母标记 on this card.
    ctx::set_held(player_id, JELLY, 0, 0, -1);
    // 规则书: 「视为本次[主要移动]」 -- this *is* that move: the plan becomes a
    // teleport. `manageAfter` also fires on an end-turn from 运营, where no
    // `main_move` follows to consume the plan, so the planned move runs here
    // (a teleport is legal under [停留], rules.txt 47) and the main slot is
    // spent either way.
    ctx::plan::set_kind(MoveKind::Teleport);
    ctx::plan::set_teleport_to(pick);
    ctx::plan::set_settles(true);
    ctx::run_planned_move(player_id);
    ctx::log(
        player_id,
        &Msg::new(key!("kanon_march_jump")).tile("tile", pick),
    );
    // 规则书: 「将此卡置入弃卡区」
    ctx::set_dest(ctx::Dest::Graveyard, card_sdk::abi::ZoneChangeCause::Effect);
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn play_kani(player_id: i32) -> card_sdk::Asked {
    place(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn place_kani(player_id: i32) -> card_sdk::Asked {
    place(player_id)
}

/// The offer's guard, for the no-op proofs (the engine runs it host-side).
#[cfg(kani)]
#[inline(always)]
pub fn can_jump_kani(player_id: i32) -> bool {
    can_jump(player_id)
}

/// The declare's collector -- it may prompt, so it answers a `Declared`.
#[cfg(kani)]
#[inline(always)]
pub fn pick_jump_kani(player_id: i32) -> card_sdk::Declared<i32> {
    pick_jump(player_id)
}

/// The declare's body arm; the caller supplies the answered tile.
#[cfg(kani)]
#[inline(always)]
pub fn jump_kani(player_id: i32, pick: i32) -> card_sdk::Asked {
    jump(player_id, pick)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_pass_kani(player_id: i32) -> card_sdk::Asked {
    on_pass(player_id)
}
