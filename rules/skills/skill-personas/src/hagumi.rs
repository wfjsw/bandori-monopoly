//! `skill:北泽育美:全垒打！`
//!
//! 规则书（skill sheet, 北泽育美, `角色技能`）:
//! > [资源]：
//! > （1）角色持有的[可乐饼]：持有上限10。
//! > 格子上的[可乐饼]属于格子状态；角色持有的[可乐饼]属于资源。从格子拾取时，减少对应数量的格子状态并增加等量角色资源；角色之间转交仍为资源转移。
//! > [自动]：
//! > （1）自己的每个回合开始时在“北泽精肉店”生成1个[可乐饼]。其他角色[经过]格子上的[可乐饼]时，可将其中一个拾取为那名角色持有的资源，并[支付]自己50×X资金；X为那名角色持有的[可乐饼]数量。
//! > （2）角色每拥有1个[可乐饼]，用于确定移动步数的[投掷]额外增加1个1d2。其他角色拥有4个[可乐饼]时，自动移除其所有[可乐饼]并使其获得一层[停留]。
//! > [主动]：
//! > （1）自己[经过]格子上的[可乐饼]时：可将其中任意个拾取为自己持有的资源。如此拾取时，可用其中1个[可乐饼]替换自己场上1个不位于[持续]卡上的其他标记。
//! > （2）自己[经过]其他角色时：可将自己身上的任意个[可乐饼]转移给那名角色。
//! > （3）自己的运营阶段：可使用4个[可乐饼]，自己[获得]1000资金。
//!
//! Sheet 2026-10-17 restores the second paragraph (it was off the sheet on
//! 2026-10-06 and is back). 「可乐饼」 is a tile mark that a passing player takes
//! as a resource: the board holds them, a player collects them. 「持有上限10」 is
//! the collector's cap; 「角色每拥有1个[可乐饼]，用于确定移动步数的[投掷]额外增加1个1d2」
//! is one extra die per croquette, which rides on the plan's dice table.
//!
//! [主动]（2） timing: 「自己[经过]其他角色时」 is the passer's step onto a
//! tile another player stands on (`PassTile`, `SETTLE-STAGES.md` §4 M4 -- the
//! same reading sakiko takes for 「经过其他玩家」), not the end-tile
//! [重叠]. [主动]（3） 「自己的运营阶段」 is the skill button (`On::Play`). [自动]（2）
//! 「其他角色拥有4个[可乐饼]时」 is a standing condition on the held count;
//! held-token writes raise the post-commit `markerChanged` event
//! (`ab-hagumi-held-tokens`), so the sweep is that event's handler -- filtered
//! to the token name and to a holder other than her (`actor != owner`). The
//! turn-end hook remains as the backstop for writes made while a
//! `markerChanged` dispatch is already open (the depth-guarded nested writes).
//!
//! [自动]（1） spawn timing: 「自己的每个回合开始时」 is the owner's turn start,
//! once. The hook is `TurnStart` filtered to `actor == owner`, so it fires on
//! her turn only, not at every player's turn end.

use bandori_std::ctx::{self, trigger};
use card_sdk::abi::{Dice, MarkFilter};
use card_sdk::{key, Action, CardDef, Filter, Msg, On, PlanValue};

/// The mark kind 「可乐饼」 parked on a tile.
const ON_TILE: &str = "可乐饼";
/// A player's collected croquettes -- a counter, not a mark.
const HELD: &str = "可乐饼";

pub const HAGUMI: CardDef = CardDef::new(
    "skill:北泽育美:全垒打！",
    &[
        // 「自己的每个回合开始时在“北泽精肉店”生成1个[可乐饼]」 -- the owner's turn start, once.
        On::Action(Action::TurnStart(
            "card.placed && (actor == owner)",
            None,
            at_turn_start,
        )),
        // 「其他角色拥有4个[可乐饼]时，自动移除其所有[可乐饼]并使其获得一层[停留]」 -- a
        // standing count clause on the post-commit `markerChanged` event: the
        // holder is the raise seat (`actor`), `owner` is her. A write to any
        // other seat's 可乐饼 trips it; her own gain does not.
        On::Action(Action::MarkerChanged(
            "card.placed && (actor != owner && counter_is('可乐饼'))",
            None,
            on_marker_changed,
        )),
        // The sweep's catch-all tick: a held write made while a
        // `markerChanged` dispatch is already open is not re-raised (the
        // depth guard), so the count is re-read once at every turn end.
        On::Action(Action::TurnEnd("card.placed", None, on_turn_end)),
        // 「自己[经过]格子上的[可乐饼]时」 / 「其他角色[经过]格子上的[可乐饼]时」 -- a tile
        // with a croquette is the hook's applicability (`count_marks` is not in
        // the condition vocabulary, so it is the residual guard).
        On::Action(Action::Pass(
            "card.placed",
            Some(on_pass_has_croquette),
            on_pass,
        )),
        // 「自己[经过]其他角色时」 -- the passer's step onto a tile another player
        // stands on (行动阶段 12 [经过]). The other player is read off the tile
        // (`passTile` has no `target`).
        On::Action(Action::PassTile(
            "card.placed && (actor == owner)",
            Some(passing_a_player),
            on_pass_player,
        )),
        // 「自己的运营阶段：可使用4个[可乐饼]，自己[获得]1000资金」 -- the skill button.
        On::Play("", Some(can_cash), cash),
        On::Filter(Filter::DiceRollPlan("card.placed", None, on_plan)),
    ],
)
.rule();

