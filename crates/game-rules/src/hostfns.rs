//! Backend-neutral `ruleset` host import bodies.
//!
//! Extracted once from `host.rs`'s `build_linker` closures and maintained by
//! hand since. Every import is a plain function over [`HostCtx`]; the sandbox
//! linker (`host.rs`) and the native backend (`rules-native`) both call these,
//! so the two cannot drift in behaviour -- only in the memory / fuel plumbing
//! behind `HostCtx`.
//!
//! Errors are [`HostError`] (not the wasm engine's `Error`) so this module has
//! no wasmi/wasmtime dependency; each backend converts at its boundary.

use card_sdk::abi::{self, export, OnKind, PromptKind, ZoneChangeCause};

use crate::host::{
    engine_msg, CallOut, HostCtx, HostError, HostRequest, HostState, Prompt, PromptOption,
    RulesHandle, MAX_NESTING,
};
use crate::world::CardWorld;
use crate::{AbKind, Msg};

/// `-1`: the entry ran but named no destination (the `wasm_rules` sentinel).
const DEST_UNSET: i32 = -1;

/// Decode a guest `Msg` (ABI v5: every text parameter is a `postcard` `Msg`).
pub fn guest_msg<C: HostCtx>(c: &mut C, ptr: i32, len: i32) -> Result<Msg, HostError> {
    let bytes = c.read_guest(ptr, len)?;
    let m: card_sdk::msg::Msg = postcard::from_bytes(&bytes)
        .map_err(|_| HostError::trap("guest message is not Msg postcard"))?;
    Ok(engine_msg(m))
}

/// Decode a guest UTF-8 string.
pub fn guest_str<C: HostCtx>(c: &mut C, ptr: i32, len: i32) -> Result<String, HostError> {
    let bytes = c.read_guest(ptr, len)?;
    String::from_utf8(bytes).map_err(|_| HostError::trap("guest string is not UTF-8"))
}

/// The abnormal-move counteraction gate, from inside a card run (see `host.rs`).
pub fn abnormal_gate<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    kind: AbKind,
) -> Result<bool, HostError> {
    let v = crate::inline::request_or_pause(
        c,
        HostRequest::Gate { player_id, kind },
        crate::inline::Pause::Trap,
    )?;
    Ok(v != 0)
}

/// `ctx::roll` -- windowed roll (the default). Raises the 「掷骰结算前」 [反击]
/// window on the face. `purpose` is a `card_sdk::abi::RollPurpose` wire code
/// (0 = Effect `count`d`sides`, 1 = Move plan tables); `source` is a
/// `roll_source` code. Pause shape is [`crate::inline::Pause::Sentinel`] so the
/// guest's `asked()` sees `Err(Prompt)`.
pub fn roll<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    count: i32,
    sides: i32,
    purpose: i32,
    source: i32,
) -> Result<i32, HostError> {
    let req = HostRequest::Roll {
        player_id,
        count,
        sides,
        purpose,
        source,
        window: true,
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
}

/// `ctx::roll_direct` -- roll without the [反击] window. The face is final as
/// cast; still one `"dice"` event. Same pause shape as [`roll`].
pub fn roll_direct<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    count: i32,
    sides: i32,
    purpose: i32,
    source: i32,
) -> Result<i32, HostError> {
    let req = HostRequest::Roll {
        player_id,
        count,
        sides,
        purpose,
        source,
        window: false,
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
}

/// `ctx::set_move_settle_answer` -- arm `player_id`'s 「是否触发结算」 answer.
/// The seat is explicit: on a cross-player forced move the trigger's
/// `player_id` is the declarer, while the answer belongs to the mover.
pub fn set_move_settle_answer<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    answer: i32,
) -> Result<(), HostError> {
    c.st_mut()
        .w()
        .set_move_settle_answer(player_id.max(0), answer);
    Ok(())
}

pub fn move_settle_answer<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().move_settle_answer(player_id.max(0)))
}

/// `ctx::set_turn_end_settle_answer` -- the turn-end half for `player_id`.
pub fn set_turn_end_settle_answer<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    answer: i32,
) -> Result<(), HostError> {
    c.st_mut()
        .w()
        .set_turn_end_settle_answer(player_id.max(0), answer);
    Ok(())
}

pub fn turn_end_settle_answer<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().turn_end_settle_answer(player_id.max(0)))
}

/// Encode `v` with postcard into the guest buffer and answer its length (the
/// `turn_rolls` / `field_instances` shape).
fn write_postcard<T: serde::Serialize, C: HostCtx>(
    c: &mut C,
    v: &T,
    buf: i32,
    cap: i32,
    what: &str,
) -> Result<i32, HostError> {
    let bytes =
        postcard::to_allocvec(v).map_err(|e| HostError::trap(format!("{what} encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

/// `ctx::roll_recast` -- one more cast on an open roll transaction, with the
/// transaction's `diceRollBefore` (and `diceRollResult` on a move). Answers the
/// new raw face; the enclosing commit settles the chosen cast.
pub fn roll_recast<C: HostCtx>(c: &mut C, roll_id: i32, source: i32) -> Result<i32, HostError> {
    let req = HostRequest::RollRecast { roll_id, source };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
}

/// `ctx::roll_move` -- a standalone move roll for `player_id` (Doll Garden's
/// victim): its own transaction, the whole Move ladder, the settled face.
pub fn roll_move<C: HostCtx>(c: &mut C, player_id: i32, source: i32) -> Result<i32, HostError> {
    let req = HostRequest::RollMove { player_id, source };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
}

/// `ctx::roll_pick` -- choose a cast; clamped to the cast range.
pub fn roll_pick<C: HostCtx>(c: &mut C, roll_id: i32, index: i32) -> Result<(), HostError> {
    c.st_mut().w().roll_pick(roll_id, index);
    Ok(())
}

/// `ctx::roll_current` -- the innermost open transaction id, `-1` when none.
pub fn roll_current<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().open_roll_id())
}

/// `ctx::roll_face` -- cast `index`'s face, `-1` out of range.
pub fn roll_face<C: HostCtx>(c: &mut C, roll_id: i32, index: i32) -> Result<i32, HostError> {
    // The settled face: what the player sees offered, not the raw throw.
    Ok(c.st()
        .wr()
        .roll_transaction(roll_id)
        .and_then(|r| r.casts.get(index.max(0) as usize))
        .map(|c| c.settled.unwrap_or(c.raw))
        .unwrap_or(-1))
}

/// `ctx::roll_unused_face` -- the face a pick did not take, `-1` when none.
pub fn roll_unused_face<C: HostCtx>(c: &mut C, roll_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().roll_unused_face(roll_id))
}

/// `ctx::roll_rerolled` -- has the transaction more than one cast?
pub fn roll_rerolled<C: HostCtx>(c: &mut C, roll_id: i32) -> Result<i32, HostError> {
    Ok(c.st()
        .wr()
        .roll_transaction(roll_id)
        .map(|r| (r.casts.len() > 1) as i32)
        .unwrap_or(0))
}

/// `ctx::rolls_by_player` -- every face the player has cast this turn.
pub fn rolls_by_player<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let rolls = c.st().wr().rolls_by_player(player_id.max(0));
    write_postcard(c, &rolls, buf, cap, "rolls_by_player")
}

/// The `Trigger.roll` payload (postcard `Option<RollPayload>`), `&[]` outside a
/// roll trigger.
pub fn trigger_roll<C: HostCtx>(c: &mut C, buf: i32, cap: i32) -> Result<i32, HostError> {
    let payload = c
        .st()
        .wr()
        .trigger()
        .roll
        .as_ref()
        .map(|r| card_sdk::abi::RollPayload {
            id: r.id,
            purpose: r.purpose,
            source: r.source,
            rerolled: r.rerolled,
            chosen_index: r.chosen_index,
            unused_face: r.unused_face,
            casts: r
                .casts
                .iter()
                .map(|&(value, source)| card_sdk::abi::TriggerCast { value, source })
                .collect(),
            final_face: r.final_face,
        });
    write_postcard(c, &payload, buf, cap, "trigger_roll")
}

pub fn log<C: HostCtx>(c: &mut C, player_id: i32, p: i32, n: i32) -> Result<(), HostError> {
    let msg = guest_msg(c, p, n)?;
    c.st_mut().w().log(player_id, msg);
    Ok(())
}

pub fn effect<C: HostCtx>(c: &mut C, player_id: i32, p: i32, n: i32) -> Result<(), HostError> {
    let msg = guest_msg(c, p, n)?;
    c.st_mut().w().effect(player_id, msg);
    Ok(())
}

// -- flash (v55) -------------------------------------------------------------

/// `ctx::flash` -- request the activation's flash at this point.
pub fn flash<C: HostCtx>(c: &mut C) -> Result<(), HostError> {
    c.st_mut().w().flash();
    Ok(())
}

/// `ctx::no_flash` -- suppress the activation's flash (runtime decision).
pub fn no_flash<C: HostCtx>(c: &mut C) -> Result<(), HostError> {
    c.st_mut().w().no_flash();
    Ok(())
}

/// `ctx::flash_card` -- proactive "look here" flash of another card.
pub fn flash_card<C: HostCtx>(
    c: &mut C,
    cptr: i32,
    cl: i32,
    p: i32,
    n: i32,
) -> Result<(), HostError> {
    let card_id = guest_str(c, cptr, cl)?;
    let msg = guest_msg(c, p, n)?;
    c.st_mut().w().flash_card(&card_id, msg);
    Ok(())
}

/// `ctx::flash_card_keyed` -- proactive flash with an explicit identity key.
pub fn flash_card_keyed<C: HostCtx>(
    c: &mut C,
    kp: i32,
    kl: i32,
    cptr: i32,
    cl: i32,
    p: i32,
    n: i32,
) -> Result<(), HostError> {
    let key = guest_str(c, kp, kl)?;
    let card_id = guest_str(c, cptr, cl)?;
    let msg = guest_msg(c, p, n)?;
    c.st_mut().w().flash_card_keyed(&key, &card_id, msg);
    Ok(())
}

/// `ctx::flash_tile` -- proactive "look here" flash of a tile.
pub fn flash_tile<C: HostCtx>(c: &mut C, tile: i32, p: i32, n: i32) -> Result<(), HostError> {
    let msg = guest_msg(c, p, n)?;
    c.st_mut().w().flash_tile(tile, msg);
    Ok(())
}

pub fn tile_count<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().tile_count())
}

/// Bind `count` units of the running instance's counter `kind` to `tile`.
/// Returns the mark row's uid (the new row's, or the merged row's), or `-1`
/// when `count <= 0`.
pub fn place_mark<C: HostCtx>(
    c: &mut C,
    tile: i32,
    kp: i32,
    kl: i32,
    cptr: i32,
    cl: i32,
    owner: i32,
    src: i32,
    count: i32,
    stack: i32,
    np: i32,
    nl: i32,
) -> Result<i32, HostError> {
    let kind = guest_str(c, kp, kl)?;
    let category = guest_str(c, cptr, cl)?;
    let note = guest_msg(c, np, nl)?;
    let fresh = stack != 0; // Stack::Fresh = 1
    Ok(c.st_mut()
        .w()
        .place_mark(tile, &kind, &category, owner, src, count, note, fresh))
}

/// Place **one** paired mark spanning tiles `a` and `b` (one row per tile,
/// `partner` cross-linked). Returns 1 on placement, 0 on the atomic refusal
/// (either end already carries a matching mark, any owner).
#[allow(clippy::too_many_arguments)]
pub fn place_mark_pair<C: HostCtx>(
    c: &mut C,
    a: i32,
    b: i32,
    kp: i32,
    kl: i32,
    cptr: i32,
    cl: i32,
    owner: i32,
    src: i32,
    count: i32,
    stack: i32,
    np: i32,
    nl: i32,
) -> Result<i32, HostError> {
    let kind = guest_str(c, kp, kl)?;
    let category = guest_str(c, cptr, cl)?;
    let note = guest_msg(c, np, nl)?;
    let fresh = stack != 0; // Stack::Fresh = 1
    Ok(c.st_mut()
        .w()
        .place_mark_pair(a, b, &kind, &category, owner, src, count, note, fresh) as i32)
}

/// Decode a guest mark filter's postcard bytes. The result owns its
/// `kind` / `category` strings; borrow them out with [`filter_of`].
fn read_filter<C: HostCtx>(
    c: &mut C,
    fp: i32,
    fl: i32,
) -> Result<card_sdk::abi::MarkFilter, HostError> {
    let bytes = c.read_guest(fp, fl)?;
    postcard::from_bytes(&bytes)
        .map_err(|_| HostError::trap("guest mark filter is not MarkFilter postcard"))
}

/// Borrow a decoded guest filter as the engine's [`game_core::state::MarkFilter`].
///
/// **No leak here, and there must not be one.** This is host-side code in a
/// long-lived server process, not a wasm guest whose allocator dies with the
/// module: `Box::leak`ing `kind` / `category` on every mark query grew the host
/// heap without bound. The filter is only needed for the duration of the one
/// engine call it is handed to, so it borrows the decoded postcard strings
/// instead -- `MarkFilter<'a>` already carries that lifetime. Contrast
/// [`card_sdk::rt::leak`], which *does* leak: there the guest is handing the
/// host a buffer the host reads after the call returns.
fn filter_of(f: &card_sdk::abi::MarkFilter) -> game_core::state::MarkFilter<'_> {
    // The guest filter's `-2` means "any"; the host filter uses `None`.
    let any = |v: i32| if v == -2 { None } else { Some(v) };
    game_core::state::MarkFilter {
        kind: &f.kind,
        category: &f.category,
        owner: any(f.owner),
        src: any(f.src),
        instance: any(f.instance),
    }
}

pub fn count_marks_f<C: HostCtx>(c: &mut C, tile: i32, fp: i32, fl: i32) -> Result<i32, HostError> {
    let raw = read_filter(c, fp, fl)?;
    let n = c.st().wr().count_marks(tile, &filter_of(&raw));
    Ok(n)
}

pub fn bump_mark_f<C: HostCtx>(
    c: &mut C,
    tile: i32,
    fp: i32,
    fl: i32,
    delta: i32,
) -> Result<i32, HostError> {
    let raw = read_filter(c, fp, fl)?;
    Ok(c.st_mut().w().bump_mark(tile, &filter_of(&raw), delta))
}

pub fn remove_marks_f<C: HostCtx>(
    c: &mut C,
    tile: i32,
    fp: i32,
    fl: i32,
) -> Result<i32, HostError> {
    let raw = read_filter(c, fp, fl)?;
    Ok(c.st_mut().w().remove_marks(tile, &filter_of(&raw)))
}

pub fn mark_src_at<C: HostCtx>(c: &mut C, tile: i32, fp: i32, fl: i32) -> Result<i32, HostError> {
    let raw = read_filter(c, fp, fl)?;
    Ok(c.st().wr().mark_src_at(tile, &filter_of(&raw)))
}

pub fn mark_instance_at<C: HostCtx>(
    c: &mut C,
    tile: i32,
    fp: i32,
    fl: i32,
) -> Result<i32, HostError> {
    let raw = read_filter(c, fp, fl)?;
    Ok(c.st().wr().mark_instance_at(tile, &filter_of(&raw)))
}

/// Partner tile of the first matching mark on `tile`, or -1.
pub fn mark_partner<C: HostCtx>(c: &mut C, tile: i32, fp: i32, fl: i32) -> Result<i32, HostError> {
    let raw = read_filter(c, fp, fl)?;
    Ok(c.st().wr().mark_partner(tile, &filter_of(&raw)))
}

/// The marked tile of the row at `uid`, or -1 when no such row.
pub fn mark_tile<C: HostCtx>(c: &mut C, uid: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().mark_tile_by_uid(uid))
}

/// Drop the exact mark row at `uid`. Returns 1 when that row was present.
pub fn remove_mark<C: HostCtx>(c: &mut C, uid: i32) -> Result<i32, HostError> {
    Ok(c.st_mut().w().remove_mark_by_uid(uid) as i32)
}

pub fn counter_self<C: HostCtx>(c: &mut C, np: i32, nl: i32) -> Result<i32, HostError> {
    let name = guest_str(c, np, nl)?;
    Ok(c.st().wr().counter(&name))
}

pub fn add_counter_self<C: HostCtx>(
    c: &mut C,
    np: i32,
    nl: i32,
    n: i32,
    max: i32,
) -> Result<i32, HostError> {
    let name = guest_str(c, np, nl)?;
    let r = c.st_mut().w().add_counter(&name, n, max);
    Ok(r)
}

pub fn set_counter_self<C: HostCtx>(c: &mut C, np: i32, nl: i32, n: i32) -> Result<i32, HostError> {
    let name = guest_str(c, np, nl)?;
    Ok(c.st_mut().w().set_counter(&name, n))
}

pub fn counter_at<C: HostCtx>(c: &mut C, uid: i32, np: i32, nl: i32) -> Result<i32, HostError> {
    let name = guest_str(c, np, nl)?;
    Ok(c.st().wr().counter_at(uid, &name))
}

pub fn add_counter_at<C: HostCtx>(
    c: &mut C,
    uid: i32,
    np: i32,
    nl: i32,
    n: i32,
    max: i32,
) -> Result<i32, HostError> {
    let name = guest_str(c, np, nl)?;
    Ok(c.st_mut().w().add_counter_at(uid, &name, n, max))
}

pub fn card_counter<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    cptr: i32,
    cl: i32,
    np: i32,
    nl: i32,
) -> Result<i32, HostError> {
    let card = guest_str(c, cptr, cl)?;
    let name = guest_str(c, np, nl)?;
    Ok(c.st().wr().card_counter(player_id, &card, &name))
}

pub fn add_card_counter<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    cptr: i32,
    cl: i32,
    np: i32,
    nl: i32,
    n: i32,
    max: i32,
) -> Result<i32, HostError> {
    let card = guest_str(c, cptr, cl)?;
    let name = guest_str(c, np, nl)?;
    Ok(c.st_mut()
        .w()
        .add_card_counter(player_id, &card, &name, n, max))
}

pub fn count_held<C: HostCtx>(
    c: &mut C,
    np: i32,
    nl: i32,
    player_id: i32,
) -> Result<i32, HostError> {
    let name = guest_str(c, np, nl)?;
    Ok(c.st().wr().count_held(&name, player_id))
}

pub fn add_held<C: HostCtx>(
    c: &mut C,
    np: i32,
    nl: i32,
    player_id: i32,
    n: i32,
    max: i32,
) -> Result<i32, HostError> {
    let name = guest_str(c, np, nl)?;
    // Marker window (user ruling 2026-10-07): `markerSpend` / `markerGain` open
    // before the counters move. Sentinel pause, as `add_held` did -- the guest
    // wrapper returns `Result<i32, Prompt>` and a cancelled link surfaces there.
    if n != 0 {
        let ok = crate::inline::request_or_pause(
            c,
            crate::HostRequest::Marker {
                player_id,
                name: name.clone(),
                delta: n,
            },
            crate::inline::Pause::Sentinel,
        )?;
        if ok != 1 {
            return Ok(ok);
        }
    }
    Ok(c.st_mut().w().add_held(&name, player_id, n, max))
}

