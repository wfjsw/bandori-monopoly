//! `status:build_off` -- persistent [盖房免除N] player layers.
//!
//! A build uses one layer of each amount, not every layer of that amount. The
//! host is board-owned so the layers keep working after the granting card has
//! left the field. `BuildAfter` is raised only after the house commits, so a
//! cancelled or otherwise uncompleted build leaves the layers untouched.

use card_sdk::ctx::{self, trigger};
use card_sdk::{Action, CardDef, On};

/// The trainee guide's [盖房免除1000] layers (existing player-state key).
pub const KEY_1000: &str = "trainee_guide.buildOff";
/// The Ranger's [盖房免除2000] layers (existing player-state key).
pub const KEY_2000: &str = "ranger.buildOff";

const ACTIVE: &str =
    "state(actor,'trainee_guide.buildOff') > 0 || state(actor,'ranger.buildOff') > 0";

/// The persistent build-discount listener. One instance is bound to the board
/// owner; the raise actor identifies the player whose layers apply.
pub const STATUS_BUILD_OFF: CardDef = CardDef::new(
    "status:build_off",
    &[
        On::Action(Action::BuildBefore("card.placed && (state(actor,'trainee_guide.buildOff') > 0 || state(actor,'ranger.buildOff') > 0)", None, before_build)),
        On::Action(Action::BuildAfter("card.placed && (state(actor,'trainee_guide.buildOff') > 0 || state(actor,'ranger.buildOff') > 0)", None, after_build)).silent(),
    ],
)
.board_role("status");

/// Add `layers` of the [盖房免除N] status for `amount` (1000 or 2000).
pub fn add(player_id: i32, amount: i32, layers: i32) {
    ctx::state::add(player_id, key(amount), layers);
}

/// Read the player's [盖房免除N] layers for `amount` (1000 or 2000).
pub fn get(player_id: i32, amount: i32) -> i32 {
    ctx::state::get(player_id, key(amount))
}

fn key(amount: i32) -> &'static str {
    match amount {
        1000 => KEY_1000,
        2000 => KEY_2000,
        _ => unreachable!("unsupported build discount amount"),
    }
}

fn before_build(_owner: i32) -> card_sdk::Asked {
    let player_id = trigger::player_id();
    let mut discount = 0;
    // Only one layer of each distinct amount contributes to a single build.
    if get(player_id, 1000) > 0 {
        discount += 1000;
    }
    if get(player_id, 2000) > 0 {
        discount += 2000;
    }
    if discount > 0 {
        ctx::set_build_discount(discount + ctx::build_discount(), 1);
    }
    Ok(())
}

fn after_build(_owner: i32) -> card_sdk::Asked {
    let player_id = trigger::player_id();
    // BuildAfter is a post-commit hook; do not peel on a cancelled build.
    if get(player_id, 1000) > 0 {
        ctx::state::add(player_id, KEY_1000, -1);
    }
    if get(player_id, 2000) > 0 {
        ctx::state::add(player_id, KEY_2000, -1);
    }
    Ok(())
}

#[cfg(kani)]
#[inline(always)]
pub fn before_build_kani(player_id: i32) -> card_sdk::Asked {
    before_build(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn after_build_kani(player_id: i32) -> card_sdk::Asked {
    after_build(player_id)
}
