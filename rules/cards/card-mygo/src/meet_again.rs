//! move roll, keep re-rolling movement dice until the total passes the next
//!
//! 规则书（docs/rulebook/cards.json, id `MyGO:若能再次交汇`）:
//! > 若能再次交汇：
//! > [反击]移动掷骰后，且场上有可被经过的玩家时可打出，持续进行移动掷骰直至[经过]下一名玩家（最多掷骰至移动超过原本移动终点的20格以后）。
//!
//! player in the direction of travel.

use bandori_std::ctx::{self, trigger};
use card_sdk::abi::ChainKind;
use card_sdk::CardText;
use card_sdk::{key, para, CardDef, Msg, On};

pub const MEET_AGAIN: CardDef = CardDef::new(
    "MyGO:若能再次交汇",
    &[On::Counteract(
        &[ChainKind::DiceRollResult],
        // TODO(规则书)（场上有可被经过的玩家时可打出）: 「可被经过」 means reachable
        // -- we only require some player ahead, even one further away than the
        // 20-tile cap allows (`next_dist` is not compared with `move.roll + 20`).
        "actor == owner && move.kind != Teleport && move.roll != null && next_dist(owner, move.dir) > 0",
        None,
        // 规则书: 「[反击]移动掷骰后，且场上有可被经过的玩家时可打出」 -- the
        // `diceRollResult` [反击] window (after the move roll, while it can
        // still be reshaped).
        counteract).counter_reason(key!("meet_again_when"))],
).meta(&card_sdk::meta::CardMeta::new()
        .name(r#"若能再次交汇"#)
        .raw_name(r#"若能再次交汇"#)
        .tags(&[r#"反击"#])
        .text(CardText::para(r#"[反击]移动掷骰后，且场上有可被经过的玩家时可打出，持续进行移动掷骰直至[经过]下一名玩家（最多掷骰至移动超过原本移动终点的20格以后）。"#))
        // sheet cell I13
        .fields(&[("group", r#"MyGO!!!!!"#), ("owner", "")]));

/// The smallest either-direction distance to another present seat; `-1` when
/// none. `ctx::nearest(Shortest)` is the candidate set, the sign of `dir`
/// picks the direction.
fn next_dist(player_id: i32, dir: i32) -> i32 {
    let n = ctx::tile_count();
    let pos = ctx::player_pos(player_id);
    if n <= 0 || pos < 0 {
        return -1;
    }
    ctx::nearest(player_id, ctx::DistanceKind::Shortest)
        .into_iter()
        .filter_map(|o| {
            let p = ctx::player_pos(o);
            if p < 0 {
                return None;
            }
            let d = if dir >= 0 {
                ctx::tile_forward(pos, p)
            } else {
                ctx::tile_forward(p, pos)
            };
            (d > 0).then_some(d)
        })
        .min()
        .unwrap_or(-1)
}

fn counteract(player_id: i32) -> card_sdk::Asked {
    // `actor == owner && move.kind != Teleport && move.roll != null &&
    // next_dist(owner, move.dir) > 0` is the condition.
    // 规则书: 「持续进行移动掷骰直至[经过]下一名玩家」
    let Some(mut roll) = trigger::move_roll() else {
        return Ok(());
    };
    let dist = next_dist(player_id, trigger::move_dir());
    // 规则书: 「（最多掷骰至移动超过原本移动终点的20格以后）」 -- the original
    // endpoint is the roll this card answered; re-rolls may push at most 20 past it.
    // TODO(规则书)（最多掷骰至移动超过原本移动终点的20格以后）: the book measures
    // the cap from the original end -- `roll` is the *live* face, already boosted
    // by any roll-adder that resolved earlier in this window.
    let origin_end = roll;
    let cap = origin_end + 20;
    // TODO(规则书)（持续进行移动掷骰直至[经过]下一名玩家）: the book repeats until a
    // pass -- we hard-stop after 30 re-rolls (a 0-rolling table would end short).
    for _ in 0..30 {
        if roll >= dist || roll >= cap {
            break;
        }
        let n = ctx::do_move_roll(player_id)?.max(0);
        roll += n;
        trigger::set_move_roll(roll);
        // 规则书: 「持续进行移动掷骰直至[经过]下一名玩家」 -- each re-roll is logged
        // with the running total and the distance still to go.
        ctx::log(
            player_id,
            &Msg::new(key!("meet_again_reroll"))
                .i("add", n as i64)
                .i("total", roll as i64)
                .i("dist", dist as i64),
        );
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