pub fn count_held_name<C: HostCtx>(
    c: &mut C,
    np: i32,
    nl: i32,
    player_id: i32,
) -> Result<i32, HostError> {
    let name = guest_str(c, np, nl)?;
    Ok(c.st().wr().count_held_name(&name, player_id))
}

pub fn set_held_name<C: HostCtx>(
    c: &mut C,
    np: i32,
    nl: i32,
    player_id: i32,
    v: i32,
    max: i32,
    instance: i32,
) -> Result<(), HostError> {
    let name = guest_str(c, np, nl)?;
    c.st_mut()
        .w()
        .set_held_name(&name, player_id, v, max, instance);
    Ok(())
}

/// Live ceiling stored on the held row (`0` = uncapped / undeclared).
pub fn held_max<C: HostCtx>(c: &mut C, np: i32, nl: i32, player_id: i32) -> Result<i32, HostError> {
    let name = guest_str(c, np, nl)?;
    Ok(c.st().wr().held_max(player_id, &name))
}

pub fn move_units<C: HostCtx>(
    c: &mut C,
    np: i32,
    nl: i32,
    from_tile: i32,
    from_player: i32,
    to_tile: i32,
    to_player: i32,
    n: i32,
) -> Result<i32, HostError> {
    let name = guest_str(c, np, nl)?;
    Ok(c.st_mut()
        .w()
        .move_units(&name, from_tile, from_player, to_tile, to_player, n))
}

pub fn self_uid<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    let v = c.st().wr().self_uid();
    Ok(v)
}

pub fn money<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    let v = c.st().wr().money(player_id);
    Ok(v)
}

pub fn gain<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    amount: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let src = guest_msg(c, p, n)?;
    // A card-driven gain runs the same `Money` pipeline as a payment --
    // print (game -> player) -- so PaySplitAdd / PaySplitChoose / the `effect`
    // counteraction window all see it. The pause/resume is the same as `pay`:
    // the engine answers with the amount that actually moved.
    {
        let req = HostRequest::Pay {
            from: -1,
            to: player_id,
            amount,
            src: Some(src),
            runs_total_stage: true,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
    }
}

pub fn gain_typed<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    amount: i32,
    tp: i32,
    tl: i32,
    xp: i32,
    xl: i32,
) -> Result<i32, HostError> {
    let typ = guest_str(c, tp, tl)?;
    let text = guest_msg(c, xp, xl)?;
    {
        let req = HostRequest::GainTyped {
            player_id,
            amount,
            typ,
            text: Some(text),
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
    }
}

/// Raw money adjustment (`ctx::adjust_money` / `gain_raw` / `lose_raw`):
/// `money += delta` with a `log.gain` / `log.lose` line and **no** payment
/// pipeline (no `paySplitAdd`, no `effect` window, no `payAfter`). 规则书
/// 「不受其他任何效果影响」 -- the amount moves as-is.
///
/// A **gain** is non-pausing: the inline host may intercept (bot /
/// simulation); otherwise it applies straight to the world copy, like
/// `set_slot`. A **loss** is a 消耗 and pauses: the engine raises the
/// `spendBefore` counteraction window at the full cost before the debit
/// (G02 §2.21, I5), so a counteraction can answer it.
pub fn adjust_money<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    delta: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let src = guest_msg(c, p, n)?;
    let req = HostRequest::AdjustMoney {
        player_id,
        delta,
        src: Some(src.clone()),
    };
    if delta < 0 {
        return crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel);
    }
    if let Some(v) =
        crate::inline::request_or_inline(c, req, game_core::engine::JournalStart::Push)?
    {
        return Ok(v);
    }
    Ok(c.st_mut().w().adjust_money_raw(player_id, delta, src))
}

pub fn pay<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    amount: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let src = guest_msg(c, p, n)?;
    // A card-driven payment is paused so the engine can raise a `pay`
    // trigger (and the counteraction window) before the money moves. The answer is
    // the final amount to move -- 0 cancels the payment outright.
    //
    // The pause is the sentinel **as the return value**, not a trap:
    // `ctx::pay` reads it through `asked()` and hands the card
    // `Err(Prompt)`. Trapping here would tear the stack before the card
    // ever saw a `Result`.
    {
        let req = HostRequest::Pay {
            from: player_id,
            to: -1,
            amount,
            src: Some(src),
            runs_total_stage: true,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
    }
}

pub fn pay_to<C: HostCtx>(
    c: &mut C,
    from: i32,
    to: i32,
    amount: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let src = guest_msg(c, p, n)?;
    {
        let req = HostRequest::Pay {
            from,
            to,
            amount,
            src: Some(src),
            runs_total_stage: true,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
    }
}

/// `pay_command`: the context-carrying payment. `spec` bits 0-3 shape, 4-7
/// kind, 8-11 flags, 12-31 `tile + 1`. Answers a packed receipt.
pub fn pay_command<C: HostCtx>(
    c: &mut C,
    from: i32,
    to: i32,
    amount: i32,
    spec: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let src = guest_msg(c, p, n)?;
    let req = HostRequest::PayCommand {
        from,
        to,
        amount,
        spec,
        src: Some(src),
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
}

pub fn pay_total<C: HostCtx>(
    c: &mut C,
    from: i32,
    to: i32,
    amount: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let src = guest_msg(c, p, n)?;
    {
        let req = HostRequest::PayTotal {
            from,
            to,
            amount,
            src: Some(src),
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
    }
}

pub fn pay_leg<C: HostCtx>(
    c: &mut C,
    from: i32,
    to: i32,
    amount: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let src = guest_msg(c, p, n)?;
    {
        let req = HostRequest::Pay {
            from,
            to,
            amount,
            src: Some(src),
            runs_total_stage: false,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
    }
}

pub fn player_count<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().player_count())
}

pub fn player_out<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().player_out(player_id))
}

pub fn others_count<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().others_count(player_id))
}

pub fn others_at<C: HostCtx>(c: &mut C, player_id: i32, index: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().others_at(player_id, index))
}

pub fn tile_named<C: HostCtx>(c: &mut C, p: i32, n: i32) -> Result<i32, HostError> {
    let name = guest_str(c, p, n)?;
    Ok(c.st().wr().tile_named(&name))
}

pub fn tile_owner<C: HostCtx>(c: &mut C, tile: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().tile_owner(tile))
}

/// Add a co-holder to `tile`'s deed (「视为同时拥有」); answers whether it was
/// added.
pub fn add_co_owner<C: HostCtx>(c: &mut C, tile: i32, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st_mut().w().add_co_owner(tile, player_id) as i32)
}

pub fn is_co_owner<C: HostCtx>(c: &mut C, tile: i32, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().is_co_owner(tile, player_id) as i32)
}

pub fn owns_tile<C: HostCtx>(c: &mut C, tile: i32, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().owns_tile(tile, player_id) as i32)
}

pub fn mortgaged_for<C: HostCtx>(c: &mut C, tile: i32, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().mortgaged_for(tile, player_id) as i32)
}

pub fn player_pos<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().player_pos(player_id))
}

pub fn tile_steps_ahead<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    steps: i32,
) -> Result<i32, HostError> {
    Ok(c.st().wr().tile_steps_ahead(player_id, steps))
}

pub fn rent_of<C: HostCtx>(c: &mut C, tile: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().rent_of(tile))
}

pub fn buy_price<C: HostCtx>(c: &mut C, tile: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().buy_price(tile))
}

pub fn build_cost<C: HostCtx>(c: &mut C, tile: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().build_cost(tile))
}

pub fn build_price<C: HostCtx>(c: &mut C, tile: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().build_price(tile))
}

pub fn build_cost_percent<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().build_cost_percent())
}

pub fn build_discount<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().build_discount())
}

pub fn tile_buildable<C: HostCtx>(c: &mut C, player_id: i32, tile: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().tile_buildable(player_id, tile) as i32)
}

pub fn tile_at<C: HostCtx>(c: &mut C, position: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().tile_standing_at(position))
}

pub fn position_of_tile<C: HostCtx>(c: &mut C, tile: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().position_of_tile(tile))
}

pub fn tile_extra_count<C: HostCtx>(c: &mut C, tile: i32) -> Result<i32, HostError> {
    let v = c.st().wr().tile_extra_count(tile);
    Ok(v)
}

pub fn mortgage_value<C: HostCtx>(c: &mut C, tile: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().mortgage_value(tile))
}

pub fn owned_count<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().owned_count(player_id))
}

pub fn owned_at<C: HostCtx>(c: &mut C, player_id: i32, index: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().owned_at(player_id, index))
}

/// `tile_is(tile, kind_ptr, kind_len) -> i32` -- data kind by wire spelling.
/// Generic kind probe by ruleset tile-kind spelling.
pub fn tile_is<C: HostCtx>(c: &mut C, tile: i32, kp: i32, kl: i32) -> Result<i32, HostError> {
    let kind = guest_str(c, kp, kl)?;
    Ok(c.st().wr().tile_is(tile, &kind) as i32)
}

/// `tile_attr(tile, attr_ptr, attr_len) -> i32` -- generic field read.
/// Replaces the attr family of `tile_group` / `tile_price` (those remain as
/// sugar). `kind` / `color` strings are `tile_is` / future string attrs.
pub fn tile_attr<C: HostCtx>(c: &mut C, tile: i32, ap: i32, al: i32) -> Result<i32, HostError> {
    let attr = guest_str(c, ap, al)?;
    Ok(c.st().wr().tile_attr(tile, &attr))
}

/// `tile_in(player_id, tile, class_ptr, class_len) -> i32` -- class membership.
/// Generic class probe by ruleset class-name binding.
pub fn tile_in<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    tile: i32,
    cptr: i32,
    cl: i32,
) -> Result<i32, HostError> {
    let class = guest_str(c, cptr, cl)?;
    let v = c.st().wr().tile_in(player_id, tile, &class) as i32;
    Ok(v)
}

pub fn paid_in_settle<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().paid_in_settle())
}

pub fn turn_rolls<C: HostCtx>(c: &mut C, buf: i32, cap: i32) -> Result<i32, HostError> {
    let rolls = c.st().wr().turn_rolls();
    let bytes = postcard::to_allocvec(&rolls)
        .map_err(|e| HostError::trap(format!("turn_rolls encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

pub fn field_instances<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let inst = c.st().wr().field_instances(player_id);
    let bytes = postcard::to_allocvec(&inst)
        .map_err(|e| HostError::trap(format!("field_instances encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

/// `ctx::unplace_at` -- the leave writer (`zoneLeft` runs before the row
/// moves). `Pause::Trap`: the window may prompt.
pub fn unplace_at<C: HostCtx>(
    c: &mut C,
    uid: i32,
    destination: i32,
    cause: i32,
) -> Result<i32, HostError> {
    let req = HostRequest::Leave {
        uid,
        destination,
        to: -1,
        cause,
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
}

/// The zone family's plain reads and writes.
pub fn zone_of<C: HostCtx>(c: &mut C, uid: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().zone_of(uid))
}

pub fn attachment_host<C: HostCtx>(c: &mut C, uid: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().attachment_host(uid))
}

/// Write a `Vec<i32>` as LE `i32`s; answers the byte length.
fn write_uid_list<C: HostCtx>(
    c: &mut C,
    list: Vec<i32>,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let mut bytes = Vec::with_capacity(list.len() * 4);
    for v in list {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

pub fn attached_cards<C: HostCtx>(
    c: &mut C,
    host: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let list = c.st().wr().attached_cards(host);
    write_uid_list(c, list, buf, cap)
}

pub fn created_cards<C: HostCtx>(
    c: &mut C,
    creator: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let list = c.st().wr().created_cards(creator);
    write_uid_list(c, list, buf, cap)
}

pub fn earliest_owned_tile<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    let r = c.st().wr().earliest_owned_tile(player_id);
    Ok(r)
}

pub fn instance_owner<C: HostCtx>(c: &mut C, uid: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().instance_owner(uid))
}

pub fn set_instance_owner<C: HostCtx>(c: &mut C, uid: i32, owner: i32) -> Result<i32, HostError> {
    Ok(c.st_mut().w().set_instance_owner(uid, owner) as i32)
}

pub fn set_created_by_at<C: HostCtx>(c: &mut C, uid: i32, creator: i32) -> Result<i32, HostError> {
    Ok(c.st_mut().w().set_created_by_at(uid, creator) as i32)
}

pub fn set_ineffective_at<C: HostCtx>(c: &mut C, uid: i32, on: i32) -> Result<i32, HostError> {
    Ok(c.st_mut().w().set_ineffective_at(uid, on != 0) as i32)
}

pub fn is_ineffective_at<C: HostCtx>(c: &mut C, uid: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().is_ineffective_at(uid) as i32)
}

/// `ctx::attach_card` -- files a fresh instance on `host`.
pub fn attach_card<C: HostCtx>(
    c: &mut C,
    host: i32,
    p: i32,
    n: i32,
    cause: i32,
    face_down: i32,
) -> Result<i32, HostError> {
    let card = guest_str(c, p, n)?;
    // The caller's **seat**, not the host's instance uid: the hand copy is in
    // the caller's hand (Here the world holds its target's card, and the
    // attach call runs in that target's draw hook, so the frame's `by` is the
    // right seat). Falls back to the host's owner outside a body.
    let caller = c
        .st()
        .invoke_frames
        .last()
        .map_or_else(|| c.st().wr().instance_owner(host), |frame| frame.by);
    // A live instance of the name is re-parented instead of a pile copy being
    // filed. The guest's own world holds the same view, so read it before the
    // pause: the pile copy, when there is one, is consumed.
    let live_copy = c.st().wr().live_instance_of(caller, &card, host);
    let req = HostRequest::Attach {
        host,
        card: card.clone(),
        cause,
        face_down,
    };
    let uid = crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)?;
    if card.starts_with("tile:") {
        eprintln!(
            "ATTACH caller={caller} card={card} host={host} live={live_copy:?} uid={uid} by={:?}",
            c.st().invoke_frames.last().map(|f| f.by)
        );
    }
    if uid >= 0 && live_copy.is_none() {
        // The routine removed the pile copy on the live world. Take it out of
        // the body's own view too, or the committed world would keep it in
        // the hand beside the attachment. (On a pausing pass the view is
        // discarded with the pass, so only the consuming pass matters.)
        c.st_mut().w().take_from_hand(caller, &card);
    }
    Ok(uid)
}

pub fn detach_card<C: HostCtx>(
    c: &mut C,
    uid: i32,
    destination: i32,
    cause: i32,
) -> Result<i32, HostError> {
    let req = HostRequest::Detach {
        uid,
        destination,
        cause,
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
}

pub fn rehome_card<C: HostCtx>(c: &mut C, tile: i32, owner: i32) -> Result<i32, HostError> {
    let req = HostRequest::Rehome { tile, owner };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
}

pub fn play_hand_card<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let card = guest_str(c, p, n)?;
    let req = HostRequest::PlayHand { player_id, card };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
}

/// The `Trigger.zone` payload (postcard `Option<ZoneChange>`), `&[]` outside
/// the zone family.
pub fn trigger_zone<C: HostCtx>(c: &mut C, buf: i32, cap: i32) -> Result<i32, HostError> {
    let payload = c.st().wr().trigger().zone;
    write_postcard(c, &payload, buf, cap, "trigger_zone")
}

/// The `PlayOutcome` code, `-1` outside `card` / `cardAfter`.
pub fn trig_play_outcome<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st()
        .wr()
        .trigger()
        .play_outcome
        .map_or(-1, |v| v.as_i32()))
}

/// The `OutCause` code, `-1` outside `beforeOut`.
pub fn trig_out_cause<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().out_cause.map_or(-1, |v| v.as_i32()))
}

pub fn tile_of<C: HostCtx>(c: &mut C, uid: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().tile_at(uid))
}

pub fn set_tile_at<C: HostCtx>(c: &mut C, uid: i32, tile: i32) -> Result<i32, HostError> {
    Ok(c.st_mut().w().set_tile_at(uid, tile) as i32)
}

pub fn is_own_placement<C: HostCtx>(c: &mut C, uid: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().is_own_placement(uid) as i32)
}

pub fn is_face_down_at<C: HostCtx>(c: &mut C, uid: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().is_face_down_at(uid) as i32)
}

pub fn set_face_down_at<C: HostCtx>(
    c: &mut C,
    uid: i32,
    on: i32,
    cause: i32,
) -> Result<i32, HostError> {
    let req = HostRequest::Flip {
        uid,
        face_down: on,
        cause,
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
}

pub fn is_immune_at<C: HostCtx>(c: &mut C, uid: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().is_immune_at(uid) as i32)
}

pub fn set_immune_at<C: HostCtx>(c: &mut C, uid: i32, on: i32) -> Result<i32, HostError> {
    Ok(c.st_mut().w().set_immune_at(uid, on != 0) as i32)
}

/// Causer-aware immunity: `immune`, or the except-owner flavour when `by` is
/// not the instance's owner.
pub fn is_immune_from_at<C: HostCtx>(c: &mut C, uid: i32, by: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().is_immune_from_at(uid, by) as i32)
}

pub fn set_build_discount<C: HostCtx>(c: &mut C, n: i32, layers: i32) -> Result<(), HostError> {
    c.st_mut().w().set_build_discount(n, layers);
    Ok(())
}

pub fn set_build_cost_pct<C: HostCtx>(c: &mut C, pct: i32) -> Result<(), HostError> {
    c.st_mut().w().set_build_cost_pct(pct);
    Ok(())
}

pub fn turn_start_pos<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().turn_start_pos(player_id))
}

pub fn turn_snapshot<C: HostCtx>(c: &mut C, player_id: i32, buf: i32) -> Result<i32, HostError> {
    let snap = c.st().wr().turn_snapshot(player_id);
    let bytes = postcard::to_allocvec(&snap).unwrap_or_default();
    let n = bytes.len() as i32;
    c.write_guest(buf, &bytes)?;
    Ok(n)
}

pub fn tile_group<C: HostCtx>(c: &mut C, tile: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().tile_group(tile))
}

pub fn tile_price<C: HostCtx>(c: &mut C, tile: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().tile_price(tile))
}

pub fn houses_of<C: HostCtx>(c: &mut C, tile: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().houses_of(tile))
}

pub fn rent_houses_of<C: HostCtx>(c: &mut C, tile: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().rent_houses_of(tile))
}

pub fn set_houses<C: HostCtx>(c: &mut C, tile: i32, n: i32) -> Result<(), HostError> {
    let req = HostRequest::TileWrite {
        operation: crate::host::TileWriteOperation::SetHouses,
        tile,
        value: n,
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)?;
    Ok(())
}

pub fn add_house<C: HostCtx>(c: &mut C, tile: i32, n: i32) -> Result<i32, HostError> {
    let req = HostRequest::TileWrite {
        operation: crate::host::TileWriteOperation::AddHouses,
        tile,
        value: n,
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
}

pub fn mortgaged_of<C: HostCtx>(c: &mut C, tile: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().mortgaged_of(tile))
}

