//! layer, then either take 2 star stickers and teleport, or roll a pile of d10s.
//!
//! 规则书（docs/rulebook/cards.json, id `PPP:STAR BEAT!`）:
//! > STAR BEAT!：
//! > [STAR BEAT!标记]：下次[结算]后，可选择在[绝对距离]5格以内自己拥有的格子上进行1次盖房。本次盖房机会处理完毕后减少1层；放弃、无合法目标或未实际盖房也减少，不保留该次机会。此状态不是价格减免。
//! > [手]：[使用者]获得1层[STAR BEAT!标记]，然后进入移动阶段并选择以下操作之一：
//! > 1. 获得2个[星星贴纸]，本回合的[主要移动]改为[传送]到(45×“资金数包含5的玩家数量+1”) mod 60格并[结算]；
//! > 2. 本回合的[主要移动]改为移动[投掷](2×“资金数包含5的玩家数量+1”)d10的结果所对应的格数并结算。
//!

use card_sdk::abi::{MoveKind, ZoneChangeCause};
use card_sdk::{ctx, key, Action, CardDef, Msg, On};
use card_sdk::{para, sec, steps, CardText};

pub const STAR_BEAT: CardDef = CardDef::new(
    "PPP:STAR BEAT!",
    &[
        // 规则书: 「下次[结算]后，可选择在[绝对距离]5格以内自己拥有的格子上进行
        // 1次盖房。本次盖房机会处理完毕后减少1层；放弃、无合法目标或未实际盖房也
        // 减少，不保留该次机会。」 -- the chance fires on every settle while a
        // layer is banked, whether or not a legal tile exists; only the carrier
        // copy dispatches it (see `play` / `settle_offer_applies`). The layer is
        // CEL (`slot`); the near-buildable scan (owned ∩ dist ≤ 5 ∩
        // `can_build_on`, affordability re-checked inside `card_offer_build`) is
        // residual and only shapes the offer's pool -- it no longer gates the
        // hook. The slot is per player, so only the first placed copy dispatches
        // it.
        On::Action(Action::SettleAfter("card.placed && (actor == owner && slot('star_beat.layers') > 0)", Some(settle_offer_applies), after_settle)),
        On::Play("", Some(cant_play), play),
    ],
)
    .props(&[(card_sdk::abi::prop::SONG, 1)]).meta(&card_sdk::meta::CardMeta::new()
        .name(r#"STAR BEAT!"#)
        .raw_name(r#"STAR BEAT!"#)
        .tags(&[r#"手"#])
        .text(CardText::of(&[sec(r#""#, &[para(r#"[STAR BEAT!标记]：下次[结算]后，可选择在[绝对距离]5格以内自己拥有的格子上进行1次盖房。本次盖房机会处理完毕后减少1层；放弃、无合法目标或未实际盖房也减少，不保留该次机会。此状态不是价格减免。"#), para(r#"[手]：[使用者]获得1层[STAR BEAT!标记]，然后进入移动阶段并选择以下操作之一："#), steps(&[r#"获得2个[星星贴纸]，本回合的[主要移动]改为[传送]到(45×“资金数包含5的玩家数量+1”) mod 60格并[结算]；"#, r#"本回合的[主要移动]改为移动[投掷](2×“资金数包含5的玩家数量+1”)d10的结果所对应的格数并结算。"#])])]))
        // sheet cell B8
        .fields(&[("group", r#"Poppin' Party"#), ("owner", "")]));

/// 规则书: 「本回合的主要移动改为」 -- both branches replace the main move, so the card is only
/// playable while it is still available.
fn cant_play(player_id: i32) -> Option<Msg> {
    rules_status::move_blocked(player_id)
}

fn money_has_digit5(player_id: i32) -> bool {
    let mut x = ctx::money_of(player_id).unsigned_abs();
    if x == 0 {
        return false;
    }
    // Kani-only: a u32 has at most 10 decimal digits, so cap the scan to give
    // CBMC a loop bound. Production keeps the plain `while x > 0`.
    #[cfg(kani)]
    let mut i = 0u32;
    #[cfg(kani)]
    while i < 10 && x > 0 {
        if x % 10 == 5 {
            return true;
        }
        x /= 10;
        i += 1;
    }
    #[cfg(not(kani))]
    while x > 0 {
        if x % 10 == 5 {
            return true;
        }
        x /= 10;
    }
    false
}

fn play(player_id: i32) -> card_sdk::Asked {
    // 规则书: 「[使用者]获得1层状态…随后减少1层」
    ctx::inc_slot(player_id, "star_beat.layers", 1);
    // 规则书: 「下次结算后可选择在绝对距离5格以内自己拥有的格子上进行一次盖房」 --
    // the card must ride the field as the offer's carrier.
    ctx::set_dest(ctx::Dest::Field, ZoneChangeCause::Play);
    ctx::place_self_to_field(
        player_id,
        "PPP:STAR BEAT!",
        &Msg::new(key!("star_beat_title")),
        ZoneChangeCause::Play,
    );
    // 规则书: 「(45×“资金数包含5的玩家数量+1”) mod 60格」 / 「(2×“资金数包含5的玩家数量+1”)d10」
    let n = (0..ctx::player_count())
        .filter(|&p| !ctx::player_out(p) && money_has_digit5(p))
        .count() as i32;
    let tiles = ctx::tile_count();
    if tiles <= 0 {
        return Ok(());
    }
    let to = (45 * (n + 1)).rem_euclid(tiles);
    let dice = 2 * (n + 1);
    let pick = ctx::ask_choice(
        player_id,
        &Msg::new(key!("star_beat_title")),
        &Msg::new(key!("star_beat_ask")).i("n", n as i64),
        &[
            Msg::new(key!("star_beat_opt_teleport")).tile("tile", to),
            Msg::new(key!("star_beat_opt_move")).i("n", dice as i64),
        ],
    )?;
    if pick == 0 {
        ctx::add_held_by_name(player_id, "星星贴纸", 2, i32::MAX)?;
        ctx::log(
            player_id,
            &Msg::new(key!("star_beat_stickers"))
                .player_id("who", player_id)
                .i("n", 2),
        );
        // The plan names the destination and settles, and `run_planned_move` runs it as the
        // main move.
        if to >= 0 {
            ctx::plan::set_kind(MoveKind::Teleport);
            ctx::plan::set_teleport_to(to);
            ctx::plan::set_settles(true);
            ctx::log(
                player_id,
                &Msg::new(key!("star_beat_moved"))
                    .player_id("who", player_id)
                    .tile("tile", to),
            );
            ctx::run_planned_move(player_id);
        }
    } else {
        // `run_planned_move` rolls the dice and walks; no separate `ctx::roll`.
        ctx::plan::set_base_dice(dice, 10, "（STAR BEAT!）");
        ctx::plan::set_settles(true);
        ctx::run_planned_move(player_id);
    }
    Ok(())
}

/// Owned tiles within 5 -- 「绝对距离5格以内自己拥有的格子」 (the target set).
fn near_owned(player_id: i32) -> alloc::vec::Vec<i32> {
    let pos = ctx::player_pos(player_id);
    ctx::owned_tiles(player_id)
        .into_iter()
        .filter(|&t| ctx::dist(pos, t) <= 5)
        .collect()
}

/// [`near_owned`] narrowed to what can actually be built now. Affordability is
/// deliberately not a gate: accepting the build starts an infallible payment
/// (C-Q78), which raises funds or bankrupts the player. This is the offer's
/// pool only -- an empty pool still runs the settle's decrement.
fn near_buildable(player_id: i32) -> alloc::vec::Vec<i32> {
    near_owned(player_id)
        .into_iter()
        .filter(|&t| ctx::can_build_on(player_id, t))
        .collect()
}

/// Residual guard for [`after_settle`]: this copy carries the chance. The
/// layer slot is per player, so a single placed copy dispatches it -- the first
/// face-up one in placement order; two copies would otherwise consume two
/// layers per settle. No legal tile does not skip it: 「无合法目标…也减少」.
fn settle_offer_applies(player_id: i32) -> bool {
    let me = ctx::self_uid();
    ctx::field_instances(player_id)
        .into_iter()
        // A face-down card runs no hook, so it is no carrier either.
        .find(|(uid, id)| *id == "PPP:STAR BEAT!" && !ctx::is_face_down_at(*uid))
        .is_some_and(|(uid, _)| uid == me)
}

/// 规则书: 「下次[结算]后，可选择…进行1次盖房。本次盖房机会处理完毕后减少1层；
/// 放弃、无合法目标或未实际盖房也减少，不保留该次机会。」
/// Applicability is the entry's condition + `settle_offer_applies`. The
/// decrement is unconditional and lands exactly once: an empty pool, a decline
/// and a completed offer all spend the layer.
fn after_settle(player_id: i32) -> card_sdk::Asked {
    // 「无合法目标…也减少」 -- nothing to offer, but the chance is still spent.
    let pool = near_buildable(player_id);
    if pool.is_empty() {
        ctx::inc_slot(player_id, "star_beat.layers", -1);
        return Ok(());
    }
    // 「可选择」 -- the offer runs its own tile pick over the pool.
    let asked = ctx::ask_yes(
        player_id,
        &Msg::new(key!("star_beat_title")),
        &Msg::new(key!("star_beat_build")),
    )?;
    if asked {
        // 「未实际盖房也减少」 -- the decrement does not wait on the build
        // succeeding, so it is not folded into the offer's own outcome.
        ctx::card_offer_build(player_id, &pool);
    }
    // 「放弃…也减少」 -- taken or declined, the chance is spent.
    ctx::inc_slot(player_id, "star_beat.layers", -1);
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn after_settle_kani(player_id: i32) -> card_sdk::Asked {
    after_settle(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn play_kani(player_id: i32) -> card_sdk::Asked {
    play(player_id)
}