/// Residual guard for 「经过格子上的可乐饼时」 -- `count_marks` stays here
/// (not yet in the condition vocabulary).
fn on_pass_has_croquette(_player_id: i32) -> bool {
    ctx::count_marks(ctx::trigger::tile(), &MarkFilter::any().kind(ON_TILE)) > 0
}

/// Residual guard for 「自己[经过]其他角色时」 -- some other player stands on the
/// tile being stepped on.
fn passing_a_player(player_id: i32) -> bool {
    let t = ctx::trigger::tile();
    t >= 0 && !ctx::players_on(t, player_id).is_empty()
}

/// 「自己的每个回合开始时在“北泽精肉店”生成1个[可乐饼]」 -- the owner's turn start only
/// (`actor == owner`), one fresh row per turn so croquettes accumulate as
/// separate units.
fn at_turn_start(_player_id: i32) -> card_sdk::Asked {
    let t = ctx::tile_named("北泽精肉店");
    if t >= 0 {
        ctx::place_mark(
            t,
            ON_TILE,
            "",
            -1,
            ctx::self_uid(),
            1,
            &Msg::new(key!("hagumi_note")),
            card_sdk::abi::Stack::Fresh,
        );
    }
    Ok(())
}

/// `markerChanged` handler: the raise seat is the new holder. A hook body's
/// `player_id` is the **card owner** (the field walk's seat), not the actor,
/// so the holder comes from the trigger. The condition already filtered out
/// the token name and her own seat; sweep that one holder.
fn on_marker_changed(_player_id: i32) -> card_sdk::Asked {
    sweep_holder(trigger::player_id())
}

/// The standing overflow sweep's catch-all tick, at every turn end. A held
/// write made underneath a `markerChanged` dispatch is not re-raised (the
/// depth guard in `commit_after`), so the count is re-read here once.
fn on_turn_end(_player_id: i32) -> card_sdk::Asked {
    // A hook runs as the raise actor. The skipped seat is the **owner**, not
    // the turn-ender: the clause sweeps 「其他角色」 -- never herself.
    let owner = ctx::instance_owner(ctx::self_uid());
    for p in 0..ctx::player_count() {
        if p == owner || ctx::player_out(p) {
            continue;
        }
        sweep_holder(p)?;
    }
    Ok(())
}

/// [主动]（1）「自己[经过]格子上的[可乐饼]时：可将其中任意个拾取为自己持有的资源」, and
/// [自动]（1）「其他角色[经过]格子上的[可乐饼]时…并[支付]自己50×X资金」. The croquette-on-tile
/// check is the residual guard (`on_pass_has_croquette`).
fn on_pass(player_id: i32) -> card_sdk::Asked {
    let t = ctx::trigger::tile();
    let mover = ctx::trigger::player_id();
    let mine = mover == player_id;
    if !mine {
        // 「其他角色…可以将其转移到自己场上并向你支付50*X资金，X为该角色持有的
        // 可乐饼数量」 -- the pay is to *this* player, the croquette's owner.
        if !ctx::ask_yes(
            mover,
            &Msg::new(key!("hagumi_title")),
            &Msg::new(key!("hagumi_take")).tile("tile", t),
        )? {
            return Ok(());
        }
        let x = ctx::held_count(mover, HELD);
        ctx::transfer(mover, player_id, 50 * x, &Msg::new(key!("hagumi_fee")))?;
    } else {
        // 「你经过…可以将其转移到自己场上（持有上限10）」
        if ctx::held_count(player_id, HELD) >= 10 {
            return Ok(());
        }
        if !ctx::ask_yes(
            player_id,
            &Msg::new(key!("hagumi_title")),
            &Msg::new(key!("hagumi_take")).tile("tile", t),
        )? {
            return Ok(());
        }
    }
    // The croquette moves from the tile to the collector.
    ctx::bump_mark(t, &MarkFilter::any().kind(ON_TILE), -1);
    let who = mover;
    ctx::add_held_by_name(who, HELD, 1, 10)?;
    // 「你将可乐饼转移至自己场上时可用其替换掉一个其他不位于[持续]卡上的标记」 --
    // offered when the collector is this player.
    if mine {
        ctx::log(player_id, &Msg::new(key!("hagumi_got")).tile("tile", t));
    }
    Ok(())
}