pub fn set_mortgaged<C: HostCtx>(c: &mut C, tile: i32, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_mortgaged(tile, v);
    Ok(())
}

pub fn set_owner<C: HostCtx>(c: &mut C, tile: i32, player_id: i32) -> Result<(), HostError> {
    let req = HostRequest::TileWrite {
        operation: crate::host::TileWriteOperation::SetOwner,
        tile,
        value: player_id,
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)?;
    Ok(())
}

pub fn dist<C: HostCtx>(c: &mut C, a: i32, b: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().dist(a, b))
}

pub fn tile_forward<C: HostCtx>(c: &mut C, a: i32, b: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().tile_forward(a, b))
}

/// `ctx::nearest` -- the nearest other present seat(s) by distance kind,
/// postcard-encoded into the guest buffer.
pub fn nearest<C: HostCtx>(
    c: &mut C,
    by: i32,
    kind: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let list = { c.st().wr().nearest(by, kind) };
    let bytes = postcard::to_allocvec(&list)
        .map_err(|e| HostError::trap(format!("nearest encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

/// `ctx::nearest_with_prop` -- the same set plus every seat holding an
/// instance whose prop `key` equals `by`, the key read from the guest.
pub fn nearest_with_prop<C: HostCtx>(
    c: &mut C,
    by: i32,
    kind: i32,
    kp: i32,
    kl: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let key = guest_str(c, kp, kl)?;
    let list = { c.st().wr().nearest_with_prop(by, kind, Some(&key)) };
    let bytes = postcard::to_allocvec(&list)
        .map_err(|e| HostError::trap(format!("nearest_with_prop encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

pub fn neighbor<C: HostCtx>(c: &mut C, player_id: i32, dir: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().neighbor(player_id, dir))
}

pub fn players_on_count<C: HostCtx>(c: &mut C, tile: i32, except: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().players_on_count(tile, except))
}

pub fn players_on_at<C: HostCtx>(
    c: &mut C,
    tile: i32,
    except: i32,
    index: i32,
) -> Result<i32, HostError> {
    Ok(c.st().wr().players_on_at(tile, except, index))
}

pub fn draw<C: HostCtx>(c: &mut C, player_id: i32, n: i32, flags: i32) -> Result<i32, HostError> {
    let over_hand_limit = flags & abi::draw_flag::OVER_HAND_LIMIT != 0;
    // Negative replies encode draws the engine already applied, including
    // replacements, refill and after-hooks. Guest replay only returns their
    // count; the fresh world copy already contains the resulting piles.
    // Positive replies remain supported by standalone host fixtures.
    fn apply_reply<C: HostCtx>(
        c: &mut C,
        player_id: i32,
        n: i32,
        reply: i32,
        over_hand_limit: bool,
    ) -> i32 {
        if reply < 0 {
            (-(reply + 1)).clamp(0, n.max(0))
        } else {
            let n = reply.clamp(0, n.max(0));
            if over_hand_limit {
                c.st_mut().w().draw_over(player_id, n)
            } else {
                c.st_mut().w().draw(player_id, n)
            }
        }
    }
    let reply = crate::inline::request_or_pause(
        c,
        HostRequest::Draw {
            player_id,
            n,
            over_hand_limit,
        },
        crate::inline::Pause::Sentinel,
    )?;
    if reply == abi::EXIT_NEED_INPUT {
        return Ok(reply);
    }
    Ok(apply_reply(c, player_id, n, reply, over_hand_limit))
}

pub fn draw_event<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    {
        let req = HostRequest::DrawEvent { player_id };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
    }
}

/// Draw the top event attributed to `player_id` at `tile` (`-1` = its current
/// position).
pub fn draw_event_as<C: HostCtx>(c: &mut C, player_id: i32, tile: i32) -> Result<i32, HostError> {
    let req = HostRequest::DrawEventAs { player_id, tile };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
}

/// Suspend the `event` link this hook runs on. Reads the live trigger's
/// mirror and answers 0 without a request on any other kind.
pub fn event_defer<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    let (kind, event, player_id, tile, ordinal) = {
        let t = c.st().wr().trigger();
        (t.kind, t.card.clone(), t.player_id, t.tile, t.ordinal)
    };
    if kind != card_sdk::abi::TriggerKind::Event {
        return Ok(0);
    }
    let Some(event) = event else { return Ok(0) };
    let req = HostRequest::EventDefer {
        event,
        player_id,
        tile,
        ordinal,
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
}

pub fn trig_by_card_instance<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    let v = c.st().wr().trigger().by_card_instance.unwrap_or(-1);
    Ok(v)
}

pub fn trig_settle_facts<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().settle_facts.map_or(0, |f| f.bits()))
}

pub fn trig_settle_paid_value<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st()
        .wr()
        .trigger()
        .settle_facts
        .map_or(0, |f| f.paid_value))
}

pub fn trig_redirected_from<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().redirected_from.unwrap_or(-1))
}

pub fn world_snapshot<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    crate::inline::request_or_pause(
        c,
        HostRequest::WorldSnapshot,
        crate::inline::Pause::Sentinel,
    )
}

pub fn world_restore<C: HostCtx>(c: &mut C, key: i32) -> Result<i32, HostError> {
    let req = HostRequest::WorldRestore { key };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
}

pub fn world_snapshot_drop<C: HostCtx>(c: &mut C, key: i32) -> Result<i32, HostError> {
    let req = HostRequest::WorldSnapshotDrop { key };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
}

pub fn discard_next_fx<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    let req = HostRequest::DiscardNextFx { player_id };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
}

pub fn pay_rent<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    tile: i32,
    half: i32,
) -> Result<i32, HostError> {
    {
        let req = HostRequest::PayRent {
            player_id,
            tile,
            half: half != 0,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
    }
}

/// `charge_rent(payer, tile, milli_scale) -> paid` -- a rent-shaped 「收费」 at
/// `milli_scale` (1000 = ×1.0) of the tile's ordinary-settle rent, outside a
/// full [触发结算] (`ctx::charge_rent`). Answers the amount actually paid
/// (0 = refused / cancelled).
pub fn charge_rent<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    tile: i32,
    milli_scale: i32,
) -> Result<i32, HostError> {
    {
        let req = HostRequest::ChargeRent {
            player_id,
            tile,
            milli_scale,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
    }
}

pub fn offer_buy<C: HostCtx>(c: &mut C, player_id: i32, tile: i32) -> Result<i32, HostError> {
    {
        let req = HostRequest::OfferBuy { player_id, tile };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
    }
}

pub fn offer_force_buy<C: HostCtx>(c: &mut C, player_id: i32, tile: i32) -> Result<i32, HostError> {
    {
        let req = HostRequest::OfferForceBuy { player_id, tile };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
    }
}

pub fn offer_build<C: HostCtx>(c: &mut C, player_id: i32, tile: i32) -> Result<i32, HostError> {
    {
        let req = HostRequest::OfferBuildOne { player_id, tile };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
    }
}

pub fn add_to_dest<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    p: i32,
    n: i32,
    dest: i32,
    counted: i32,
) -> Result<(), HostError> {
    // Field / Banished are not piles; `place_card` / "gone" is the right verb.
    if !matches!(dest, 0 | 1 | 4 | 5 | 6) {
        return Err(HostError::trap(format!(
            "add_to_dest: dest {dest} is not a pile"
        )));
    }
    let card = guest_str(c, p, n)?;
    if card.starts_with("tile:") {
        eprintln!(
            "ADD_TO_DEST seat={} card={} dest={} by={:?}",
            player_id,
            card,
            dest,
            c.st().invoke_frames.last().map(|f| f.by)
        );
    }
    c.st_mut()
        .w()
        .add_to_dest(player_id, &card, dest, counted != 0);
    Ok(())
}

pub fn take_card<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    p: i32,
    n: i32,
    src: i32,
) -> Result<i32, HostError> {
    let src = crate::CardPile::from_i32(src)
        .ok_or_else(|| HostError::trap(format!("bad card pile {src}")))?;
    let id = guest_str(c, p, n)?;
    let r = c.st_mut().w().take_card(player_id, &id, src);
    Ok(r as i32)
}

pub fn cards_in<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    pile: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let pile = crate::CardPile::from_i32(pile)
        .ok_or_else(|| HostError::trap(format!("bad card pile {pile}")))?;
    let list = c.st().wr().cards_in(player_id, pile);
    // Wire format is `postcard::to_allocvec(&Vec<String>)` on purpose: the
    // guest interns on decode (`ctx::decode_name_list`) so the `String` clone
    // is already gone. Batch 3 may re-encode as raw `NameId`s and drop this
    // host alloc too — keep the two sides in lockstep.
    let bytes = postcard::to_allocvec(&list)
        .map_err(|e| HostError::trap(format!("cards_in encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

pub fn to_discard<C: HostCtx>(c: &mut C, player_id: i32, p: i32, n: i32) -> Result<(), HostError> {
    let card = guest_str(c, p, n)?;
    c.st_mut().w().to_discard(player_id, &card);
    Ok(())
}

/// `inspection_begin(looker, owner, count, public) -> held` -- turn up to
/// `count` of `owner`'s deck into a look for `looker`. Answers the held count;
/// each newly turned card raises `inspected` (which may pause). Pause shape is
/// [`crate::inline::Pause::Sentinel`] so the guest's `asked()` sees
/// `Err(Prompt)`; the engine arm is idempotent (adoption, design G11 §5.2).
pub fn inspection_begin<C: HostCtx>(
    c: &mut C,
    looker: i32,
    owner: i32,
    count: i32,
    public: i32,
) -> Result<i32, HostError> {
    let req = HostRequest::InspectionBegin {
        looker,
        owner,
        count,
        public: public != 0,
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
}

/// `inspection_end(player, shuffle) -> released` -- close the caller's
/// innermost look, leftovers back on the deck top (or shuffled in). Never
/// pauses.
pub fn inspection_end<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    shuffle: i32,
) -> Result<i32, HostError> {
    // Applied at once: the SDK wrapper returns a bare `i32`, so a sentinel
    // would be lost unless the body happened to end on this call.
    Ok(c.st_mut().w().inspection_end(player_id, shuffle != 0))
}

/// `reveal_pile(player, pile, reason)` -- publish a pile's ids to the table.
/// Never pauses; touches no pile.
pub fn reveal_pile<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    pile: i32,
    p: i32,
    n: i32,
) -> Result<(), HostError> {
    let pile = crate::CardPile::from_i32(pile)
        .ok_or_else(|| HostError::trap(format!("bad card pile {pile}")))?;
    let reason = guest_msg(c, p, n)?;
    // A reveal is applied immediately: it is a view overlay, not a host
    // request the run must resume from (design G11 §5.6). Routing it through
    // `request_or_pause` lost the sentinel whenever the very next call opened
    // an inspection frame.
    c.st_mut().w().reveal_pile(player_id, pile, reason);
    Ok(())
}

/// `reveal_card(player, card, reason)` -- publish one card id. Never pauses;
/// touches no pile.
pub fn reveal_card<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    cp: i32,
    cl: i32,
    p: i32,
    n: i32,
) -> Result<(), HostError> {
    let card = guest_str(c, cp, cl)?;
    let reason = guest_msg(c, p, n)?;
    c.st_mut().w().reveal_card(player_id, &card, reason);
    Ok(())
}

pub fn hand_count<C: HostCtx>(c: &mut C, player_id: i32, p: i32, n: i32) -> Result<i32, HostError> {
    let card = guest_str(c, p, n)?;
    Ok(c.st().wr().hand_count(player_id, &card))
}

pub fn discard_count<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let card = guest_str(c, p, n)?;
    Ok(c.st().wr().discard_count(player_id, &card))
}

pub fn hand_size<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().hand_size(player_id))
}

pub fn deck_count<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    let n = c.st().wr().deck_count(player_id);
    Ok(n)
}

pub fn discard_size<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().discard_size(player_id))
}

pub fn discard_from_hand<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let card = guest_str(c, p, n)?;
    Ok(c.st_mut().w().discard_from_hand(player_id, &card))
}

pub fn shuffle_into_deck<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    hand: i32,
    discard: i32,
) -> Result<i32, HostError> {
    Ok({
        c.st_mut()
            .w()
            .shuffle_into_deck(player_id, hand != 0, discard != 0)
    })
}

/// Take the run's own instance off play into its leave destination.
pub fn unplace_card<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    let uid = c.st().wr().self_uid();
    let req = HostRequest::Leave {
        uid,
        destination: -1,
        to: -1,
        cause: ZoneChangeCause::Effect.as_i32(),
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
}

pub fn event_expire<C: HostCtx>(
    c: &mut C,
    ip: i32,
    il: i32,
    removed: i32,
) -> Result<(), HostError> {
    let id = guest_str(c, ip, il)?;
    c.st_mut().w().event_expire(&id, removed != 0);
    Ok(())
}

pub fn event_is_active<C: HostCtx>(c: &mut C, ip: i32, il: i32) -> Result<i32, HostError> {
    let id = guest_str(c, ip, il)?;
    Ok(c.st().wr().event_is_active(&id) as i32)
}

pub fn event_deck_push<C: HostCtx>(
    c: &mut C,
    ip: i32,
    il: i32,
    face_down: i32,
) -> Result<(), HostError> {
    let id = guest_str(c, ip, il)?;
    c.st_mut().w().event_deck_push(&id, face_down != 0);
    Ok(())
}

pub fn event_banish<C: HostCtx>(c: &mut C, ip: i32, il: i32) -> Result<(), HostError> {
    let id = guest_str(c, ip, il)?;
    c.st_mut().w().event_banish(&id);
    Ok(())
}

pub fn placed_cards<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let names = c.st().wr().placed_cards(player_id);
    let bytes = postcard::to_allocvec(&names)
        .map_err(|e| HostError::trap(format!("placed_cards encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

pub fn card_text_mentions<C: HostCtx>(
    c: &mut C,
    cptr: i32,
    cl: i32,
    np: i32,
    nl: i32,
) -> Result<i32, HostError> {
    let card = guest_str(c, cptr, cl)?;
    let needle = guest_str(c, np, nl)?;
    Ok(c.st().wr().card_text_mentions(&card, &needle) as i32)
}

/// One declared static property of the card rule `id` (`CardDef::props`);
/// `0` when the card does not declare it. The generic guest face of
/// `CardRules::card_prop` / `Ruleset::card_prop`.
pub fn card_prop<C: HostCtx>(
    c: &mut C,
    ip: i32,
    il: i32,
    kp: i32,
    kl: i32,
) -> Result<i32, HostError> {
    let id = guest_str(c, ip, il)?;
    let key = guest_str(c, kp, kl)?;
    let rules = c
        .st()
        .rules
        .clone()
        .ok_or_else(|| HostError::trap("card_prop unavailable here"))?;
    Ok(rules.card_prop(&id, &key))
}

/// Is card rule `id` **derived** (`CardMeta::derived`, EVENT-04)? The
/// 「非衍生」 filters read this instead of a hand-copied id table.
pub fn card_derived<C: HostCtx>(c: &mut C, ip: i32, il: i32) -> Result<i32, HostError> {
    let id = guest_str(c, ip, il)?;
    let rules = c
        .st()
        .rules
        .clone()
        .ok_or_else(|| HostError::trap("card_derived unavailable here"))?;
    Ok(rules.card_derived(&id) as i32)
}

/// Every **event** card id (`event:` prefix) in manifest order, postcard
/// `Vec<String>` into the guest buffer (EVENT-04). The event pool a 「从所有
/// 事件中选择」 body offers, paired with [`card_derived`] for the 「非衍生」
/// filter. Ids keep the manifest `event:` prefix; the deck spells them bare,
/// so a caller banishing one strips it.
pub fn event_card_ids<C: HostCtx>(c: &mut C, buf: i32, cap: i32) -> Result<i32, HostError> {
    let rules = c
        .st()
        .rules
        .clone()
        .ok_or_else(|| HostError::trap("event_card_ids unavailable here"))?;
    let mut ids: Vec<String> = Vec::new();
    let mut i = 0;
    while let Some(card) = rules.card(i) {
        if card.id.starts_with("event:") {
            ids.push(card.id.clone());
        }
        i += 1;
    }
    let bytes = postcard::to_allocvec(&ids)
        .map_err(|e| HostError::trap(format!("event_card_ids encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

pub fn is_placed<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().is_placed())
}

pub fn self_tile<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().self_tile())
}

pub fn self_position<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().self_position())
}

pub fn set_self_tile<C: HostCtx>(c: &mut C, tile: i32) -> Result<i32, HostError> {
    Ok(c.st_mut().w().set_self_tile(tile) as i32)
}

pub fn self_face_down<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().self_face_down() as i32)
}

pub fn set_self_face_down<C: HostCtx>(c: &mut C, on: i32, cause: i32) -> Result<i32, HostError> {
    let uid = c.st().wr().self_uid();
    let req = HostRequest::Flip {
        uid,
        face_down: on,
        cause,
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
}

pub fn self_immune<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().self_immune() as i32)
}

pub fn set_self_immune<C: HostCtx>(c: &mut C, on: i32) -> Result<i32, HostError> {
    Ok(c.st_mut().w().set_self_immune(on != 0) as i32)
}

pub fn set_self_immune_except_owner<C: HostCtx>(c: &mut C, on: i32) -> Result<i32, HostError> {
    Ok(c.st_mut().w().set_self_immune_except_owner(on != 0) as i32)
}

pub fn self_prop<C: HostCtx>(c: &mut C, kp: i32, kl: i32) -> Result<i32, HostError> {
    let key = guest_str(c, kp, kl)?;
    Ok(c.st().wr().self_prop(&key))
}

pub fn set_self_prop<C: HostCtx>(c: &mut C, kp: i32, kl: i32, v: i32) -> Result<i32, HostError> {
    let key = guest_str(c, kp, kl)?;
    Ok(c.st_mut().w().set_self_prop(&key, v))
}

pub fn tile_prop<C: HostCtx>(c: &mut C, tile: i32, kp: i32, kl: i32) -> Result<i32, HostError> {
    let key = guest_str(c, kp, kl)?;
    Ok(c.st().wr().tile_prop(tile, &key))
}

pub fn set_tile_prop<C: HostCtx>(
    c: &mut C,
    tile: i32,
    kp: i32,
    kl: i32,
    v: i32,
) -> Result<i32, HostError> {
    let key = guest_str(c, kp, kl)?;
    Ok(c.st_mut().w().set_tile_prop(tile, &key, v))
}

/// ABI-12: the tri-state [`tile_prop`] presence read.
pub fn tile_prop_state<C: HostCtx>(
    c: &mut C,
    tile: i32,
    kp: i32,
    kl: i32,
) -> Result<i32, HostError> {
    let key = guest_str(c, kp, kl)?;
    Ok(c.st().wr().tile_prop_state(tile, &key))
}

pub fn prop_at<C: HostCtx>(c: &mut C, uid: i32, kp: i32, kl: i32) -> Result<i32, HostError> {
    let key = guest_str(c, kp, kl)?;
    Ok(c.st().wr().prop_at(uid, &key))
}

