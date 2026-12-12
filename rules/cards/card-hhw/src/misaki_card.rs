//! move roll, teleport to a rival standing between start and end, then collect 500.
//!
//! 规则书（docs/rulebook/cards.json, id `HHW:（美咲）`）:
//! > （美咲）：
//! > [反击]使用[火罐]进行用于确定移动步数的[投掷]后、[结算]前：可打出此卡，使用所有[火罐]，依次进行以下操作：
//! > 1. 选择1名位于你的[移动起点]与预定[移动终点]之间的玩家，[传送]至那名玩家所在的格子，并进行[结算]。此次[传送]视为你的[主要移动]。
//! > 2. 那格及相邻2格上的所有其他玩家各[支付]你500资金。
//!

use alloc::vec::Vec;

use bandori_std::ctx::{self, trigger};
use card_sdk::abi::{ChainKind, MoveKind};
use card_sdk::CardText;
use card_sdk::{key, para, sec, steps, CardDef, Msg, On};

pub const MISAKI_CARD: CardDef = CardDef::new(
    "HHW:（美咲）",
    &[On::Counteract(
        &[ChainKind::DiceRollResult],
        // 规则书[反击]: 「[结算]前：可打出此卡」 -- the window is the
        // `diceRollResult` timing, after the roll and before the settle.
        // 「使用[火罐]进行用于确定移动步数的[投掷]后」 -- the fire recast stamps the transaction
        // with `roll_source::CHARGE` (the layer-keep die bank), which reaches
        // this Result window as `roll_source == 1`.
        // 规则书: 「位于你的[移动起点]与预定[移动终点]之间」 -- `between(owner) > 0`
        // (there must be a rival to teleport to).
        "actor == owner && roll_source == 1 && between(owner) > 0",
        None,
        counteract).declares_negation().counter_reason(key!("misaki_card_when"))],
).meta(&card_sdk::meta::CardMeta::new()
        .name(r#"unnamed"#)
        .raw_name(r#"[奥泽美咲]unnamed"#)
        .tags(&[r#"反击"#])
        .text(CardText::of(&[sec(r#""#, &[para(r#"[反击]使用[火罐]进行用于确定移动步数的[投掷]后、[结算]前：可打出此卡，使用所有[火罐]，依次进行以下操作："#), steps(&[r#"选择1名位于你的[移动起点]与预定[移动终点]之间的玩家，[传送]至那名玩家所在的格子，并进行[结算]。此次[传送]视为你的[主要移动]。"#, r#"那格及相邻2格上的所有其他玩家各[支付]你500资金。"#])])]))
        // sheet cell F15
        .fields(&[("group", r#"Hello, Happy World!"#), ("owner", r#"奥泽美咲"#)]));

fn between(player_id: i32) -> Vec<i32> {
    // 规则书: 「位于你的[移动起点]与预定[移动终点]之间」 -- the length is the move's
    // effective length (a start override already folded in) and the origin is
    // the move's own `from` tile.
    let roll = trigger::move_effective_steps().abs();
    let start = trigger::move_from();
    let n = ctx::tile_count();
    let backward = trigger::move_dir() < 0;
    // Concrete capacity, no `collect`: the filter's size hint is symbolic and
    // Kani 0.68 then frees a `Vec` whose layout does not match (the same
    // reason `ctx::others` sizes itself concretely).
    let mut list = Vec::with_capacity(4);
    for p in ctx::others(player_id) {
        let fwd = ctx::tile_forward(start, ctx::player_pos(p));
        let d = if backward { (n - fwd) % n } else { fwd };
        // TODO(规则书)（预定[移动终点]）: 「之间」 may exclude the planned end --
        //   we include `d == roll` (the start, d == 0, is excluded), so the
        //   two ends are treated asymmetrically.
        if (1..=roll).contains(&d) {
            list.push(p);
        }
    }
    list
}

fn counteract(player_id: i32) -> card_sdk::Asked {
    // `actor == owner && roll_source == 1 && between(owner) > 0` is the pre.
    let list = between(player_id);
    let who = ctx::ask_player(
        player_id,
        &Msg::new(key!("misaki_card_title")),
        &Msg::new(key!("misaki_card_ask")),
        &list,
    )?;
    let fire = bandori_std::fire::total(player_id);
    if fire > 0 {
        bandori_std::fire::spend(player_id, fire, &Msg::new(key!("misaki_card_pay")))?;
    }
    // 规则书[反击]: 「[传送]至那名玩家所在的格子，并进行[结算]」
    let to = ctx::player_pos(who);
    // 规则书: 「并进行[结算]。此次[传送]视为你的[主要移动]」 -- the teleport replaces the
    // rolled walk: cancel the in-flight walk (`set_cancelled`, the link only),
    // arm the teleport as the main move, and run it now.
    trigger::set_cancelled();
    ctx::plan::set_kind(MoveKind::Teleport);
    ctx::plan::set_teleport_to(to);
    ctx::plan::set_settles(true);
    ctx::plan::set_main_override(true);
    ctx::plan::void_walk();
    let ran = ctx::run_planned_move(player_id);
    ctx::log(
        player_id,
        &Msg::new(key!("misaki_card_moved"))
            .player_id("who", player_id)
            // A ran teleport has already settled, so the chosen destination is the
            // stable fact; a refused one re-arms the outer walk, so log where the
            // piece still is.
            .tile("tile", if ran { to } else { ctx::player_pos(player_id) }),
    );
    if ctx::player_out(player_id) {
        return Ok(());
    }
    let n = ctx::tile_count();
    if n <= 0 {
        return Ok(());
    }
    // TODO(规则书)（那格及相邻2格）: the book can be read as the two tiles adjacent
    //   to 那格 (3 tiles) -- we charge ±2 (5 tiles). OPEN-HHW-NEIGHBOUR.
    for d in -2..=2 {
        let t = (to + d).rem_euclid(n);
        for p in ctx::players_on(t, player_id) {
            ctx::transfer(p, player_id, 500, &Msg::new(key!("misaki_card_pay")))?;
        }
    }
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn counteract_kani(player_id: i32) -> card_sdk::Asked {
    counteract(player_id)
}