/// [主动]（2）「自己[经过]其他角色时：可将自己身上的任意个[可乐饼]转移给那名角色」.
///
/// The text names no number: the exact reading is any number she chooses,
/// including zero (decline the yes/no). The transfer is from her held pool to
/// the other player's, honouring 「持有上限10」 on the recipient.
fn on_pass_player(player_id: i32) -> card_sdk::Asked {
    let t = ctx::trigger::tile();
    let Some(&other) = ctx::players_on(t, player_id).first() else {
        return Ok(());
    };
    let have = ctx::held_count(player_id, HELD);
    if have <= 0 {
        return Ok(());
    }
    if !ctx::ask_yes(
        player_id,
        &Msg::new(key!("hagumi_title")),
        &Msg::new(key!("hagumi_give"))
            .player_id("who", other)
            .tile("tile", t),
    )? {
        return Ok(());
    }
    let room = 10 - ctx::held_count(other, HELD);
    let max = have.min(room).max(0);
    if max <= 0 {
        return Ok(());
    }
    let n = ctx::ask_number(
        player_id,
        &Msg::new(key!("hagumi_title")),
        &Msg::new(key!("hagumi_give_n")).player_id("who", other),
        1,
        max,
    )?;
    if n <= 0 {
        return Ok(());
    }
    ctx::add_held_by_name(player_id, HELD, -n, 10)?;
    ctx::add_held_by_name(other, HELD, n, 10)?;
    ctx::log(
        player_id,
        &Msg::new(key!("hagumi_given"))
            .player_id("who", other)
            .i("n", n as i64),
    );
    Ok(())
}

/// 「自己的运营阶段：可使用4个[可乐饼]，自己[获得]1000资金」 -- the skill button's gate.
fn can_cash(player_id: i32) -> Option<Msg> {
    if bandori_std::ctx::skill_blocked(player_id, "") {
        return Some(Msg::new(key!("skill_blocked")));
    }
    if ctx::held_count(player_id, HELD) < 4 {
        return Some(Msg::new(key!("hagumi_no_croquette")));
    }
    None
}

/// [主动]（3）「可使用4个[可乐饼]」 -- a counter spend, not money. 1000 is already
/// a multiple of 10 (money rounds once after every add/mul).
fn cash(player_id: i32) -> card_sdk::Asked {
    if ctx::held_count(player_id, HELD) < 4 {
        return Ok(());
    }
    ctx::add_held_by_name(player_id, HELD, -4, 10)?;
    ctx::gain(player_id, 1000, &Msg::new(key!("hagumi_cash")))?;
    Ok(())
}

/// 「其他角色拥有4个[可乐饼]时，自动移除其所有[可乐饼]并使其获得一层[停留]」 -- automatic, no
/// choice: a holder at 4+ croquettes loses them all and gains one [停留]
/// layer (「一回合」 is the stay layer's own `Tick::TurnEnd` wear-off).
///
/// The write that raised `markerChanged` is already committed; this removal
/// is a nested held write under the raise, so its own `markerChanged` is
/// suppressed by the depth guard and cannot re-enter this handler.
fn sweep_holder(p: i32) -> card_sdk::Asked {
    let n = ctx::held_count(p, HELD);
    if n < 4 {
        return Ok(());
    }
    // 效果适用: one entry naming the clause, who, and the outcome, before
    // the removal / stay land.
    ctx::log(
        p,
        &Msg::new(key!("hagumi_overflow"))
            .player_id("who", p)
            .i("n", n as i64),
    );
    ctx::add_held_by_name(p, HELD, -n, 10)?;
    rules_status::stay::add(p, 1);
    Ok(())
}

/// 「角色每拥有1个[可乐饼]，用于确定移动步数的[投掷]额外增加1个1d2」 -- one extra d2 per croquette.
/// The host folds `extra` via `add_extra_dice`, so a single `(n, 2)` pair is the
/// same dice pool as the old `n` one-die calls.
fn on_plan(player_id: i32, mut v: PlanValue) -> PlanValue {
    let n = ctx::held_count(player_id, HELD);
    if n > 0 {
        v.extra = Some(Dice { count: n, sides: 2 });
    }
    v
}

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn at_turn_start_kani(player_id: i32) -> card_sdk::Asked {
    at_turn_start(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_turn_end_kani(player_id: i32) -> card_sdk::Asked {
    on_turn_end(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_pass_kani(player_id: i32) -> card_sdk::Asked {
    on_pass(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_pass_player_kani(player_id: i32) -> card_sdk::Asked {
    on_pass_player(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn cash_kani(player_id: i32) -> card_sdk::Asked {
    cash(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_plan_kani(player_id: i32, v: card_sdk::PlanValue) -> card_sdk::PlanValue {
    on_plan(player_id, v)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_marker_changed_kani(player_id: i32) -> card_sdk::Asked {
    on_marker_changed(player_id)
}