pub fn set_prop_at<C: HostCtx>(
    c: &mut C,
    uid: i32,
    kp: i32,
    kl: i32,
    v: i32,
) -> Result<i32, HostError> {
    let key = guest_str(c, kp, kl)?;
    Ok(c.st_mut().w().set_prop_at(uid, &key, v))
}

pub fn state_get<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    p: i32,
    n: i32,
    field: i32,
) -> Result<i32, HostError> {
    let key = guest_str(c, p, n)?;
    let out = match field {
        // Legacy MIN column: no longer stored, but old guests still read it.
        1 => 0,
        2 => c.st().wr().state_max(player_id, &key),
        3 => match c.st().wr().state_expires(player_id, &key) {
            None => 0,
            Some(game_core::state::Tick::TurnStart) => 1,
            Some(game_core::state::Tick::TurnEnd) => 2,
        },
        4 => c.st().wr().state_var(player_id, &key).flags as i32,
        _ => c.st_mut().wr().state_get(player_id, &key),
    };
    Ok(out)
}

pub fn state_set<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    p: i32,
    n: i32,
    field: i32,
    v: i32,
) -> Result<i32, HostError> {
    let key = guest_str(c, p, n)?;
    Ok(match field {
        // Legacy MIN writes are accepted but no longer have storage.
        1 => v,
        2 => {
            c.st_mut().w().state_set_max(player_id, &key, v);
            v
        }
        3 => {
            let e = match v {
                1 => Some(game_core::state::Tick::TurnStart),
                2 => Some(game_core::state::Tick::TurnEnd),
                _ => None,
            };
            c.st_mut().w().state_set_expires(player_id, &key, e);
            v
        }
        4 => {
            c.st_mut().w().state_set_flags(player_id, &key, v as u8);
            v
        }
        _ => c.st_mut().w().state_set(player_id, &key, v),
    })
}

pub fn state_add<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    p: i32,
    n: i32,
    delta: i32,
) -> Result<i32, HostError> {
    let key = guest_str(c, p, n)?;
    Ok(c.st_mut().w().state_add(player_id, &key, delta))
}

/// One guest-declared batch: full state rows for this seat, props for the
/// instance current at entry, and that uid. Values follow request order.
pub fn prefetch<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    req_ptr: i32,
    req_len: i32,
    out_ptr: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let bytes = c.read_guest(req_ptr, req_len)?;
    let request: abi::PrefetchRequest = postcard::from_bytes(&bytes)
        .map_err(|_| HostError::trap("guest prefetch request is not postcard"))?;
    let uid = c.st().wr().self_uid();
    let state = request
        .state
        .iter()
        .map(|key| {
            let v = c.st().wr().state_var(player_id, key);
            abi::PrefetchState {
                value: v.value,
                max: v.max,
                expires: match v.expires {
                    None => 0,
                    Some(game_core::state::Tick::TurnStart) => 1,
                    Some(game_core::state::Tick::TurnEnd) => 2,
                },
                flags: v.flags as i32,
            }
        })
        .collect();
    let props = request
        .props
        .iter()
        .map(|key| c.st().wr().prop_at(uid, key))
        .collect();
    let reply = abi::PrefetchReply { uid, state, props };
    write_postcard(c, &reply, out_ptr, cap, "prefetch")
}

// `group_pool` / `add_group_pool` remain on the guest surface: a named pool on
// the group-skill field instance (see `ops.rs` `group_skill_uid`).
pub fn group_pool<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    np: i32,
    nl: i32,
) -> Result<i32, HostError> {
    let name = guest_str(c, np, nl)?;
    Ok(c.st().wr().group_pool(player_id, &name))
}

pub fn add_group_pool<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    np: i32,
    nl: i32,
    n: i32,
    max: i32,
) -> Result<i32, HostError> {
    let name = guest_str(c, np, nl)?;
    Ok(c.st_mut().w().add_group_pool(player_id, &name, n, max))
}

/// [`add_group_pool`] for a write made on a reshuffle: same count write, and
/// the visible outcome names the reshuffle as its source (「只有洗牌时可以…
/// 添加奇迹水晶」).
pub fn add_group_pool_shuffled<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    np: i32,
    nl: i32,
    n: i32,
    max: i32,
) -> Result<i32, HostError> {
    let name = guest_str(c, np, nl)?;
    Ok(c.st_mut()
        .w()
        .add_group_pool_shuffled(player_id, &name, n, max))
}

pub fn group_skill<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let s = c.st().wr().group_skill_id(player_id).unwrap_or_default();
    let bytes = postcard::to_allocvec(&s)
        .map_err(|e| HostError::trap(format!("group_skill encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

pub fn persona_skill<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let s = c.st().wr().persona_skill_id(player_id).unwrap_or_default();
    let bytes = postcard::to_allocvec(&s)
        .map_err(|e| HostError::trap(format!("persona_skill encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

/// The seat's character card (a persona name, postcard `String`), the
/// character-card pile read.
pub fn persona<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let s = c.st().wr().persona_name(player_id).unwrap_or_default();
    let bytes =
        postcard::to_allocvec(&s).map_err(|e| HostError::trap(format!("persona encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

/// `ctx::persona_skins` -- the cosmetic skins of the player's character: every
/// roster persona sharing their base character (`variant_of`), the current one
/// excluded. Names are newline-joined UTF-8 (`\n` never occurs in a roster
/// name); the two-call shape mirrors [`held_names`].
pub fn persona_skins<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let names = c.st().wr().persona_skins(player_id);
    let mut bytes: Vec<u8> = Vec::new();
    for (i, n) in names.iter().enumerate() {
        if i > 0 {
            bytes.push(b'\n');
        }
        bytes.extend_from_slice(n.as_bytes());
    }
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

pub fn group_skills<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let list = c.st().wr().group_skills(player_id);
    let bytes = postcard::to_allocvec(&list)
        .map_err(|e| HostError::trap(format!("group_skills encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

pub fn add_group_skill<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    p: i32,
    n: i32,
    extra: i32,
) -> Result<i32, HostError> {
    let id = guest_str(c, p, n)?;
    Ok(c.st_mut().w().add_group_skill(player_id, &id, extra != 0))
}

/// `ruleset_invoke_skill` -- the v111 host alias: the card's press entry
/// (`entry::PRESS`), cost not pre-paid.
pub fn invoke_skill<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let id = guest_str(c, p, n)?;
    invoke_inner(c, player_id, &id, abi::entry::PRESS, 0)
}

/// `ruleset_invoke_entry` -- run one named entry of a card `G13` §5.1.
pub fn invoke_entry<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    card: &str,
    entry: &str,
    flags: i32,
) -> Result<i32, HostError> {
    invoke_inner(c, player_id, card, entry, flags)
}

/// The one invocation core. `entry_id` is either the reserved
/// [`abi::entry::PRESS`] (the card's first Play) or a declared entry id; the
/// gate is **not** evaluated -- this runs the body only (G13 I5).
fn invoke_inner<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    id: &str,
    entry_id: &str,
    flags: i32,
) -> Result<i32, HostError> {
    let rules = c
        .st()
        .rules
        .clone()
        .ok_or_else(|| HostError::trap("invoke_entry unavailable here"))?;
    let card = rules
        .by_id(id)
        .ok_or_else(|| HostError::trap(format!("invoke_entry: unknown card {id:?}")))?;
    if c.st().depth >= MAX_NESTING {
        return Err(HostError::trap(format!(
            "invoke_entry nested deeper than {MAX_NESTING}"
        )));
    }
    let info = rules
        .card(card)
        .ok_or_else(|| HostError::trap(format!("invoke_entry: unknown card {id:?}")))?;
    // PRESS is a resolver, not a name: it means the card's first Play. An
    // unknown or unnamed entry is a declared no-op (`DEST_UNSET`), never a
    // trap -- a card may simply not offer the clause.
    let entry = if entry_id == abi::entry::PRESS {
        info.first_play_entry()
    } else {
        info.entry_by_id(entry_id)
    };
    let Some(entry) = entry else {
        return Ok(DEST_UNSET);
    };
    let on = &info.on[entry as usize];
    let kind = OnKind::from_i32(on.kind);
    // Activation-shaped bodies only. A Filter is a value fold, a Counteract
    // reads the answered link and a Message reads its payload; neither runs
    // from an invocation.
    if !matches!(
        kind,
        Some(OnKind::Play) | Some(OnKind::Action) | Some(OnKind::Settle) | Some(OnKind::Schedule)
    ) {
        return Err(HostError::trap(format!(
            "invoke_entry: {id:?} entry {entry_id:?} is {kind:?}, not invocable"
        )));
    }
    // The frame names the resolved entry, never the alias spelling.
    let entry_name = on.id.clone().unwrap_or_default();
    let by_instance = c.st().wr().self_uid();
    let depth = c.st().depth as i32;
    // ENG-COST: an invoked Play costs like a pressed one -- charge a declared
    // activation cost once, before the body. The amount is a guest fn
    // (`OP_COST`); run it on a throwaway state and charge the live world.
    // The gate is not evaluated here (G13 I5), so the charge is clamped by
    // `add_held_by_name` for a short caller.
    if let Some(name) = on.cost.as_deref() {
        let probe = HostState::new(
            rules.clone(),
            c.st().wr().clone(),
            Default::default(),
            c.st().depth + 1,
        );
        let (res, _probe, left) =
            c.call_entry(probe, card, entry, export::OP_COST, player_id, &[], false);
        c.set_fuel(left)?;
        let need = match res {
            Ok(CallOut::Code(v)) => v as i32,
            Ok(CallOut::Msg(_)) => 0,
            Err(e) => return Err(e),
        };
        if need > 0 {
            c.st_mut()
                .w()
                .add_held_by_name(player_id, name, -need, i32::MAX);
        }
    }
    // The target instance on the invoking seat's field; `-1` when the card is
    // not placed there. The marked-instance rule applies: a stand-in answers
    // for its effective card.
    let instance = c
        .st()
        .wr()
        .field_instances(player_id)
        .into_iter()
        .find(|(uid, _)| c.st().wr().effective_card_at(*uid).as_deref() == Some(id))
        .map_or(-1, |(uid, _)| uid);
    let st = c.st_mut();
    let saved = st.w().enter_invoke(id, instance);
    let was_from_hand = st.w().play_from_hand();
    st.w().set_play_from_hand(false);
    let was_placed = st.w().placed_during_play();
    st.w().set_placed_during_play(false);
    let mut nested = HostState::new(
        rules.clone(),
        st.world.take().expect("world present"),
        std::mem::take(&mut st.log),
        st.depth + 1,
    );
    // The nested store carries the caller's stack so its body can read this
    // frame; the caller takes the stack back and pops it on return.
    nested.invoke_frames = std::mem::take(&mut st.invoke_frames);
    nested.invoke_frames.push(crate::host::InvokeFrameRecord {
        card: id.to_string(),
        entry: entry_name,
        by: player_id,
        by_instance,
        instance,
        paid: flags & abi::invoke::COST_PAID != 0,
        depth,
    });
    let (res, inner, left) =
        c.call_entry(nested, card, entry, export::OP_RUN, player_id, &[], false);
    let st = c.st_mut();
    st.world = inner.world;
    st.invoke_frames = inner.invoke_frames;
    st.invoke_frames.pop();
    if let Some(w) = st.world.as_mut() {
        w.set_play_from_hand(was_from_hand);
        w.set_placed_during_play(was_placed);
    }
    st.log = inner.log;
    if inner.asked.is_some() {
        st.asked = inner.asked;
    }
    if inner.host_request.is_some() {
        st.host_request = inner.host_request;
    }
    let dest = st.w().leave_invoke(saved);
    c.set_fuel(left)?;
    match res {
        Ok(_) => Ok(dest),
        Err(e) if e.needs_input() => Ok(abi::EXIT_NEED_INPUT),
        Err(e) => Err(e),
    }
}

/// `ruleset_invoke_frame` -- the innermost open frame as postcard; 0 when the
/// body is not inside an invocation. `out_ptr == 0` (with `cap == 0`, as the
/// guest probes) asks for the size only.
pub fn invoke_frame<C: HostCtx>(c: &mut C, out_ptr: i32, cap: i32) -> Result<i32, HostError> {
    let Some(frame) = c.st().invoke_frames.last() else {
        return Ok(0);
    };
    let wire = (
        frame.card.as_str(),
        frame.entry.as_str(),
        frame.by,
        frame.by_instance,
        frame.instance,
        frame.paid,
        frame.depth,
    );
    let bytes = postcard::to_allocvec(&wire)
        .map_err(|e| HostError::trap(format!("invoke_frame encode: {e}")))?;
    if out_ptr != 0 && bytes.len() as i32 <= cap {
        c.write_guest(out_ptr, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

pub fn raise_bought<C: HostCtx>(c: &mut C, player_id: i32, tile: i32) -> Result<i32, HostError> {
    {
        let req = HostRequest::RaiseBought { player_id, tile };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

pub fn auction<C: HostCtx>(c: &mut C, player_id: i32, tile: i32) -> Result<i32, HostError> {
    let req = HostRequest::Auction { player_id, tile };
    // Sentinel: the guest wrapper hands the card `Err(Prompt)`; the auction
    // body must abort its remaining logging when the run is suspended.
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)
}

/// Pack a `DealValue` (BuyAssign) raise result into the single answer log
/// slot: bit 0 = cancelled, bits 1-4 = houses + 1 (0 = unset, 1 = zero
/// houses, … 15 = fourteen), bit 5 = mortgaged, bits 6-31 = owner + 2
/// (0 = unset, 1 = bank / -1, 2+ = seat + 2).
///
/// `i32::MIN` on either field means "leave the deal's value alone" and packs
/// as the unset code. Houses must therefore encode `0` (razed) distinctly
/// from unset — the `+ 1` does that. Transient within one raise; nothing
/// persists this packing.
pub fn pack_deal(cancelled: bool, owner: i32, houses: i32, mortgaged: bool) -> i32 {
    let o = if owner == i32::MIN {
        0
    } else {
        (owner + 2).clamp(0, (1 << 26) - 1)
    };
    let h = if houses == i32::MIN {
        0
    } else {
        (houses + 1).clamp(1, 15)
    };
    ((cancelled as i32) & 1) | ((h & 15) << 1) | (((mortgaged as i32) & 1) << 5) | (o << 6)
}

/// Inverse of [`pack_deal`].
pub fn unpack_deal(v: i32) -> (bool, i32, i32, bool) {
    let cancelled = v & 1 != 0;
    let h = (v >> 1) & 15;
    let houses = if h == 0 { i32::MIN } else { h - 1 };
    let mortgaged = (v >> 5) & 1 != 0;
    let o = (v >> 6) & ((1 << 26) - 1);
    let owner = if o == 0 { i32::MIN } else { o - 2 };
    (cancelled, owner, houses, mortgaged)
}

/// Raise a trigger point from a guest body. `kind` is the wire **spelling**.
pub fn raise<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    kind: &str,
    value: i32,
    source: i32,
) -> Result<i32, HostError> {
    raise_as(c, player_id, kind, value, None, source)
}

/// [`raise`] with the raise's `card` provenance set (`t.card`). The body
/// wrapper uses it for `cardFired` so a hook can name the card
/// (`card_is('skill:…')`, `card.is_skill`); a plain guest raise has none.
pub fn raise_as<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    kind: &str,
    value: i32,
    card: Option<&str>,
    source: i32,
) -> Result<i32, HostError> {
    // v78: a `DealValue` kind (BuyAssign) carries the default
    // deal from the guest's trigger in, and writes the rewritten
    // deal back so `trigger::deal_*` reads the fold.
    let tk = card_sdk::abi::TriggerKind::from_str(kind);
    let is_deal = tk == card_sdk::abi::TriggerKind::BuyAssign;
    let trig = c.st().wr().trigger();
    let tile = trig.tile;
    // Flatten boundary: `Option<Payee>` / `Option<i32>` <-> wire `i32`
    // (`i32::MIN` = no rewrite) on `HostRequest::Raise`.
    let (deal_owner, deal_houses, deal_mortgaged) = if is_deal {
        match trig.buy {
            Some(b) => (
                b.deal_owner.map(|p| p.as_i32()).unwrap_or(i32::MIN),
                b.deal_houses.unwrap_or(i32::MIN),
                b.deal_mortgaged as i32,
            ),
            None => (i32::MIN, i32::MIN, 0),
        }
    } else {
        (i32::MIN, i32::MIN, 0)
    };
    let req = HostRequest::Raise {
        player_id,
        kind: kind.to_string(),
        value,
        tile,
        position: trig.position,
        card: card.map(str::to_string),
        deal_owner,
        deal_houses,
        deal_mortgaged,
        // Only `ChargePaying` reads this; any other kind ignores it.
        charge_skill: source == card_sdk::abi::charge_source::SKILL,
    };
    let packed = crate::inline::request_or_pause(c, req, crate::inline::Pause::Sentinel)?;
    if is_deal {
        let (_cancelled, o, h, m) = unpack_deal(packed);
        let st = c.st_mut();
        if o != i32::MIN {
            st.w()
                .set_trigger_deal_owner(Some(game_kinds::Payee::from_i32(o)));
        }
        if h != i32::MIN {
            st.w().set_trigger_deal_houses(Some(h));
        }
        st.w().set_trigger_deal_mortgaged(m as i32);
    }
    Ok(packed)
}

/// Named-counter read. The name is data.
pub fn marker_get<C: HostCtx>(c: &mut C, player_id: i32, name: &str) -> Result<i32, HostError> {
    Ok(c.st().wr().state_get(player_id, name))
}

/// Named-counter cap read. The name is data.
pub fn marker_max<C: HostCtx>(c: &mut C, player_id: i32, name: &str) -> Result<i32, HostError> {
    Ok(c.st().wr().state_max(player_id, name))
}

/// Generic marker gain. The name is data; opens `markerGain` with that name.
pub fn gain_marker<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    name: &str,
    n: i32,
    p: i32,
    l: i32,
) -> Result<i32, HostError> {
    let reason = guest_msg(c, p, l)?;
    // Marker window: `markerGain` opens before the markers move.
    //
    // The pause is a **trap**, not the sentinel: `ctx::gain_marker`
    // returns `Result<i32, Prompt>` and a great many bodies discard
    // that result (`ctx::gain_marker(...);`). With the sentinel the body
    // would catch the `Err(Prompt)` and keep going, which the replay
    // model's `finish` boundary check traps ("card published a prompt
    // and kept going" -- the card goes out) while the inline answer
    // model (`docs/BOT.md` §3.2) answers and the body completes. A
    // trap tears the stack before the body can swallow the pause, so
    // both models replay / answer the same body.
    if n > 0 {
        let ok = crate::inline::request_or_pause(
            c,
            crate::HostRequest::Marker {
                player_id,
                name: name.to_string(),
                delta: n,
            },
            crate::inline::Pause::Trap,
        )?;
        if ok != 1 {
            return Ok(ok);
        }
    }
    Ok(c.st_mut().w().gain_marker(player_id, name, n, reason))
}

/// Legacy layered write. New guests use the split form (`gate` + `state_add`
/// + [`raise_after`]).
pub fn apply_abnormal<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    kind: i32,
    n: i32,
    to: i32,
) -> Result<(), HostError> {
    if n < 0 {
        c.st_mut().w().apply_abnormal(player_id, kind, n, to);
    } else if n > 0 {
        if let Some(k) = AbKind::from_i32(kind) {
            if abnormal_gate(c, player_id, k)? {
                c.st_mut().w().apply_abnormal(player_id, kind, n, to);
            }
        }
    }
    Ok(())
}

/// Declare the generic state-flag bits for a key (see
/// [`game_core::state::state_flag`]).
pub fn state_set_flags<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    key: &str,
    flags: u8,
) -> Result<(), HostError> {
    c.st_mut().w().state_set_flags(player_id, key, flags);
    Ok(())
}

/// Queue a post-commit raise whose wire event name is caller-supplied data.
pub fn raise_after<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    name: &str,
    value: i32,
) -> Result<(), HostError> {
    c.st_mut().w().raise_after(player_id, name, value);
    Ok(())
}

/// Set this turn's main-move latch (`locked != 0` skips; `0` releases).
/// Generic turn-flow; the move-gate host drives it. Off-board is not part of the
/// latch (closeout-2 ruling).
pub fn skip_main_move<C: HostCtx>(c: &mut C, player_id: i32, locked: i32) -> Result<(), HostError> {
    c.st_mut().w().skip_main_move(player_id, locked);
    Ok(())
}

/// [`skip_main_move`] with `locked = 0`.
pub fn clear_move_skip<C: HostCtx>(c: &mut C, player_id: i32) -> Result<(), HostError> {
    c.st_mut().w().clear_move_skip(player_id);
    Ok(())
}

pub fn give_extra_turn<C: HostCtx>(c: &mut C, player_id: i32) -> Result<(), HostError> {
    c.st_mut().w().give_extra_turn(player_id);
    Ok(())
}

/// Generic "end this player's turn now" latch. `turn_start` honors it after
/// the `turnStartBefore` / `turnStart` raises (auto-skip pacing).
pub fn end_turn_now<C: HostCtx>(c: &mut C, player_id: i32) -> Result<(), HostError> {
    c.st_mut().w().end_turn_now(player_id);
    Ok(())
}

/// Teleport with the move's `main` flag named and **no** abnormal window
/// (the caller's own clause -- see [`HostRequest::TeleportAs`]).
pub fn teleport_as<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    tile: i32,
    settles: i32,
    is_main_move: i32,
) -> Result<(), HostError> {
    let req = HostRequest::TeleportAs {
        player_id,
        tile,
        settles: settles != 0,
        is_main_move: is_main_move != 0,
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)?;
    Ok(())
}

/// [`log`] with an explicit event kind (the engine's own skip / over lines use
/// `"status"`; cards use the default `"text"` via [`log`]).
pub fn log_as<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    kind_p: i32,
    kind_n: i32,
    p: i32,
    n: i32,
) -> Result<(), HostError> {
    let kind = guest_str(c, kind_p, kind_n)?;
    let msg = guest_msg(c, p, n)?;
    c.st_mut().w().log_as(player_id, &kind, msg);
    Ok(())
}

/// The payer's gate. Not out, and the `PayGate` conditions of the standing
/// `status:*` rules (CEL-only, evaluated natively) all leave it open
/// (`docs/STATUS-HOSTS.md`). A handle-less run (a test world) falls back to
/// the world's own answer.
fn pay_gate_open<C: HostCtx>(c: &mut C, player_id: i32) -> bool {
    if c.st().wr().player_out(player_id) != 0 {
        return false;
    }
    match c.st().rules.clone() {
        Some(rules) => {
            let win = crate::gate::window_of_card_world(c.st().wr(), player_id);
            rules.gate_open(crate::TriggerKind::PayGate, &win)
        }
        None => c.st().wr().can_pay(player_id) != 0,
    }
}

pub fn can_pay<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(pay_gate_open(c, player_id) as i32)
}

pub fn cant_move<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().cant_move(player_id))
}

/// [`cant_move`] for the activation the caller is running under: a move this
/// same activation already drove does not read as spent.
pub fn cant_move_code_for_activation<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    activation_ordinal: i32,
) -> Result<i32, HostError> {
    Ok(c.st().wr().cant_move_from(player_id, activation_ordinal))
}

/// Generic marker spend. The name is data; opens `markerSpend` with that name.
pub fn spend_marker<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    name: &str,
    n: i32,
    p: i32,
    l: i32,
) -> Result<i32, HostError> {
    let reason = guest_msg(c, p, l)?;
    // Marker window (user ruling 2026-10-07): `markerSpend` opens
    // **before** the markers move. A cancelled link spends nothing.
    if n > 0 {
        let ok = crate::inline::request_or_pause(
            c,
            crate::HostRequest::Marker {
                player_id,
                name: name.to_string(),
                delta: -n,
            },
            crate::inline::Pause::Sentinel,
        )?;
        // Propagate the pause sentinel to the guest (`asked()` turns it
        // into `Err(Prompt)`); `0` means a counteraction cancelled it.
        if ok != 1 {
            return Ok(ok);
        }
    }
    Ok(c.st_mut().w().spend_marker(player_id, name, n, reason))
}

pub fn turn_player<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().turn_player())
}

pub fn round_no<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().round_no())
}

pub fn turn_key<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().turn_key())
}

pub fn persona_is<C: HostCtx>(c: &mut C, player_id: i32, p: i32, n: i32) -> Result<i32, HostError> {
    let name = guest_str(c, p, n)?;
    Ok(c.st().wr().persona_is(player_id, &name))
}

pub fn set_persona<C: HostCtx>(c: &mut C, player_id: i32, p: i32, n: i32) -> Result<(), HostError> {
    let name = guest_str(c, p, n)?;
    c.st_mut().w().set_persona(player_id, &name);
    Ok(())
}

pub fn in_group<C: HostCtx>(c: &mut C, player_id: i32, p: i32, n: i32) -> Result<i32, HostError> {
    let name = guest_str(c, p, n)?;
    Ok(c.st().wr().in_group(player_id, &name))
}

pub fn held_names<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    p: i32,
    n: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let prefix = guest_str(c, p, n)?;
    let names = c.st().wr().held_names(player_id, &prefix);
    let bytes = postcard::to_allocvec(&names)
        .map_err(|e| HostError::trap(format!("held_names encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

pub fn unplace_card_named<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    cptr: i32,
    cl: i32,
) -> Result<i32, HostError> {
    let card = guest_str(c, cptr, cl)?;
    Ok(c.st_mut().w().unplace_card_named(player_id, &card) as i32)
}

pub fn can_build_on<C: HostCtx>(c: &mut C, player_id: i32, tile: i32) -> Result<i32, HostError> {
    // The tile-level reasons are the world's; the payer's gate is the
    // status rules' (`PayGate`).
    Ok((c.st().wr().can_build_on(player_id, tile) && pay_gate_open(c, player_id)) as i32)
}

pub fn card_face_down<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    cptr: i32,
    cl: i32,
) -> Result<i32, HostError> {
    let card = guest_str(c, cptr, cl)?;
    Ok(c.st().wr().card_face_down(player_id, &card) as i32)
}

pub fn extreme<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().extreme())
}

pub fn set_extreme<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_extreme(v);
    Ok(())
}

pub fn play_from_hand<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().play_from_hand() as i32)
}

pub fn gain_fixed<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    amount: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    // V4 (`NEGATION-AUDIT`): Tritone's 「立刻获得此次失去的资金金额」 is
    // money movement and goes through the same `Money` pipeline as any
    // other gain -- the `effect` counteraction window, the modifier stages and
    // the `pay` settlement all see it. (It used to debit/credit the
    // world copy directly, outside every 支付阶段 window.)
    gain(c, player_id, amount, p, n)
}

pub fn set_card_face_down<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    cptr: i32,
    cl: i32,
    down: i32,
) -> Result<i32, HostError> {
    let card = guest_str(c, cptr, cl)?;
    Ok(c.st_mut()
        .w()
        .set_card_face_down(player_id, &card, down != 0) as i32)
}

pub fn clear_dice<C: HostCtx>(c: &mut C) -> Result<(), HostError> {
    c.st_mut().w().clear_dice();
    Ok(())
}

/// The first field instance of `card` on `player_id`'s seat, or -1.
fn field_uid_of<C: HostCtx>(c: &C, player_id: i32, card: &str) -> i32 {
    c.st()
        .wr()
        .field_instances(player_id)
        .into_iter()
        .find(|(_, id)| id == card)
        .map(|(u, _)| u)
        .unwrap_or(-1)
}

/// 「不受任何效果影响」 on a named placed card. Resolved through the instance
/// (`is_immune_at` / `set_immune_at`): the card name is not an identity, so
/// this hits the first field copy.
pub fn set_card_immune<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    cptr: i32,
    cl: i32,
    on: i32,
) -> Result<i32, HostError> {
    let card = guest_str(c, cptr, cl)?;
    let uid = field_uid_of(c, player_id, &card);
    if uid < 0 {
        return Ok(0);
    }
    Ok(c.st_mut().w().set_immune_at(uid, on != 0) as i32)
}

pub fn card_immune<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    cptr: i32,
    cl: i32,
) -> Result<i32, HostError> {
    let card = guest_str(c, cptr, cl)?;
    let uid = field_uid_of(c, player_id, &card);
    if uid < 0 {
        return Ok(0);
    }
    Ok(c.st().wr().is_immune_at(uid) as i32)
}

pub fn set_card_tile<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    cptr: i32,
    cl: i32,
    tile: i32,
) -> Result<i32, HostError> {
    let card = guest_str(c, cptr, cl)?;
    let uid = field_uid_of(c, player_id, &card);
    if uid < 0 {
        return Ok(0);
    }
    Ok(c.st_mut().w().set_tile_at(uid, tile) as i32)
}

/// Arm the play record's 「效果带有放置」 flag, but only for a placement made by
/// the **play's own effect**: a counteraction's body runs with the same
/// `play_from_hand` scope, so the innermost resolving frame's card is compared
/// against the play being resolved (design G06 §2.15).
fn mark_placed_by_the_play<C: HostCtx>(c: &mut C) {
    let play = c.st_mut().w().play_card();
    let innermost = crate::wasm_rules::resolving_snapshot()
        .last()
        .map(|f| f.0.clone());
    let from_hand = c.st_mut().w().play_from_hand();
    let mark = play.is_some() && play == innermost && from_hand;
    if mark {
        c.st_mut().w().set_placed_during_play(true);
    }
}

/// A card a body places takes over that body's world-snapshot keys. A hand
/// play's keys are owned by `-1` (the caller has no instance), while the
/// `tileResolved` hook that restores on failure runs **as the placed copy** --
/// without the copy on the owner row the hook's `world_restore` /
/// `world_snapshot_drop` answer 0 and the revert silently does nothing
/// (design G10 §6.5 / §7.6). The caller stays an owner: the play body may
/// still use its own keys.
///
/// The caller is read **before** the placement: `place_card` makes the new
/// instance the running body's own (`self_uid()` answers `uid` afterwards), so
/// the row has to be looked up by the uid the body held at entry.
fn adopt_snapshot_keys<C: HostCtx>(c: &mut C, caller: i32, uid: i32) {
    if uid < 0 {
        return;
    }
    let keys: Vec<i32> = c
        .st()
        .wr()
        .snapshot_owners()
        .into_iter()
        .filter(|(_, owners)| owners.contains(&caller))
        .map(|(key, _)| key)
        .collect();
    if keys.is_empty() {
        return;
    }
    let w = c.st_mut().w();
    for key in keys {
        w.add_snapshot_owner(key, uid);
    }
}

pub fn place_card_on<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    tile: i32,
    cptr: i32,
    cl: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let card = guest_str(c, cptr, cl)?;
    let note = guest_msg(c, p, n)?;
    // 「不计入效果带有放置于场上的卡」 is about the *played card's own* effect
    // (design G06 §2.15): a counteraction's body runs with `play_from_hand`
    // off, so its placement must not mark the play being answered.
    mark_placed_by_the_play(c);
    let caller = c.st().wr().self_uid();
    let uid = c
        .st_mut()
        .w()
        .place_or(&card, |w| w.place_card_on(player_id, tile, &card, note));
    adopt_snapshot_keys(c, caller, uid);
    Ok(uid)
}

pub fn place_card_at<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    cptr: i32,
    cl: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let card = guest_str(c, cptr, cl)?;
    let note = guest_msg(c, p, n)?;
    // See `place_card_on`: only the play's own effect marks the play.
    mark_placed_by_the_play(c);
    let caller = c.st().wr().self_uid();
    let uid = c
        .st_mut()
        .w()
        .place_or(&card, |w| w.place_card(player_id, &card, note));
    adopt_snapshot_keys(c, caller, uid);
    Ok(uid)
}

pub fn set_dest<C: HostCtx>(c: &mut C, dest: i32, cause: i32) -> Result<(), HostError> {
    c.st_mut().w().set_dest(dest, cause);
    Ok(())
}

/// `ctx::set_dest_unwatched` -- the next `set_dest` raises no arrival hook.
pub fn set_dest_unwatched<C: HostCtx>(c: &mut C, dest: i32) -> Result<(), HostError> {
    c.st_mut().w().set_dest(dest, -1);
    Ok(())
}

pub fn set_transfer_to_dest<C: HostCtx>(
    c: &mut C,
    to: i32,
    dest: i32,
    cause: i32,
) -> Result<(), HostError> {
    c.st_mut().w().set_transfer_to_dest(to, dest, cause);
    Ok(())
}

/// [`unplace_at`] on the run's own instance, applied now: the row moves before
/// the rest of the effect runs.
pub fn send_to_dest<C: HostCtx>(c: &mut C, dest: i32, cause: i32) -> Result<i32, HostError> {
    let uid = c.st().wr().self_uid();
    let req = HostRequest::Leave {
        uid,
        destination: dest,
        to: -1,
        cause,
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
}

/// [`send_to_dest`] into another seat's area (`to` is whose).
pub fn transfer_to_dest<C: HostCtx>(
    c: &mut C,
    to: i32,
    dest: i32,
    cause: i32,
) -> Result<i32, HostError> {
    let uid = c.st().wr().self_uid();
    let req = HostRequest::Leave {
        uid,
        destination: dest,
        to,
        cause,
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
}

pub fn rent_unit_mult<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().rent_unit_mult())
}

pub fn add_rent_unit_bonus<C: HostCtx>(c: &mut C, n: i32) -> Result<i32, HostError> {
    Ok(c.st_mut().w().add_rent_unit_bonus(n))
}

pub fn teleport_to<C: HostCtx>(c: &mut C, player_id: i32, tile: i32) -> Result<(), HostError> {
    // A position write with no settle (`settles: false`).
    // Paused like `run_planned_move` rather than written to the run's world
    // copy: a host routine that follows (`run_planned_move`) runs against the
    // live world, and a copy-only write left the move starting from
    // the pre-teleport tile -- then the replay re-executed the write
    // and `Done`'s `swap_world` teleported the player back over the
    // move that had already run. The engine applies the gate + the
    // write once; the replay reads the logged answer and skips. In
    // simulation mode the engine applies it inline and the guest
    // continues on the same world.
    crate::inline::request_or_pause(
        c,
        HostRequest::Teleport { player_id, tile },
        crate::inline::Pause::Trap,
    )?;
    Ok(())
}

pub fn gate<C: HostCtx>(c: &mut C, player_id: i32, kind: i32) -> Result<i32, HostError> {
    let Some(kind) = crate::AbKind::from_i32(kind) else {
        return Err(HostError::trap(format!(
            "gate: unknown abnormal kind {kind}"
        )));
    };
    Ok(abnormal_gate(c, player_id, kind)? as i32)
}

pub fn abnormal_count<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().abnormal_count(player_id))
}

pub fn abnormal_origin<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().abnormal_origin(player_id))
}

pub fn targeted_count<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().targeted_count(player_id))
}

pub fn gains_this_turn<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().gains_this_turn(player_id))
}

/// 「本回合开始后…失去资金的总额」 (ABI-11): the running total `player_id` has
/// lost since their own turn started.
pub fn lost_this_turn<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().losses_this_turn(player_id))
}

pub fn designations<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let list = c.st().wr().designations(player_id);
    let bytes = postcard::to_allocvec(&list)
        .map_err(|e| HostError::trap(format!("designations encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

pub fn cancel_designation<C: HostCtx>(c: &mut C, seat: i32) -> Result<(), HostError> {
    c.st_mut().w().cancel_designation(seat);
    Ok(())
}

pub fn designation_cancelled<C: HostCtx>(c: &mut C, seat: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().designation_cancelled(seat) as i32)
}

pub fn target<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    tile: i32,
    single_target: i32,
) -> Result<i32, HostError> {
    // Paused like `gate`: the engine runs the targeting pipeline (it
    // raises hooks and opens the `target` counteraction window) and the replay
    // reads its answer.
    {
        let req = HostRequest::Target {
            player_id,
            tile,
            single_target: single_target != 0,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

pub fn run_planned_move<C: HostCtx>(c: &mut C, player_id: i32) -> Result<i32, HostError> {
    // The card shaped the plan and wants the move to run *now*.
    // Paused like the others: the engine runs `PlayCtx::run_planned_move`
    // (which may prompt) and the replay reads the answer. The plan is
    // captured here because the run's world copy is discarded on pause
    // (in simulation mode it is not -- the engine runs the move against
    // the guest's own world and the body continues).
    let plan = c.st().wr().move_plan();
    let ok = crate::inline::request_or_pause(
        c,
        HostRequest::Move { player_id, plan },
        crate::inline::Pause::Trap,
    )?;
    // A refused run (the abnormal gate answered 0) must re-arm the outer
    // walk. The settled answer is replayed through this arm, so the body has
    // just re-written every plan field *after* the gate call that
    // `wasm_rules`' refusal cleanup cleared on the first pass; clear the
    // teleport half again here so the caller's walk takes the roll
    // (`spec/abi/G04-move-plan.md` §4.4, R16).
    if ok == 0 {
        let w = c.st_mut().w();
        w.set_teleport_to(None);
        w.clear_void_walk();
    }
    Ok(ok)
}

pub fn settle_tile_at<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    tile: i32,
    is_main_move: i32,
) -> Result<i32, HostError> {
    {
        let req = HostRequest::SettleAt {
            player_id,
            tile,
            is_main_move: is_main_move != 0,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

pub fn card_buy<C: HostCtx>(c: &mut C, player_id: i32, tile: i32) -> Result<i32, HostError> {
    {
        let req = HostRequest::Buy {
            player_id,
            tile,
            kind: 2, // `BuyKind::Card` -- the legacy `card_buy` shape.
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

pub fn buy<C: HostCtx>(c: &mut C, player_id: i32, tile: i32, kind: i32) -> Result<i32, HostError> {
    {
        let req = HostRequest::Buy {
            player_id,
            tile,
            kind,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

pub fn buy_quotes<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    kind: i32,
    buf: i32,
    n: i32,
    out: i32,
) -> Result<i32, HostError> {
    let bytes = c.read_guest(buf, n)?;
    let tiles: Vec<i32> = bytes
        .chunks_exact(4)
        .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    // HOST-07: the same hook-aware quote `buy` charges
    // (`CardWorld::buy_quotes` → `CardRules::buy_quote`), so the
    // guest's preview is the price the commit will take (quote ==
    // charge). Still a query -- no pause, no world write.
    let quotes = c.st().wr().buy_quotes(player_id, kind, &tiles);
    let bytes = postcard::to_allocvec(&quotes)
        .map_err(|e| HostError::trap(format!("buy_quotes encode: {e}")))?;
    c.write_guest(out, &bytes)?;
    Ok(bytes.len() as i32)
}

pub fn ai_agent_choice<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    buf: i32,
    n: i32,
) -> Result<i32, HostError> {
    let bytes = c.read_guest(buf, n)?;
    let tiles: Vec<i32> = bytes
        .chunks_exact(4)
        .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    {
        let req = HostRequest::AiAgentChoice { player_id, tiles };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

pub fn acquire<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    from: i32,
    tile: i32,
    price: i32,
) -> Result<i32, HostError> {
    {
        let req = HostRequest::Acquire {
            player_id,
            from,
            tile,
            price,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

pub fn agent_offer<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    agent: i32,
    tile: i32,
    kind: i32,
) -> Result<i32, HostError> {
    {
        let req = HostRequest::AgentOffer {
            player_id,
            agent,
            tile,
            kind,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

pub fn card_build<C: HostCtx>(c: &mut C, player_id: i32, tile: i32) -> Result<i32, HostError> {
    {
        let req = HostRequest::Build { player_id, tile };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn card_build_as<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    tile: i32,
    charge: i32,
    amount: i32,
    numerator: i32,
    denominator: i32,
    owner_required: i32,
) -> Result<i32, HostError> {
    let req = HostRequest::BuildAs {
        player_id,
        tile,
        charge,
        amount,
        numerator,
        denominator,
        owner_required,
    };
    crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
}

pub fn card_offer_build<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    buf: i32,
    n: i32,
) -> Result<i32, HostError> {
    let bytes = c.read_guest(buf, n)?;
    let tiles: Vec<i32> = bytes
        .chunks_exact(4)
        .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    {
        let req = HostRequest::OfferBuild { player_id, tiles };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

pub fn card_mortgage<C: HostCtx>(c: &mut C, player_id: i32, tile: i32) -> Result<i32, HostError> {
    {
        let req = HostRequest::Mortgage { player_id, tile };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

/// Mechanism half of a mortgage the tile rule already approved.
pub fn commit_mortgage<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    tile: i32,
    amount: i32,
) -> Result<i32, HostError> {
    {
        let req = HostRequest::ApplyMortgage {
            player_id,
            tile,
            amount,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

/// Mechanism half of a redeem the tile rule already approved.
pub fn commit_redeem<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    tile: i32,
    amount: i32,
) -> Result<i32, HostError> {
    {
        let req = HostRequest::ApplyRedeem {
            player_id,
            tile,
            amount,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

/// Pay the buy price through the money pipeline. `kind` is the
/// [`card_sdk::abi::BuyKind`] wire value. Answers the amount actually paid.
pub fn pay_buy<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    tile: i32,
    amount: i32,
    kind: i32,
) -> Result<i32, HostError> {
    {
        let req = HostRequest::PayBuy {
            player_id,
            tile,
            amount,
            kind,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

/// Pay the build cost through the money pipeline. Answers the amount paid.
pub fn pay_build<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    tile: i32,
    amount: i32,
) -> Result<i32, HostError> {
    {
        let req = HostRequest::PayBuild {
            player_id,
            tile,
            amount,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

/// Write the deed after a buy (`purchase::assign_deed`).
pub fn assign_deed<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    tile: i32,
    owner: i32,
    houses: i32,
    mortgaged: i32,
) -> Result<i32, HostError> {
    {
        let req = HostRequest::AssignDeed {
            player_id,
            tile,
            owner,
            houses,
            mortgaged,
        };
        crate::inline::request_or_pause(c, req, crate::inline::Pause::Trap)
    }
}

pub fn placed_tile<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let id = guest_str(c, p, n)?;
    Ok(c.st().wr().placed_tile(player_id, &id))
}

pub fn play_doubled<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().play_doubled())
}

pub fn set_play_doubled<C: HostCtx>(c: &mut C, n: i32) -> Result<(), HostError> {
    c.st_mut().w().set_play_doubled(n);
    Ok(())
}

pub fn trig_cards<C: HostCtx>(c: &mut C, buf: i32, cap: i32) -> Result<i32, HostError> {
    let list = c.st().wr().trigger().cards;
    let bytes = postcard::to_allocvec(&list)
        .map_err(|e| HostError::trap(format!("trig_cards encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

/// The tags of every card named on the trigger, deduped, as an interned name
/// list (`postcard`). A trigger with no cards, or cards the roster does not
/// know, yields an empty list.
pub fn trig_card_tags<C: HostCtx>(c: &mut C, buf: i32, cap: i32) -> Result<i32, HostError> {
    let cards = c.st().wr().trigger().cards.clone();
    let mut tags: Vec<String> = Vec::new();
    for card in &cards {
        for tag in c.st().wr().card_tags(card) {
            if !tags.contains(&tag) {
                tags.push(tag);
            }
        }
    }
    let bytes = postcard::to_allocvec(&tags)
        .map_err(|e| HostError::trap(format!("trig_card_tags encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

pub fn opt_int<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().options.push(PromptOption::Int(v));
    Ok(())
}

pub fn opt_str<C: HostCtx>(c: &mut C, p: i32, n: i32) -> Result<(), HostError> {
    let s = guest_msg(c, p, n)?;
    c.st_mut().options.push(PromptOption::Str(s));
    Ok(())
}

pub fn opt_tile<C: HostCtx>(c: &mut C, tile: i32, lp: i32, ll: i32) -> Result<(), HostError> {
    let label = guest_msg(c, lp, ll)?;
    c.st_mut().options.push(PromptOption::Tile { tile, label });
    Ok(())
}

pub fn opt_price<C: HostCtx>(c: &mut C, price: i32) -> Result<(), HostError> {
    c.st_mut().prices.push(price);
    Ok(())
}

pub fn opt_ai<C: HostCtx>(c: &mut C, ai: i32) -> Result<(), HostError> {
    c.st_mut().ai_hint = ai;
    Ok(())
}

/// How many of the pushed options a multi-select ask wants (`ask_choices`).
/// Pushed before `ask`, like `opt_price` / `opt_ai`.
pub fn opt_count<C: HostCtx>(c: &mut C, n: i32) -> Result<(), HostError> {
    c.st_mut().count = n;
    Ok(())
}

pub fn ask<C: HostCtx>(
    c: &mut C,
    kind: i32,
    player_id: i32,
    tp: i32,
    tl: i32,
    xp: i32,
    xl: i32,
) -> Result<i32, HostError> {
    let kind = PromptKind::from_i32(kind)
        .ok_or_else(|| HostError::trap(format!("bad prompt kind {kind}")))?;
    let title = guest_msg(c, tp, tl)?;
    let text = guest_msg(c, xp, xl)?;
    let (options, prices, ai_hint, count, answer_slot) = {
        let st = c.st_mut();
        let options = std::mem::take(&mut st.options);
        // A replayed prompt answers from the log, so its option list need not
        // be rebuilt: a body that re-runs after one of its own host writes may
        // no longer derive any candidate (the write changed the world it read)
        // and still resolves. Only a prompt about to be *shown* must offer
        // something.
        let replayed = st.log.answers.get(st.log.cursor).is_some();
        // `YesNo` and `Money` carry no option list: one is implicit, the
        // other is a free amount whose bound rides `count`.
        if !matches!(kind, PromptKind::YesNo | PromptKind::Money) && options.is_empty() && !replayed
        {
            return Err(HostError::trap(format!(
                "{} prompt with no options",
                kind.as_str()
            )));
        }
        let prices = std::mem::take(&mut st.prices);
        let ai_hint = std::mem::replace(&mut st.ai_hint, -1);
        let count = std::mem::replace(&mut st.count, 0);
        (options, prices, ai_hint, count, st.log.cursor)
    };
    // Like `pay`: the pause is the sentinel as the return value, so
    // `ctx::ask_*` can hand the card `Err(Prompt)` instead of unwinding.
    // In simulation mode the provider answers inline (or declines and
    // this pauses, tree-relevant prompts only).

    crate::inline::prompt_or_pause(
        c,
        Prompt {
            kind,
            player_id,
            title,
            text,
            options,
            answer_slot,
            prices,
            ai_hint,
            count,
        },
    )
}

/// The raise's [`TriggerKind`] wire **spelling** (`TriggerKind::spelling`).
/// Two-call out-buffer pattern like [`trig_name`].
pub fn trig_kind<C: HostCtx>(c: &mut C, p: i32, n: i32) -> Result<i32, HostError> {
    let s = c.st().wr().trigger().kind.spelling();
    write_str(c, &s, p, n)
}

pub fn trig_player<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().player_id)
}

pub fn trig_target<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().target)
}

pub fn trig_tile<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().tile)
}

pub fn trig_position<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().position)
}

pub fn trig_move_path_length<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st()
        .wr()
        .trigger()
        .mv
        .as_ref()
        .map_or(0, |m| m.path.len() as i32))
}

pub fn trig_move_path<C: HostCtx>(c: &mut C, index: i32) -> Result<i32, HostError> {
    Ok(c.st()
        .wr()
        .trigger()
        .mv
        .as_ref()
        .and_then(|m| m.path.get(index.max(0) as usize).copied())
        .unwrap_or(-1))
}

pub fn trig_value<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    // A fold stage shows every responder the stage input, not the running
    // composition (MONEY-01).
    Ok(c.st().wr().trigger().shown_value())
}

pub fn trig_step<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().step)
}

pub fn trig_by_card<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().by_card.unwrap_or(-1))
}

/// The raise's unique id (0 outside a raise). The one current trigger is the
/// open top of the raise.
pub fn trig_uid<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().uid)
}

/// The raise's subject instance/row (-1 = none).
pub fn trig_instance<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().instance)
}

/// Announce the body about to run as the card `(p, n)`: raise `cardFired`.
/// `1` = run the body, `0` = the fire was cancelled. The frames are the
/// host's (`drive_hook` pushes, the raise that carried the body drops them);
/// this only raises the announcement.
pub fn body_enter<C: HostCtx>(c: &mut C, p: i32, n: i32) -> Result<i32, HostError> {
    let card = guest_str(c, p, n)?;
    // A body entered *by* a `cardFired` hook does not announce itself: its
    // entry **is** that announcement. Without this, two cards watching each
    // other's fires would raise forever.
    if c.st().wr().trigger().kind == card_sdk::abi::TriggerKind::CardFired {
        return Ok(1);
    }
    // The body's owner is the seat it runs for (the frame `drive_hook` just
    // pushed), not the raise's actor: on a payment the actor is the payer, and
    // a payee's hook must still read 「你的技能」.
    let owner = crate::wasm_rules::resolving_seat()
        .filter(|s| *s >= 0)
        .unwrap_or(c.st().wr().trigger().player_id);
    // `raise` answers 1 when the link settled and 0 when a counteraction
    // cancelled it; the caller skips the body on 0 (and on the pause
    // sentinel, which it re-enters once the answer is logged).
    let packed = raise_as(
        c,
        owner,
        "cardFired",
        0,
        Some(&card),
        card_sdk::abi::charge_source::OTHER,
    )?;
    if packed == 0 {
        return Ok(0);
    }
    Ok(if packed == card_sdk::abi::EXIT_NEED_INPUT {
        packed
    } else {
        1
    })
}

/// Leave the body. The frame deliberately stays up: the hooks the body's own
/// money moves raised are walked *after* the guest call returns, so the host
/// drops the frame when the raise behind it finishes (`raise_core`), not here.
pub fn body_leave<C: HostCtx>(_c: &mut C) -> Result<(), HostError> {
    Ok(())
}

/// The instance's stored maximum for counter `name` (`0` = uncapped/absent).
pub fn counter_max_at<C: HostCtx>(c: &mut C, uid: i32, p: i32, n: i32) -> Result<i32, HostError> {
    let name = guest_str(c, p, n)?;
    Ok(c.st().wr().counter_max_at(uid, &name))
}

/// Store the maximum for counter `name` (`0` clears); returns the stored
/// value.
pub fn set_counter_max_at<C: HostCtx>(
    c: &mut C,
    uid: i32,
    p: i32,
    n: i32,
    max: i32,
) -> Result<i32, HostError> {
    let name = guest_str(c, p, n)?;
    Ok(c.st_mut().w().set_counter_max_at(uid, &name, max))
}

/// The card whose printed surface the instance runs (raw bytes; `buf == 0`
/// asks for the length only, 0 = unmarked). Not the row's own card name.
pub fn effective_card_at<C: HostCtx>(
    c: &mut C,
    uid: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let id = c.st().wr().effective_card_at(uid).unwrap_or_default();
    let bytes = id.as_bytes();
    let n = bytes.len() as i32;
    if buf != 0 && n <= cap {
        c.write_guest(buf, bytes)?;
    }
    Ok(n)
}

/// Name another card's surface for this instance (`""` clears); 1 set, 0 when
/// the instance is not in play.
pub fn set_effective_card_at<C: HostCtx>(
    c: &mut C,
    uid: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let id = guest_str(c, p, n)?;
    Ok(c.st_mut().w().set_effective_card_at(uid, &id) as i32)
}

pub fn trig_pay_is_rent<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st()
        .wr()
        .trigger()
        .pay
        .map(|p| p.is_rent)
        .unwrap_or(false) as i32)
}

pub fn trig_move_kind<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().mv.map_or(-1, |m| m.kind.as_i32()))
}

pub fn trig_move_settles<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().mv.map_or(0, |m| m.settles as i32))
}

pub fn trig_move_tag<C: HostCtx>(c: &mut C, p: i32, n: i32) -> Result<i32, HostError> {
    let key = guest_str(c, p, n)?;
    Ok(c.st()
        .wr()
        .trigger()
        .mv
        .and_then(|m| m.tags.iter().find(|(k, _)| *k == key).map(|(_, v)| *v))
        .unwrap_or(0))
}

pub fn trig_move_main<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().is_main_move as i32)
}

/// `false` when there is no move payload.
pub fn trig_settle_redirect<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st()
        .wr()
        .trigger()
        .mv
        .map_or(0, |m| m.settle_redirect as i32))
}

pub fn trig_move_dir<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    // 1 when no move (matches CoreTrigger::new / MoveSnap / guest docs).
    Ok(c.st().wr().trigger().mv.map_or(1, |m| m.dir.as_i32()))
}

pub fn trig_move_remaining<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().mv.map_or(0, |m| m.remaining))
}

pub fn trig_move_from<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().mv.map_or(-1, |m| m.from))
}

pub fn trig_move_total<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().mv.map_or(0, |m| m.total))
}

pub fn trig_move_roll<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().mv.and_then(|m| m.roll).unwrap_or(-1))
}

pub fn trig_roll_source<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().roll_source.as_i32())
}

pub fn trig_buy_kind<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().buy.map_or(0, |b| b.kind as i32))
}

pub fn trig_seller<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().buy.map_or(-1, |b| b.seller.as_i32()))
}

pub fn trig_price<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().buy.map_or(0, |b| b.price))
}

pub fn trig_set_price<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_trigger_price(v);
    Ok(())
}

/// Flatten boundary: `Option<Payee>` <-> wire `i32` (`-1` = bank / unset).
pub fn trig_deal_owner<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st()
        .wr()
        .trigger()
        .buy
        .and_then(|b| b.deal_owner)
        .map(|p| p.as_i32())
        .unwrap_or(-1))
}

pub fn trig_set_deal_owner<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    // Flatten boundary: wire `i32` -> `Option<Payee>`.
    c.st_mut()
        .w()
        .set_trigger_deal_owner(Some(game_kinds::Payee::from_i32(v)));
    Ok(())
}

/// Flatten boundary: `Option<i32>` <-> wire `i32` (`0` when unset).
pub fn trig_deal_houses<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st()
        .wr()
        .trigger()
        .buy
        .and_then(|b| b.deal_houses)
        .unwrap_or(0))
}

pub fn trig_set_deal_houses<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_trigger_deal_houses(Some(v));
    Ok(())
}

pub fn trig_deal_mortgaged<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st()
        .wr()
        .trigger()
        .buy
        .map_or(0, |b| b.deal_mortgaged as i32))
}

pub fn trig_set_deal_mortgaged<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_trigger_deal_mortgaged(v);
    Ok(())
}

pub fn trig_set_reason<C: HostCtx>(c: &mut C, p: i32, n: i32) -> Result<(), HostError> {
    let reason = guest_str(c, p, n)?;
    c.st_mut().w().set_trigger_reason(&reason);
    Ok(())
}

pub fn trig_set_move_roll<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_trigger_move_roll(v);
    Ok(())
}

pub fn trig_set_pay_amount<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_trigger_value(v);
    Ok(())
}

pub fn trig_set_pay_target<C: HostCtx>(c: &mut C, to: i32) -> Result<(), HostError> {
    c.st_mut().w().set_trigger_target(to);
    Ok(())
}

pub fn trig_set_pay_kind<C: HostCtx>(c: &mut C, kind: i32) -> Result<(), HostError> {
    c.st_mut().w().set_trigger_pay_kind(kind);
    Ok(())
}

pub fn trig_set_pay_shape<C: HostCtx>(c: &mut C, shape: i32) -> Result<i32, HostError> {
    Ok(c.st_mut().w().set_trigger_pay_shape(shape) as i32)
}

pub fn settle_tile<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st_mut().w().settle_tile())
}

pub fn settle_outcome<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st_mut().w().settle_outcome())
}

pub fn paid_in_settle_by<C: HostCtx>(c: &mut C, seat: i32) -> Result<i32, HostError> {
    Ok(c.st_mut().w().paid_in_settle_by(seat))
}

pub fn rent_quote<C: HostCtx>(c: &mut C, payer: i32, tile: i32) -> Result<i32, HostError> {
    Ok(c.st_mut().w().rent_quote(payer, tile))
}

pub fn pay_factor<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st_mut().w().pay_factor())
}

pub fn multiply_pay_factor<C: HostCtx>(c: &mut C, milli: i32, scope: i32) -> Result<(), HostError> {
    c.st_mut().w().multiply_pay_factor(milli, scope);
    Ok(())
}

pub fn trig_set_cancelled<C: HostCtx>(c: &mut C) -> Result<(), HostError> {
    c.st_mut().w().set_trigger_cancelled();
    Ok(())
}

pub fn trig_set_abnormal_allowed<C: HostCtx>(c: &mut C) -> Result<(), HostError> {
    c.st_mut().w().set_trigger_abnormal_allowed();
    Ok(())
}

pub fn trig_set_negate_effect<C: HostCtx>(c: &mut C) -> Result<(), HostError> {
    c.st_mut().w().set_trigger_negate_effect();
    Ok(())
}

pub fn trig_set_spare<C: HostCtx>(c: &mut C, seat: i32) -> Result<(), HostError> {
    c.st_mut().w().set_trigger_spare(seat);
    Ok(())
}

pub fn trig_cancelled<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().is_cancelled() as i32)
}

pub fn trig_seq<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().seq as i32)
}

pub fn trig_answers<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().answers as i32)
}

pub fn trig_effect_count<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().effects.len() as i32)
}

/// The effect `i`'s kind **spelling**. Two-call out-buffer like [`trig_name`].
pub fn trig_effect_kind<C: HostCtx>(c: &mut C, i: i32, p: i32, n: i32) -> Result<i32, HostError> {
    let s = {
        let t = c.st().wr().trigger();
        t.effects
            .get(i.max(0) as usize)
            .map(|e| e.kind.clone())
            .unwrap_or_default()
    };
    write_str(c, &s, p, n)
}

pub fn trig_effect_target<C: HostCtx>(c: &mut C, i: i32) -> Result<i32, HostError> {
    Ok({
        c.st()
            .wr()
            .trigger()
            .effects
            .get(i.max(0) as usize)
            .map_or(-1, |e| e.target)
    })
}

pub fn trig_effect_from<C: HostCtx>(c: &mut C, i: i32) -> Result<i32, HostError> {
    Ok({
        c.st()
            .wr()
            .trigger()
            .effects
            .get(i.max(0) as usize)
            .map_or(-1, |e| e.from)
    })
}

pub fn trig_effect_tile<C: HostCtx>(c: &mut C, i: i32) -> Result<i32, HostError> {
    Ok({
        c.st()
            .wr()
            .trigger()
            .effects
            .get(i.max(0) as usize)
            .map_or(-1, |e| e.tile)
    })
}

pub fn trig_effect_value<C: HostCtx>(c: &mut C, i: i32) -> Result<i32, HostError> {
    Ok({
        c.st()
            .wr()
            .trigger()
            .effects
            .get(i.max(0) as usize)
            .map_or(0, |e| e.value)
    })
}

/// Append a declared effect. `kind` is the wire **spelling**.
pub fn declare_effect<C: HostCtx>(
    c: &mut C,
    kind: &str,
    target: i32,
    from: i32,
    tile: i32,
    value: i32,
) -> Result<(), HostError> {
    c.st_mut()
        .w()
        .declare_trigger_effect(kind, target, from, tile, value);
    Ok(())
}

pub fn trig_card_is<C: HostCtx>(c: &mut C, p: i32, n: i32) -> Result<i32, HostError> {
    let id = guest_str(c, p, n)?;
    Ok(c.st().wr().trig_card_is(&id))
}

pub fn play_card<C: HostCtx>(c: &mut C, p: i32, n: i32, player_id: i32) -> Result<i32, HostError> {
    let id = guest_str(c, p, n)?;
    let rules = c
        .st()
        .rules
        .clone()
        .ok_or_else(|| HostError::trap("play_card unavailable here"))?;
    let card = rules
        .by_id(&id)
        .ok_or_else(|| HostError::trap(format!("play_card: unknown card {id:?}")))?;
    if c.st().depth >= MAX_NESTING {
        return Err(HostError::trap(format!(
            "play_card nested deeper than {MAX_NESTING}"
        )));
    }
    let fuel = c.fuel()?;
    let st = c.st_mut();
    let saved = st.w().enter_card(&id);
    let was_from_hand = st.w().play_from_hand();
    st.w().set_play_from_hand(false);
    let nested = HostState::new(
        rules.clone(),
        st.world.take().expect("world present"),
        std::mem::take(&mut st.log),
        st.depth + 1,
    );
    let entry = match rules.card(card).and_then(|ci| ci.entry(OnKind::Play, None)) {
        Some(e) => e,
        None => {
            let st = c.st_mut();
            st.world = nested.world;
            if let Some(w) = st.world.as_mut() {
                w.set_play_from_hand(was_from_hand);
            }
            st.log.answers = nested.log.answers;
            st.log.cursor = nested.log.cursor;
            let dest = st.w().leave_card(saved);
            c.set_fuel(fuel)?;
            return Ok(dest);
        }
    };
    let (res, inner, left) =
        c.call_entry(nested, card, entry, export::OP_RUN, player_id, &[], false);
    let st = c.st_mut();
    st.world = inner.world;
    if let Some(w) = st.world.as_mut() {
        w.set_play_from_hand(was_from_hand);
    }
    st.log = inner.log;
    if inner.asked.is_some() {
        st.asked = inner.asked;
    }
    if inner.host_request.is_some() {
        st.host_request = inner.host_request;
    }
    let dest = st.w().leave_card(saved);
    c.set_fuel(left)?;
    match res {
        Ok(_) => Ok(dest),
        Err(e) if e.needs_input() => Ok(abi::EXIT_NEED_INPUT),
        Err(e) => Err(e),
    }
}

/// Cross-card applicability query (docs/ACTIVATION.md §3): does the named
/// entry of `card_id` admit for `player_id` right now?
///
/// Evaluates that entry's condition + residual guard / play gate through
/// `admits` and does **not** run its body. Probe mode: a residual that would
/// prompt answers `false` (the same way [`RuleError::GuardPrompted`] folds an
/// eligibility scan to "not eligible").
///
/// The entry is addressed by its stable internal slug (`ManifestOn::id`), not
/// by a positional `(kind, trigger)` pair -- that is what removes "which of
/// this card's three hooks?" ambiguity. An unnamed or unknown id answers `0`.
pub fn query_guard<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    p: i32,
    n: i32,
    ep: i32,
    el: i32,
) -> Result<i32, HostError> {
    let id = guest_str(c, p, n)?;
    let entry_id = guest_str(c, ep, el)?;
    let rules = c
        .st()
        .rules
        .clone()
        .ok_or_else(|| HostError::trap("query_guard unavailable here"))?;
    let Some(card) = rules.by_id(&id) else {
        return Ok(0);
    };
    let Some(info) = rules.card(card) else {
        return Ok(0);
    };
    if c.st().depth >= MAX_NESTING {
        return Ok(0);
    }
    // Named-entry lookup (docs/ACTIVATION.md §3). `entry::PRESS` is reserved:
    // it resolves the first declared Play entry (`first_play_entry`), which is
    // authoritative for the engine's play and press paths. Any other id must be
    // a declared slug; unnamed / unknown is not externally addressable and fails
    // closed.
    let entry = if entry_id == card_sdk::abi::entry::PRESS {
        match info.first_play_entry() {
            Some(e) => e,
            None => return Ok(0),
        }
    } else {
        match info.entry_by_id(&entry_id) {
            Some(e) => e,
            None => return Ok(0),
        }
    };
    let kind = match info.on.get(entry as usize) {
        Some(o) => OnKind::from_i32(o.kind).unwrap_or(OnKind::Play),
        None => return Ok(0),
    };
    Ok(query_guard_entry(c, player_id, &id, card, entry, kind)? as i32)
}

/// Serve the running activation's declared argument as `postcard` bytes
/// (docs/ACTIVATION.md §2). `out_ptr = 0` asks for the size only -- the
/// `group_skills` / `out_buf` shape.
pub fn declared_arg<C: HostCtx>(c: &mut C, out_ptr: i32, cap: i32) -> Result<i32, HostError> {
    let bytes = c.st().declared.clone();
    let n = bytes.len() as i32;
    if out_ptr == 0 || cap < n {
        return Ok(n);
    }
    if n > 0 {
        c.write_guest(out_ptr, &bytes)?;
    }
    Ok(n)
}

/// [`admits`] for one entry: condition + residual guard / play gate, body
/// never run, probe mode.
fn query_guard_entry<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    id: &str,
    card: i32,
    entry: i32,
    kind: OnKind,
) -> Result<bool, HostError> {
    let rules = c
        .st()
        .rules
        .clone()
        .ok_or_else(|| HostError::trap("query_guard unavailable here"))?;
    let condition = rules.condition(card, entry);
    // The probe asks the question the invocation would answer: the target's
    // own instance (a hand card has none) and the target as `trigger_card`, so
    // a reaction-shaped condition (`trigger_card != 0 && …`) sees the same
    // frame an `invoke_entry` would open (docs/rulebook/spec/abi/G13 §4.6).
    let instance = {
        let world = c.st().wr();
        world
            .field_instances(player_id)
            .into_iter()
            .chain(world.field_instances(game_core::state::BOARD_OWNER))
            // A marked instance answers for its effective card (G05 §6.2).
            .find(|(uid, cid)| world.effective_card_at(*uid).unwrap_or_else(|| cid.clone()) == id)
            .map_or(-1, |(uid, _)| uid)
    };
    let scope;
    let scope: Option<&crate::condition::WindowScope> = if condition.is_some() {
        let mut win = crate::condition::fill_window_ambient(c.st().wr(), player_id);
        win.trigger_card = i64::from(card);
        scope = crate::condition::window_scope_owned(win);
        Some(&scope)
    } else {
        None
    };
    let cand = crate::condition::fill_candidate(c.st().wr(), player_id, id, false);
    if kind == OnKind::Play {
        // The Play gate answers `Option<Msg>` (None = playable) -- `admits_gate`.
        let asked = crate::condition::admits_gate(
            condition,
            scope,
            &cand,
            || (),
            || -> Result<Option<()>, HostError> {
                let mut world = c.st().wr().clone();
                world.enter_invoke(id, instance);
                let depth = c.st().depth + 1;
                let nested = HostState::new(rules.clone(), world, Default::default(), depth);
                let (res, _inner, left) =
                    c.call_entry(nested, card, entry, export::OP_GUARD, player_id, &[], true);
                c.set_fuel(left)?;
                let playable = matches!(res, Ok(CallOut::Msg(None)) | Ok(CallOut::Code(0)));
                Ok(if playable { None } else { Some(()) })
            },
        );
        return Ok(matches!(asked, Ok(None)));
    }
    // A residual guard answers 0/1. Probe mode: a pause is "does not admit".
    let asked: Result<bool, ()> = crate::condition::admits(condition, scope, &cand, || {
        let mut world = c.st().wr().clone();
        world.enter_invoke(id, instance);
        let depth = c.st().depth + 1;
        let nested = HostState::new(rules.clone(), world, Default::default(), depth);
        let (res, _inner, left) =
            c.call_entry(nested, card, entry, export::OP_GUARD, player_id, &[], false);
        let _ = c.set_fuel(left);
        match res {
            Ok(CallOut::Code(v)) => Ok(v != 0),
            Ok(CallOut::Msg(None)) => Ok(true),
            // Would prompt, or trapped: not eligible (probe mode).
            _ => Ok(false),
        }
    });
    Ok(asked.unwrap_or(false))
}

pub fn schedule_turn_end<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    mode: i32,
    ip: i32,
    il: i32,
) -> Result<(), HostError> {
    let entry = guest_str(c, ip, il)?;
    c.st_mut()
        .w()
        .schedule_turn_end(player_id, mode & 1 != 0, mode & 2 != 0, &entry);
    Ok(())
}

pub fn set_no_money_loss<C: HostCtx>(c: &mut C, player_id: i32) -> Result<(), HostError> {
    c.st_mut().w().set_no_money_loss(player_id);
    Ok(())
}

pub fn set_fixed_roll<C: HostCtx>(c: &mut C, n: i32, source: i32) -> Result<(), HostError> {
    c.st_mut().w().set_fixed_roll(n, source);
    Ok(())
}

pub fn fixed_roll<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().fixed_roll())
}

pub fn set_next_steps<C: HostCtx>(c: &mut C, player_id: i32, n: i32) -> Result<(), HostError> {
    c.st_mut().w().set_next_steps(player_id, n);
    Ok(())
}

pub fn turn_main_steps<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().turn_main_steps())
}

/// Generic marker-cap move. The name is data; dumb storage fold.
pub fn add_marker_max<C: HostCtx>(
    c: &mut C,
    player_id: i32,
    name: &str,
    n: i32,
) -> Result<i32, HostError> {
    Ok(c.st_mut().w().add_marker_max(player_id, name, n))
}

pub fn set_roller<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    // Flatten boundary: wire `i32` -> typed. Negative = no claim.
    c.st_mut().w().set_roller(if v >= 0 {
        Some(game_kinds::Seat(v))
    } else {
        None
    });
    Ok(())
}

pub fn set_steps<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_steps(v);
    Ok(())
}

pub fn set_reverse<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_reverse(v != 0);
    Ok(())
}

/// `ruleset_plan_claim` -- a card claimed the move at the pre-dice pass.
pub fn plan_claim<C: HostCtx>(c: &mut C) -> Result<(), HostError> {
    c.st_mut().w().set_plan_claimed();
    Ok(())
}

/// `ruleset_plan_claimed` -- has any card claimed this move (1 / 0)?
pub fn plan_claimed<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().plan_claimed() as i32)
}

pub fn set_signed<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_signed(v != 0);
    Ok(())
}

pub fn set_stop_at<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    // Flatten boundary: wire `i32` -> `Option<Tile>`. Negative = clear.
    c.st_mut().w().set_stop_at(if v >= 0 {
        Some(game_kinds::Tile(v))
    } else {
        None
    });
    Ok(())
}

pub fn set_parity<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_parity(v);
    Ok(())
}

pub fn set_settles<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_settles(v != 0);
    Ok(())
}

pub fn set_no_buy<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_no_buy(v != 0);
    Ok(())
}

pub fn set_kind<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_kind(v);
    Ok(())
}

pub fn set_trigger_target<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_trigger_target(v);
    Ok(())
}

pub fn set_trigger_cancelled<C: HostCtx>(c: &mut C) -> Result<(), HostError> {
    c.st_mut().w().set_trigger_cancelled();
    Ok(())
}

pub fn set_teleport_to<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    // Flatten boundary: wire `i32` -> `Option<Tile>`. Negative = walk / clear.
    c.st_mut().w().set_teleport_to(if v >= 0 {
        Some(game_kinds::Tile(v))
    } else {
        None
    });
    Ok(())
}

pub fn set_start<C: HostCtx>(c: &mut C, t: i32, p: i32, n: i32) -> Result<(), HostError> {
    let reason = guest_str(c, p, n)?;
    // Flatten boundary: wire `i32` -> `Option<Tile>`. Negative = own tile.
    c.st_mut().w().set_start(
        if t >= 0 {
            Some(game_kinds::Tile(t))
        } else {
            None
        },
        &reason,
    );
    Ok(())
}

pub fn set_base_dice<C: HostCtx>(
    c: &mut C,
    count: i32,
    sides: i32,
    p: i32,
    n: i32,
) -> Result<(), HostError> {
    let reason = guest_str(c, p, n)?;
    c.st_mut().w().set_base_dice(count, sides, &reason);
    Ok(())
}

pub fn add_base_dice<C: HostCtx>(
    c: &mut C,
    count: i32,
    sides: i32,
    p: i32,
    n: i32,
) -> Result<(), HostError> {
    let reason = guest_str(c, p, n)?;
    c.st_mut().w().add_base_dice(count, sides, &reason);
    Ok(())
}

pub fn add_extra_dice<C: HostCtx>(
    c: &mut C,
    count: i32,
    sides: i32,
    p: i32,
    n: i32,
) -> Result<(), HostError> {
    let reason = guest_str(c, p, n)?;
    c.st_mut().w().add_extra_dice(count, sides, &reason);
    Ok(())
}

/// `plan::set_direction_dice` -- roll the direction die from the world RNG and
/// aim the walk by its parity (W3-KAORU-02, C-Q47).
pub fn set_direction_dice<C: HostCtx>(c: &mut C, count: i32, sides: i32) -> Result<(), HostError> {
    c.st_mut().w().set_direction_dice(count, sides);
    Ok(())
}

pub fn direction_roll<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().direction_roll().unwrap_or(i32::MIN))
}

pub fn set_tag<C: HostCtx>(c: &mut C, kp: i32, kl: i32, v: i32) -> Result<(), HostError> {
    let key = guest_str(c, kp, kl)?;
    c.st_mut().w().set_tag(&key, v);
    Ok(())
}

/// v78: `set_tag` with the key as an intern id. The host stores the id as the
/// tag key's decimal spelling (the guest's `write_filter_value` resolves the
/// id to a known name via a small table and calls the string form instead;
/// this import exists for the wire and for tests).
pub fn set_tag_id<C: HostCtx>(c: &mut C, key_id: i32, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_tag(&key_id.to_string(), v);
    Ok(())
}

/// v78: host-supplied recorded roll (wire `i32::MIN` when none). The host
/// fills this before a Filter raise that would have rolled dice.
/// Flatten boundary: `Option<i32>` <-> wire `i32`.
pub fn recorded_roll<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().recorded_roll().unwrap_or(i32::MIN))
}

pub fn set_min_roll<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    // Flatten boundary: wire `i32` -> `Option<i32>`. `0` = no floor.
    c.st_mut()
        .w()
        .set_min_roll(if v > 0 { Some(v) } else { None });
    Ok(())
}

pub fn set_extra_steps<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_extra_steps(v);
    Ok(())
}

pub fn add_extra_steps<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().add_extra_steps(v);
    Ok(())
}

pub fn clear_steps<C: HostCtx>(c: &mut C) -> Result<(), HostError> {
    c.st_mut().w().clear_steps();
    Ok(())
}

pub fn set_forced<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_forced(v != 0);
    Ok(())
}

pub fn set_main_override<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_main_override(v != 0);
    Ok(())
}

pub fn void_walk<C: HostCtx>(c: &mut C) -> Result<(), HostError> {
    c.st_mut().w().void_walk();
    Ok(())
}

pub fn move_planned_teleport<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().move_planned_teleport())
}

pub fn move_pay_factor<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().move_pay_factor())
}

pub fn move_rent_factor<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().move_rent_factor())
}

pub fn move_effective_steps<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().move_effective_steps())
}

pub fn move_forced<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().move_forced() as i32)
}

pub fn trig_move_rolled<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trig_move_rolled() as i32)
}

pub fn trig_move_effective_steps<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trig_move_effective_steps())
}

pub fn nearest_tile_on_axis<C: HostCtx>(c: &mut C, tile: i32, axis: i32) -> Result<i32, HostError> {
    Ok(c.st().wr().nearest_tile_on_axis(tile, axis))
}

pub fn farthest_tile_on_axis<C: HostCtx>(
    c: &mut C,
    tile: i32,
    axis: i32,
) -> Result<i32, HostError> {
    Ok(c.st().wr().farthest_tile_on_axis(tile, axis))
}

pub fn move_tag<C: HostCtx>(c: &mut C, kp: i32, kl: i32) -> Result<i32, HostError> {
    let key = guest_str(c, kp, kl)?;
    Ok(c.st().wr().move_tag(&key))
}

pub fn set_settle_tile<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_settle_tile(v);
    Ok(())
}

pub fn set_pay_factor<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_pay_factor(v);
    Ok(())
}

pub fn set_rent_factor<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_rent_factor(v);
    Ok(())
}

pub fn set_can_build<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_can_build(v != 0);
    Ok(())
}

/// Legacy move-plan writes; no-ops with the MovePlan flags removed.
pub fn set_no_build<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_no_build(v != 0);
    Ok(())
}

/// Legacy move-plan write; no-op with the MovePlan flags removed.
pub fn set_build_anywhere<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_build_anywhere(v != 0);
    Ok(())
}

pub fn set_settle_as_agent<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_settle_as_agent(v != 0);
    Ok(())
}

pub fn plan_add_follower<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().plan_add_follower(v);
    Ok(())
}

pub fn set_more_steps<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().w().set_more_steps(v);
    Ok(())
}

pub fn move_stop_at<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    // Flatten boundary: `Option<Tile>` -> wire `i32` (`-1` = none).
    Ok(c.st().wr().move_stop_at().map(|t| t.0).unwrap_or(-1))
}

pub fn move_stopped<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().move_stopped() as i32)
}

pub fn move_parity<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().move_parity())
}

pub fn move_settles<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().move_settles() as i32)
}

pub fn move_kind<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().move_kind())
}

pub fn move_steps<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().move_steps())
}

pub fn move_remaining<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().move_remaining())
}

pub fn move_total<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().move_total())
}

pub fn move_dir<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().move_dir())
}

// -- cross-card messages ----------------------------------------------------

/// Resolve `Target` to the receiver instance uids that could answer, in field
/// order. `Uid` names one; `Card` names the first field copy of that card id on
/// that seat; `Board` names a standing board-owned rule by id -- a tile rule
/// (`tile:circle`), a mark owner (`mark:cp`), an active event, a status host.
/// They all live in the one `BOARD_OWNER` list, so the id is what
/// disambiguates.
fn resolve_receivers<C: HostCtx>(c: &C, target: &abi::Target) -> Vec<(i32, String)> {
    let w = c.st().wr();
    match target {
        abi::Target::Uid(uid) => {
            // The rule id comes from whichever listing owns the instance.
            let uid = *uid;
            let mut hit = Vec::new();
            for p in 0..w.player_count() {
                for (u, id) in w.field_instances(p) {
                    if u == uid {
                        hit.push((u, id));
                        return hit;
                    }
                }
            }
            // Board-owned standing rules (tile / event / mark / status).
            for (u, id) in w.field_instances(game_core::state::BOARD_OWNER) {
                if u == uid {
                    hit.push((u, id));
                    return hit;
                }
            }
            hit
        }
        abi::Target::Card { player, card } => w
            .field_instances(*player)
            .into_iter()
            .filter(|(_, id)| id == card)
            .collect(),
        abi::Target::Board(id) => w
            .field_instances(game_core::state::BOARD_OWNER)
            .into_iter()
            .filter(|(_, rid)| rid == id)
            .collect(),
    }
}

/// `ctx::send` -- deliver `name`/`payload` to the addressed receiver's
/// `On::Message` entry and return its reply.
///
/// **Returns 0** when there is no receiver, no matching message name, or the
/// entry's pre-guard rejects (documented contract: "no receiver / no matching
/// name / pre-guard reject → 0"). The **first admitted** receiver in field
/// order answers. The handler does **not** flash the card.
pub fn send<C: HostCtx>(
    c: &mut C,
    tp: i32,
    tl: i32,
    np: i32,
    nl: i32,
    pp: i32,
    pl: i32,
) -> Result<i32, HostError> {
    let tbytes = c.read_guest(tp, tl)?;
    let target: abi::Target = postcard::from_bytes(&tbytes)
        .map_err(|_| HostError::trap("guest target is not Target postcard"))?;
    let name = guest_str(c, np, nl)?;
    let pbytes = c.read_guest(pp, pl)?;
    let payload: abi::Message = postcard::from_bytes(&pbytes)
        .map_err(|_| HostError::trap("guest payload is not Message postcard"))?;

    let rules = c
        .st()
        .rules
        .clone()
        .ok_or_else(|| HostError::trap("send unavailable here"))?;

    // Sender context for the handler (`ctx::message::*`).
    let sender_uid = c.st().wr().self_uid();
    let sender_seat = c.st().wr().turn_player();

    for (uid, rule_id) in resolve_receivers(c, &target) {
        let Some(card) = rules.by_id(&rule_id) else {
            continue;
        };
        let Some(info) = rules.card(card) else {
            continue;
        };
        // The `On::Message` entry whose `messages` list contains `name`.
        let Some(entry) = info.on.iter().enumerate().find_map(|(i, o)| {
            (o.kind == OnKind::Message as i32 && o.messages.iter().any(|m| m == &name))
                .then_some(i as i32)
        }) else {
            continue;
        };
        // Pre-guard reject: this entry is not a receiver.
        if let Some(condition) = rules.condition(card, entry) {
            let cand = crate::condition::fill_candidate(c.st().wr(), sender_seat, &info.id, false);
            if !crate::condition::admits_condition(Some(condition), None, &cand) {
                continue;
            }
        }
        if c.st().depth >= MAX_NESTING {
            return Err(HostError::trap(format!(
                "send nested deeper than {MAX_NESTING}"
            )));
        }
        let st = c.st_mut();
        // The handler runs **as the receiver instance** (user ruling
        // 2026-10-10: the tile-mark owner answers `"place"` and binds units to its own
        // counter). `enter_card` would start a fresh uid like `invoke_skill`;
        // pin `current_uid` to the resolved receiver so `ctx::place_mark`
        // stamps `instance = the tile-mark owner` and `ctx::self_uid()` is that card.
        let saved = st.w().enter_card(&rule_id);
        st.w().set_self_uid(uid);
        let was_from_hand = st.w().play_from_hand();
        st.w().set_play_from_hand(false);
        let mut nested = HostState::new(
            rules.clone(),
            st.world.take().expect("world present"),
            std::mem::take(&mut st.log),
            st.depth + 1,
        );
        // Stash the message context; the handler reads it via `ctx::message`.
        nested.msg_sender_uid = sender_uid;
        nested.msg_sender_seat = sender_seat;
        nested.msg_name = name.clone();
        nested.msg = payload.clone();
        nested.msg_reply = 0;
        let (res, inner, left) =
            c.call_entry(nested, card, entry, export::OP_RUN, sender_seat, &[], false);
        let st = c.st_mut();
        st.world = inner.world;
        if let Some(w) = st.world.as_mut() {
            w.set_play_from_hand(was_from_hand);
        }
        st.log = inner.log;
        if inner.asked.is_some() {
            st.asked = inner.asked;
        }
        if inner.host_request.is_some() {
            st.host_request = inner.host_request;
        }
        let reply = inner.msg_reply;
        let _ = st.w().leave_card(saved);
        c.set_fuel(left)?;
        match res {
            Ok(_) => return Ok(reply),
            Err(e) if e.needs_input() => return Ok(abi::EXIT_NEED_INPUT),
            Err(e) => return Err(e),
        }
    }
    Ok(0)
}

/// The sender's instance uid (`ctx::message::sender_uid`).
pub fn msg_sender_uid<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().msg_sender_uid)
}

/// The sender's seat (`ctx::message::sender_seat`).
pub fn msg_sender_seat<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().msg_sender_seat)
}

/// The message name being handled. Two-call string pattern: `p`/`n` are the
/// guest buffer; `(0,0)` returns the byte length needed.
pub fn msg_name<C: HostCtx>(c: &mut C, p: i32, n: i32) -> Result<i32, HostError> {
    let s = c.st().msg_name.clone();
    write_str(c, &s, p, n)
}

pub fn msg_arg0<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().msg.arg0)
}
pub fn msg_arg1<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().msg.arg1)
}
pub fn msg_arg2<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().msg.arg2)
}
pub fn msg_tile<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().msg.tile)
}
pub fn msg_seat<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().msg.seat)
}

/// The payload text.
pub fn msg_text<C: HostCtx>(c: &mut C, p: i32, n: i32) -> Result<i32, HostError> {
    let s = c.st().msg.text.clone();
    write_str(c, &s, p, n)
}

/// Set the reply the sender receives.
pub fn msg_reply<C: HostCtx>(c: &mut C, v: i32) -> Result<(), HostError> {
    c.st_mut().msg_reply = v;
    Ok(())
}

/// Two-call string export: write `s` into the guest buffer when it fits,
/// returning the byte length the guest should allocate.
fn write_str<C: HostCtx>(c: &mut C, s: &str, p: i32, n: i32) -> Result<i32, HostError> {
    let bytes = s.as_bytes();
    if p != 0 && n >= bytes.len() as i32 {
        c.write_guest(p, bytes)?;
    }
    Ok(bytes.len() as i32)
}

/// Two-call string pattern like [`msg_name`].
pub fn trig_name<C: HostCtx>(c: &mut C, p: i32, n: i32) -> Result<i32, HostError> {
    let s = c.st().wr().trigger().name.clone().unwrap_or_default();
    write_str(c, &s, p, n)
}

/// 真奈 join: the seat self-targeted effects of counters answering this link
/// are redirected to (「改为你」). `-1` outside a join.
pub fn join_redirect_target<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger_join_redirect().unwrap_or(-1))
}

/// 真奈 join: mark that a joiner used the redirect (shielded the target), so
/// the join opener knows not to take its fallback draw.
pub fn set_join_used<C: HostCtx>(c: &mut C) -> Result<(), HostError> {
    c.st_mut().w().set_trigger_join_used();
    Ok(())
}

// -- G06 join window -----------------------------------------------------

/// The opener when this counter answers inside a join window, `-1` else.
pub fn join_opener<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger_join().map(|j| j.opener).unwrap_or(-1))
}

/// The participating seats of the window this link answers (postcard `Vec`).
pub fn join_seats<C: HostCtx>(c: &mut C, buf: i32, cap: i32) -> Result<i32, HostError> {
    let list: Vec<i32> = c
        .st()
        .wr()
        .trigger_join()
        .map(|j| j.seats)
        .unwrap_or_default();
    let bytes = postcard::to_allocvec(&list)
        .map_err(|e| HostError::trap(format!("join_seats encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

/// This joiner's counter shields the opener: marks `used` and answers `1`.
/// Idempotent; `0` outside a join.
pub fn join_shield<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    if c.st().wr().trigger_join().is_none() {
        return Ok(0);
    }
    c.st_mut().w().set_trigger_join_shield();
    Ok(1)
}

/// Opener side: build and settle the nested join round on this link. Always
/// applied (the routine runs on every pass); answers `1`. Once the window is
/// open the call answers from the flag -- the body re-run past a join must not
/// rebuild the round.
pub fn join_open<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    if c.st().wr().trigger_join().is_some_and(|j| j.opened) {
        // Consume the logged answer for alignment with the replay.
        let st = c.st_mut();
        if st.log.answers.get(st.log.cursor).is_some() {
            let answer = st.log.cursor;
            let condition = st
                .log
                .last
                .get(&answer)
                .or_else(|| st.log.journal.iter().find(|e| e.slot == answer))
                .map(|e| (*e.condition).clone());
            let after_money = st.log.last.get(&answer).and_then(|e| e.after_money.clone());
            let after_pos = st
                .log
                .last
                .get(&answer)
                .and_then(|e| e.after_pos.map(|pos| (e.player, pos)));
            st.w().after_host(
                answer,
                condition.as_ref(),
                after_money.as_deref(),
                after_pos,
            );
            st.log.cursor += 1;
        }
        return Ok(1);
    }
    if c.st().wr().trigger().joined_in_window {
        // Declared inside the window it is answering: one window per link.
        // The outer round already offered every seat against this same link,
        // and the outer report is what this body's readers see (design G06
        // §6.4). No request is logged for this, so nothing is consumed here.
        return Ok(1);
    }
    let at = c.st().wr().trigger().seq.saturating_sub(1) as i32;
    crate::inline::request_always(
        c,
        crate::HostRequest::JoinOpen { at },
        crate::inline::Pause::Sentinel,
    )
}

/// Opener side, after `open()`: the round was built.
pub fn join_opened<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger_join().is_some_and(|j| j.opened) as i32)
}

/// Opener side: how many seats declared (bars the fallback).
pub fn join_joiner_count<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st()
        .wr()
        .trigger_join()
        .map(|j| j.declared.iter().filter(|&&d| d).count() as i32)
        .unwrap_or(0))
}

/// The declared seats in declaration order, or `-1` at `i`.
fn joiner_at<C: HostCtx>(c: &mut C, i: i32) -> Option<(i32, usize)> {
    let j = c.st().wr().trigger_join()?;
    if i < 0 {
        return None;
    }
    let mut seen = 0usize;
    for (k, &d) in j.declared.iter().enumerate() {
        if d {
            if seen == i as usize {
                return Some((j.seats[k], k));
            }
            seen += 1;
        }
    }
    None
}

/// Opener side: the `i`-th declarer, `-1` when none.
pub fn join_joiner<C: HostCtx>(c: &mut C, i: i32) -> Result<i32, HostError> {
    Ok(joiner_at(c, i).map(|(seat, _)| seat).unwrap_or(-1))
}

/// Opener side: did declaration `i` land and shield?
pub fn join_joiner_shielded<C: HostCtx>(c: &mut C, i: i32) -> Result<i32, HostError> {
    let Some((_, k)) = joiner_at(c, i) else {
        return Ok(0);
    };
    Ok(c.st()
        .wr()
        .trigger_join()
        .is_some_and(|j| j.used.get(k).copied().unwrap_or(false)) as i32)
}

/// Opener side: the designation declaration `i` named, `-1` when none.
pub fn join_designation<C: HostCtx>(c: &mut C, i: i32) -> Result<i32, HostError> {
    let Some((_, k)) = joiner_at(c, i) else {
        return Ok(-1);
    };
    Ok(c.st()
        .wr()
        .trigger_join()
        .and_then(|j| j.designated.get(k).copied())
        .unwrap_or(-1))
}

// -- G06 pending readers / history ---------------------------------------

/// Declared, unresolved negating answers on this link.
pub fn trigger_pending_negation<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().pending_negation)
}

/// Did the in-flight payment reach its `PaySplitAt` stage (NFO-CANCEL-01)?
pub fn trigger_pay_split_ran<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().pay_split_ran() as i32)
}

/// The activation this raise belongs to (stamped by `counteract`; 0 outside a
/// routine).
pub fn trigger_activation_ordinal<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().activation_ordinal)
}

/// Did the abnormal this trigger announces hold the move? Meaningful only on
/// the `effect` / `abnormal` raises of an abnormal.
pub fn trigger_abnormal_blocked<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().abnormal_blocked as i32)
}

/// Did an abnormal land somewhere in this move's span?
pub fn trigger_move_abnormal<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    let t = c.st().wr();
    Ok((t.trigger().mv.as_ref().is_some_and(|m| m.abnormal) || t.turn_move_abnormal()) as i32)
}

/// The turn's dice-immunity flag.
pub fn dice_immune<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().turn_dice_immune() as i32)
}

/// Set the turn's dice-immunity flag; answers the previous value.
pub fn set_dice_immune<C: HostCtx>(c: &mut C, on: i32) -> Result<i32, HostError> {
    Ok(c.st_mut().w().set_turn_dice_immune(on != 0) as i32)
}

/// An extreme is armed on this play or declared on this link.
pub fn trigger_extreme_armed<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().extreme_armed as i32)
}

/// The card whose effect this link is (two-call string pattern).
pub fn trigger_subject_card<C: HostCtx>(c: &mut C, p: i32, n: i32) -> Result<i32, HostError> {
    let s = c
        .st()
        .wr()
        .trigger()
        .subject_card
        .clone()
        .unwrap_or_default();
    write_str(c, &s, p, n)
}

/// The card a copied counter link plays (two-call string pattern).
pub fn trigger_link_copied<C: HostCtx>(c: &mut C, p: i32, n: i32) -> Result<i32, HostError> {
    let s = c.st().wr().trigger().copied.clone().unwrap_or_default();
    write_str(c, &s, p, n)
}

/// The offered link's depth, 0 = the effect's own link.
pub fn trigger_chain_depth<C: HostCtx>(c: &mut C) -> Result<i32, HostError> {
    Ok(c.st().wr().trigger().seq.saturating_sub(1) as i32)
}

/// The kind spelling of the link at depth `i` from the root (`""` when none).
pub fn trigger_answered_kind<C: HostCtx>(
    c: &mut C,
    i: i32,
    p: i32,
    n: i32,
) -> Result<i32, HostError> {
    let s = usize::try_from(i)
        .ok()
        .and_then(|i| c.st().wr().trigger().answered_kinds.get(i).copied())
        .map(|k| k.spelling().into_owned())
        .unwrap_or_default();
    write_str(c, &s, p, n)
}

/// Distinct players who declared a [反击] against `seat` this turn
/// (postcard `Vec`, declaration order).
pub fn countered_by_this_turn<C: HostCtx>(
    c: &mut C,
    seat: i32,
    buf: i32,
    cap: i32,
) -> Result<i32, HostError> {
    let mut out: Vec<i32> = Vec::new();
    for r in &c.st().wr().counteracted_records() {
        if r.countered == seat && !out.contains(&r.declarer) {
            out.push(r.declarer);
        }
    }
    let bytes = postcard::to_allocvec(&out)
        .map_err(|e| HostError::trap(format!("countered encode: {e}")))?;
    if bytes.len() as i32 <= cap {
        c.write_guest(buf, &bytes)?;
    }
    Ok(bytes.len() as i32)
}

#[cfg(test)]
mod deal_tests {
    use super::{pack_deal, unpack_deal};

    /// `i32::MIN` means "leave the deal's field alone" and must survive the
    /// pack/unpack round-trip as `i32::MIN` -- never as 0 (a raze) or -2.
    #[test]
    fn unset_fields_round_trip_as_unset() {
        let (_, owner, houses, _) = unpack_deal(pack_deal(false, i32::MIN, i32::MIN, false));
        assert_eq!(owner, i32::MIN, "unset owner must stay unset");
        assert_eq!(houses, i32::MIN, "unset houses must stay unset, not 0");
    }

    /// A real 0 houses (razed) is a value and must not collapse into unset.
    #[test]
    fn zero_houses_is_not_unset() {
        let (_, _, houses, _) = unpack_deal(pack_deal(false, i32::MIN, 0, false));
        assert_eq!(houses, 0, "a raze must stay a raze");
    }

    #[test]
    fn owner_and_houses_round_trip() {
        for (owner, houses) in [(0i32, 0i32), (-1, 4), (3, 2), (7, 14)] {
            let (c, o, h, m) = unpack_deal(pack_deal(true, owner, houses, true));
            assert!(c && m);
            assert_eq!((o, h), (owner, houses), "owner={owner} houses={houses}");
        }
    }
}
