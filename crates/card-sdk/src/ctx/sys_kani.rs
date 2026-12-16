//! Kani-side `sys` surface: plain Rust wrappers over [`crate::kani_host`].
//! Signatures match the `extern` block in `sys.rs` exactly.

use crate::kani_host::{self, Args, Op};

pub fn roll(player_id: i32, count: i32, sides: i32, purpose: i32, source: i32) -> i32 {
    kani_host::call_i32(Op::roll, [player_id, count, sides, purpose, source, 0])
}

pub fn roll_direct(player_id: i32, count: i32, sides: i32, purpose: i32, source: i32) -> i32 {
    kani_host::call_i32(
        Op::roll_direct,
        [player_id, count, sides, purpose, source, 0],
    )
}

pub fn log(player_id: i32, ptr: i32, len: i32) {
    kani_host::call_unit(Op::log, [player_id, ptr, len, 0, 0, 0]);
}

pub fn effect(player_id: i32, ptr: i32, len: i32) {
    kani_host::call_unit(Op::effect, [player_id, ptr, len, 0, 0, 0]);
}

pub fn flash() {
    kani_host::call_unit(Op::flash, [0, 0, 0, 0, 0, 0]);
}

pub fn no_flash() {
    kani_host::call_unit(Op::no_flash, [0, 0, 0, 0, 0, 0]);
}

pub fn flash_card(cp: i32, cl: i32, p: i32, n: i32) {
    kani_host::call_unit(Op::flash_card, [cp, cl, p, n, 0, 0]);
}

pub fn flash_card_keyed(kp: i32, kl: i32, cp: i32, cl: i32, p: i32, n: i32) {
    kani_host::call_unit(Op::flash_card_keyed, [kp, kl, cp, cl, p, n]);
}

pub fn flash_tile(tile: i32, p: i32, n: i32) {
    kani_host::call_unit(Op::flash_tile, [tile, p, n, 0, 0, 0]);
}

pub fn tile_count() -> i32 {
    kani_host::call_i32(Op::tile_count, [0, 0, 0, 0, 0, 0])
}

pub fn tile_named(ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::tile_named, [ptr, len, 0, 0, 0, 0])
}

pub fn tile_owner(tile: i32) -> i32 {
    kani_host::call_i32(Op::tile_owner, [tile, 0, 0, 0, 0, 0])
}

pub fn tile_at(position: i32) -> i32 {
    kani_host::call_i32(Op::tile_at, [position, 0, 0, 0, 0, 0])
}

pub fn position_of_tile(tile: i32) -> i32 {
    kani_host::call_i32(Op::position_of_tile, [tile, 0, 0, 0, 0, 0])
}

pub fn tile_extra_count(tile: i32) -> i32 {
    kani_host::call_i32(Op::tile_extra_count, [tile, 0, 0, 0, 0, 0])
}

pub fn self_position() -> i32 {
    kani_host::call_i32(Op::self_position, [0, 0, 0, 0, 0, 0])
}

pub fn player_pos(player_id: i32) -> i32 {
    kani_host::call_i32(Op::player_pos, [player_id, 0, 0, 0, 0, 0])
}

pub fn tile_steps_ahead(player_id: i32, steps: i32) -> i32 {
    kani_host::call_i32(Op::tile_steps_ahead, [player_id, steps, 0, 0, 0, 0])
}

pub fn rent_of(tile: i32) -> i32 {
    kani_host::call_i32(Op::rent_of, [tile, 0, 0, 0, 0, 0])
}

pub fn buy_price(tile: i32) -> i32 {
    kani_host::call_i32(Op::buy_price, [tile, 0, 0, 0, 0, 0])
}

pub fn build_cost(tile: i32) -> i32 {
    kani_host::call_i32(Op::build_cost, [tile, 0, 0, 0, 0, 0])
}

pub fn build_price(tile: i32) -> i32 {
    kani_host::call_i32(Op::build_price, [tile, 0, 0, 0, 0, 0])
}

pub fn build_cost_percent() -> i32 {
    kani_host::call_i32(Op::build_cost_percent, [0, 0, 0, 0, 0, 0])
}

pub fn build_discount() -> i32 {
    kani_host::call_i32(Op::build_discount, [0, 0, 0, 0, 0, 0])
}

pub fn tile_buildable(player_id: i32, tile: i32) -> i32 {
    kani_host::call_i32(Op::tile_buildable, [player_id, tile, 0, 0, 0, 0])
}

pub fn mortgage_value(tile: i32) -> i32 {
    kani_host::call_i32(Op::mortgage_value, [tile, 0, 0, 0, 0, 0])
}

pub fn owned_count(player_id: i32) -> i32 {
    kani_host::call_i32(Op::owned_count, [player_id, 0, 0, 0, 0, 0])
}

pub fn owned_at(player_id: i32, index: i32) -> i32 {
    kani_host::call_i32(Op::owned_at, [player_id, index, 0, 0, 0, 0])
}

pub fn tile_is(tile: i32, kind_ptr: i32, kind_len: i32) -> i32 {
    kani_host::call_i32(Op::tile_is, [tile, kind_ptr, kind_len, 0, 0, 0])
}

pub fn tile_attr(tile: i32, attr_ptr: i32, attr_len: i32) -> i32 {
    kani_host::call_i32(Op::tile_attr, [tile, attr_ptr, attr_len, 0, 0, 0])
}

pub fn tile_in(player_id: i32, tile: i32, class_ptr: i32, class_len: i32) -> i32 {
    kani_host::call_i32(Op::tile_in, [player_id, tile, class_ptr, class_len, 0, 0])
}

pub fn tile_group(tile: i32) -> i32 {
    kani_host::call_i32(Op::tile_group, [tile, 0, 0, 0, 0, 0])
}

pub fn tile_price(tile: i32) -> i32 {
    kani_host::call_i32(Op::tile_price, [tile, 0, 0, 0, 0, 0])
}

pub fn houses_of(tile: i32) -> i32 {
    kani_host::call_i32(Op::houses_of, [tile, 0, 0, 0, 0, 0])
}

pub fn rent_houses_of(tile: i32) -> i32 {
    kani_host::call_i32(Op::rent_houses_of, [tile, 0, 0, 0, 0, 0])
}

pub fn set_houses(tile: i32, n: i32) {
    kani_host::call_unit(Op::set_houses, [tile, n, 0, 0, 0, 0]);
}

pub fn add_house(tile: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::add_house, [tile, n, 0, 0, 0, 0])
}

pub fn mortgaged_of(tile: i32) -> i32 {
    kani_host::call_i32(Op::mortgaged_of, [tile, 0, 0, 0, 0, 0])
}

pub fn set_mortgaged(tile: i32, v: i32) {
    kani_host::call_unit(Op::set_mortgaged, [tile, v, 0, 0, 0, 0]);
}

pub fn set_owner(tile: i32, player_id: i32) {
    kani_host::call_unit(Op::set_owner, [tile, player_id, 0, 0, 0, 0]);
}

pub fn dist(a: i32, b: i32) -> i32 {
    kani_host::call_i32(Op::dist, [a, b, 0, 0, 0, 0])
}

pub fn tile_forward(a: i32, b: i32) -> i32 {
    kani_host::call_i32(Op::tile_forward, [a, b, 0, 0, 0, 0])
}

pub fn neighbor(player_id: i32, dir: i32) -> i32 {
    kani_host::call_i32(Op::neighbor, [player_id, dir, 0, 0, 0, 0])
}

pub fn players_on_count(tile: i32, except: i32) -> i32 {
    kani_host::call_i32(Op::players_on_count, [tile, except, 0, 0, 0, 0])
}

pub fn players_on_at(tile: i32, except: i32, index: i32) -> i32 {
    kani_host::call_i32(Op::players_on_at, [tile, except, index, 0, 0, 0])
}

pub fn player_count() -> i32 {
    // The 2..=4 clamp lives in `ctx::player_count` (next to the card body's
    // `0..n` Range). See that wrapper for why.
    kani_host::call_i32(Op::player_count, [0, 0, 0, 0, 0, 0])
}

pub fn player_out(player_id: i32) -> i32 {
    kani_host::call_i32(Op::player_out, [player_id, 0, 0, 0, 0, 0])
}

pub fn others_count(player_id: i32) -> i32 {
    kani_host::call_i32(Op::others_count, [player_id, 0, 0, 0, 0, 0])
}

pub fn others_at(player_id: i32, index: i32) -> i32 {
    kani_host::call_i32(Op::others_at, [player_id, index, 0, 0, 0, 0])
}

pub fn money(player_id: i32) -> i32 {
    kani_host::call_i32(Op::money, [player_id, 0, 0, 0, 0, 0])
}

pub fn gain(player_id: i32, amount: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::gain, [player_id, amount, ptr, len, 0, 0])
}

pub fn gain_typed(player_id: i32, amount: i32, tp: i32, tl: i32, xp: i32, xl: i32) -> i32 {
    kani_host::call_i32(Op::gain_typed, [player_id, amount, tp, tl, xp, xl])
}

pub fn adjust_money(player_id: i32, delta: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::adjust_money, [player_id, delta, ptr, len, 0, 0])
}

pub fn pay(player_id: i32, amount: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::pay, [player_id, amount, ptr, len, 0, 0])
}

pub fn pay_to(from: i32, to: i32, amount: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::pay_to, [from, to, amount, ptr, len, 0])
}

pub fn pay_total(from: i32, to: i32, amount: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::pay_total, [from, to, amount, ptr, len, 0])
}

pub fn pay_leg(from: i32, to: i32, amount: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::pay_leg, [from, to, amount, ptr, len, 0])
}

pub fn pay_command(from: i32, to: i32, amount: i32, spec: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::pay_command, [from, to, amount, spec, ptr, len])
}

pub fn draw(player_id: i32, n: i32, flags: i32) -> i32 {
    kani_host::call_i32(Op::draw, [player_id, n, flags, 0, 0, 0])
}

pub fn draw_event(player_id: i32) -> i32 {
    kani_host::call_i32(Op::draw_event, [player_id, 0, 0, 0, 0, 0])
}

pub fn pay_rent(player_id: i32, tile: i32, half: i32) -> i32 {
    kani_host::call_i32(Op::pay_rent, [player_id, tile, half, 0, 0, 0])
}

pub fn charge_rent(player_id: i32, tile: i32, milli_scale: i32) -> i32 {
    kani_host::call_i32(Op::charge_rent, [player_id, tile, milli_scale, 0, 0, 0])
}

pub fn offer_buy(player_id: i32, tile: i32) -> i32 {
    kani_host::call_i32(Op::offer_buy, [player_id, tile, 0, 0, 0, 0])
}

pub fn offer_force_buy(player_id: i32, tile: i32) -> i32 {
    kani_host::call_i32(Op::offer_force_buy, [player_id, tile, 0, 0, 0, 0])
}

pub fn offer_build(player_id: i32, tile: i32) -> i32 {
    kani_host::call_i32(Op::offer_build, [player_id, tile, 0, 0, 0, 0])
}

pub fn add_to_dest(player_id: i32, ptr: i32, len: i32, dest: i32, counted: i32) {
    kani_host::call_unit(Op::add_to_dest, [player_id, ptr, len, dest, counted, 0]);
}

pub fn take_card(player_id: i32, ptr: i32, len: i32, src: i32) -> i32 {
    kani_host::call_i32(Op::take_card, [player_id, ptr, len, src, 0, 0])
}

pub fn cards_in(player_id: i32, pile: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::cards_in, [player_id, pile, buf, cap, 0, 0])
}

pub fn inspection_begin(looker: i32, owner: i32, count: i32, public: i32) -> i32 {
    kani_host::call_i32(Op::inspection_begin, [looker, owner, count, public, 0, 0])
}

pub fn inspection_end(player_id: i32, shuffle: i32) -> i32 {
    kani_host::call_i32(Op::inspection_end, [player_id, shuffle, 0, 0, 0, 0])
}

pub fn reveal_pile(player_id: i32, pile: i32, ptr: i32, len: i32) {
    kani_host::call_unit(Op::reveal_pile, [player_id, pile, ptr, len, 0, 0]);
}

pub fn reveal_card(player_id: i32, card_ptr: i32, card_len: i32, ptr: i32, len: i32) {
    kani_host::call_unit(
        Op::reveal_card,
        [player_id, card_ptr, card_len, ptr, len, 0],
    );
}

pub fn to_discard(player_id: i32, ptr: i32, len: i32) {
    kani_host::call_unit(Op::to_discard, [player_id, ptr, len, 0, 0, 0]);
}

pub fn hand_count(player_id: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::hand_count, [player_id, ptr, len, 0, 0, 0])
}

pub fn hand_size(player_id: i32) -> i32 {
    kani_host::call_i32(Op::hand_size, [player_id, 0, 0, 0, 0, 0])
}

pub fn discard_count(player_id: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::discard_count, [player_id, ptr, len, 0, 0, 0])
}

pub fn deck_count(player_id: i32) -> i32 {
    kani_host::call_i32(Op::deck_count, [player_id, 0, 0, 0, 0, 0])
}

pub fn discard_size(player_id: i32) -> i32 {
    kani_host::call_i32(Op::discard_size, [player_id, 0, 0, 0, 0, 0])
}

pub fn discard_from_hand(player_id: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::discard_from_hand, [player_id, ptr, len, 0, 0, 0])
}

pub fn shuffle_into_deck(player_id: i32, hand: i32, discard: i32) -> i32 {
    kani_host::call_i32(Op::shuffle_into_deck, [player_id, hand, discard, 0, 0, 0])
}

pub fn place_card_at(player_id: i32, cp: i32, cl: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::place_card_at, [player_id, cp, cl, ptr, len, 0])
}

pub fn set_dest(dest: i32, cause: i32) {
    kani_host::call_unit(Op::set_dest, [dest, cause, 0, 0, 0, 0]);
}

pub fn set_transfer_to_dest(to: i32, dest: i32, cause: i32) {
    kani_host::call_unit(Op::set_transfer_to_dest, [to, dest, cause, 0, 0, 0]);
}

pub fn send_to_dest(dest: i32, cause: i32) -> i32 {
    kani_host::call_i32(Op::send_to_dest, [dest, cause, 0, 0, 0, 0])
}

pub fn transfer_to_dest(to: i32, dest: i32, cause: i32) -> i32 {
    kani_host::call_i32(Op::transfer_to_dest, [to, dest, cause, 0, 0, 0])
}

pub fn set_dest_unwatched(dest: i32) {
    kani_host::call_unit(Op::set_dest_unwatched, [dest, 0, 0, 0, 0, 0]);
}

pub fn rent_unit_mult() -> i32 {
    kani_host::call_i32(Op::rent_unit_mult, [0, 0, 0, 0, 0, 0])
}

pub fn add_rent_unit_bonus(n: i32) -> i32 {
    kani_host::call_i32(Op::add_rent_unit_bonus, [n, 0, 0, 0, 0, 0])
}

pub fn teleport_to(player_id: i32, tile: i32) {
    kani_host::call_unit(Op::teleport_to, [player_id, tile, 0, 0, 0, 0]);
}

pub fn unplace_card() -> i32 {
    kani_host::call_i32(Op::unplace_card, [0, 0, 0, 0, 0, 0])
}

pub fn event_expire(ip: i32, il: i32, removed: i32) {
    kani_host::call_unit(Op::event_expire, [ip, il, removed, 0, 0, 0]);
}

pub fn event_is_active(ip: i32, il: i32) -> i32 {
    kani_host::call_i32(Op::event_is_active, [ip, il, 0, 0, 0, 0])
}

pub fn event_deck_push(ip: i32, il: i32, face_down: i32) {
    kani_host::call_unit(Op::event_deck_push, [ip, il, face_down, 0, 0, 0]);
}

pub fn event_banish(ip: i32, il: i32) {
    kani_host::call_unit(Op::event_banish, [ip, il, 0, 0, 0, 0]);
}

pub fn self_tile() -> i32 {
    kani_host::call_i32(Op::self_tile, [0, 0, 0, 0, 0, 0])
}

pub fn set_self_tile(tile: i32) -> i32 {
    kani_host::call_i32(Op::set_self_tile, [tile, 0, 0, 0, 0, 0])
}

pub fn self_face_down() -> i32 {
    kani_host::call_i32(Op::self_face_down, [0, 0, 0, 0, 0, 0])
}

pub fn set_self_face_down(on: i32, cause: i32) -> i32 {
    kani_host::call_i32(Op::set_self_face_down, [on, cause, 0, 0, 0, 0])
}

pub fn self_immune() -> i32 {
    kani_host::call_i32(Op::self_immune, [0, 0, 0, 0, 0, 0])
}

pub fn set_self_immune(on: i32) -> i32 {
    kani_host::call_i32(Op::set_self_immune, [on, 0, 0, 0, 0, 0])
}

pub fn set_self_immune_except_owner(on: i32) -> i32 {
    kani_host::call_i32(Op::set_self_immune_except_owner, [on, 0, 0, 0, 0, 0])
}

pub fn is_placed() -> i32 {
    kani_host::call_i32(Op::is_placed, [0, 0, 0, 0, 0, 0])
}

pub fn self_prop(kp: i32, kl: i32) -> i32 {
    kani_host::call_i32(Op::self_prop, [kp, kl, 0, 0, 0, 0])
}

pub fn set_self_prop(kp: i32, kl: i32, v: i32) -> i32 {
    kani_host::call_i32(Op::set_self_prop, [kp, kl, v, 0, 0, 0])
}

pub fn tile_prop(tile: i32, kp: i32, kl: i32) -> i32 {
    kani_host::call_i32(Op::tile_prop, [tile, kp, kl, 0, 0, 0])
}

pub fn set_tile_prop(tile: i32, kp: i32, kl: i32, v: i32) -> i32 {
    kani_host::call_i32(Op::set_tile_prop, [tile, kp, kl, v, 0, 0])
}

pub fn tile_prop_state(tile: i32, kp: i32, kl: i32) -> i32 {
    kani_host::call_i32(Op::tile_prop_state, [tile, kp, kl, 0, 0, 0])
}

pub fn prop_at(uid: i32, kp: i32, kl: i32) -> i32 {
    kani_host::call_i32(Op::prop_at, [uid, kp, kl, 0, 0, 0])
}

pub fn set_prop_at(uid: i32, kp: i32, kl: i32, v: i32) -> i32 {
    kani_host::call_i32(Op::set_prop_at, [uid, kp, kl, v, 0, 0])
}

pub fn counter_self(np: i32, nl: i32) -> i32 {
    kani_host::call_i32(Op::counter_self, [np, nl, 0, 0, 0, 0])
}

pub fn add_counter_self(np: i32, nl: i32, n: i32, max: i32) -> i32 {
    kani_host::call_i32(Op::add_counter_self, [np, nl, n, max, 0, 0])
}

pub fn set_counter_self(np: i32, nl: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::set_counter_self, [np, nl, n, 0, 0, 0])
}

pub fn counter_at(uid: i32, np: i32, nl: i32) -> i32 {
    kani_host::call_i32(Op::counter_at, [uid, np, nl, 0, 0, 0])
}

pub fn add_counter_at(uid: i32, np: i32, nl: i32, n: i32, max: i32) -> i32 {
    kani_host::call_i32(Op::add_counter_at, [uid, np, nl, n, max, 0])
}

pub fn card_counter(player_id: i32, cp: i32, cl: i32, np: i32, nl: i32) -> i32 {
    kani_host::call_i32(Op::card_counter, [player_id, cp, cl, np, nl, 0])
}

pub fn add_card_counter(
    player_id: i32,
    cp: i32,
    cl: i32,
    np: i32,
    nl: i32,
    n: i32,
    max: i32,
) -> i32 {
    kani_host::call_i32(Op::add_card_counter, [player_id, cp, cl, np, nl, n])
}

pub fn place_mark(
    tile: i32,
    kp: i32,
    kl: i32,
    cp: i32,
    cl: i32,
    owner: i32,
    src: i32,
    count: i32,
    stack: i32,
    np: i32,
    nl: i32,
) -> i32 {
    kani_host::call_i32(Op::place_mark, [tile, kp, kl, cp, cl, owner])
}

pub fn place_mark_pair(
    a: i32,
    b: i32,
    kp: i32,
    kl: i32,
    cp: i32,
    cl: i32,
    owner: i32,
    src: i32,
    count: i32,
    stack: i32,
    np: i32,
    nl: i32,
) -> i32 {
    kani_host::call_i32(Op::place_mark_pair, [a, b, kp, kl, cp, cl])
}

pub fn count_marks_f(tile: i32, fp: i32, fl: i32) -> i32 {
    kani_host::call_i32(Op::count_marks_f, [tile, fp, fl, 0, 0, 0])
}

pub fn bump_mark_f(tile: i32, fp: i32, fl: i32, delta: i32) -> i32 {
    kani_host::call_i32(Op::bump_mark_f, [tile, fp, fl, delta, 0, 0])
}

pub fn remove_marks_f(tile: i32, fp: i32, fl: i32) -> i32 {
    kani_host::call_i32(Op::remove_marks_f, [tile, fp, fl, 0, 0, 0])
}

pub fn mark_src_at(tile: i32, fp: i32, fl: i32) -> i32 {
    kani_host::call_i32(Op::mark_src_at, [tile, fp, fl, 0, 0, 0])
}

pub fn mark_instance_at(tile: i32, fp: i32, fl: i32) -> i32 {
    kani_host::call_i32(Op::mark_instance_at, [tile, fp, fl, 0, 0, 0])
}

pub fn mark_partner(tile: i32, fp: i32, fl: i32) -> i32 {
    kani_host::call_i32(Op::mark_partner, [tile, fp, fl, 0, 0, 0])
}

pub fn mark_tile(uid: i32) -> i32 {
    kani_host::call_i32(Op::mark_tile, [uid, 0, 0, 0, 0, 0])
}

pub fn remove_mark(uid: i32) -> i32 {
    kani_host::call_i32(Op::remove_mark, [uid, 0, 0, 0, 0, 0])
}

pub fn count_held(np: i32, nl: i32, player_id: i32) -> i32 {
    kani_host::call_i32(Op::count_held, [np, nl, player_id, 0, 0, 0])
}

pub fn add_held(np: i32, nl: i32, player_id: i32, n: i32, max: i32) -> i32 {
    kani_host::call_i32(Op::add_held, [np, nl, player_id, n, max, 0])
}

pub fn count_held_name(np: i32, nl: i32, player_id: i32) -> i32 {
    kani_host::call_i32(Op::count_held_name, [np, nl, player_id, 0, 0, 0])
}

pub fn set_held_name(np: i32, nl: i32, player_id: i32, v: i32, max: i32, instance: i32) {
    kani_host::call_unit(Op::set_held_name, [np, nl, player_id, v, max, instance]);
}

pub fn held_max(np: i32, nl: i32, player_id: i32) -> i32 {
    kani_host::call_i32(Op::held_max, [np, nl, player_id, 0, 0, 0])
}

pub fn move_units(
    np: i32,
    nl: i32,
    from_tile: i32,
    from_player: i32,
    to_tile: i32,
    to_player: i32,
    n: i32,
) -> i32 {
    kani_host::call_i32(
        Op::move_units,
        [np, nl, from_tile, from_player, to_tile, to_player],
    )
}

pub fn self_uid() -> i32 {
    kani_host::call_i32(Op::self_uid, [0, 0, 0, 0, 0, 0])
}

pub fn send(tp: i32, tl: i32, np: i32, nl: i32, pp: i32, pl: i32) -> i32 {
    kani_host::call_i32(Op::send, [tp, tl, np, nl, pp, pl])
}

pub fn msg_sender_uid() -> i32 {
    kani_host::call_i32(Op::msg_sender_uid, [0, 0, 0, 0, 0, 0])
}

pub fn msg_sender_seat() -> i32 {
    kani_host::call_i32(Op::msg_sender_seat, [0, 0, 0, 0, 0, 0])
}

pub fn msg_name(p: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::msg_name, [p, n, 0, 0, 0, 0])
}

pub fn msg_arg0() -> i32 {
    kani_host::call_i32(Op::msg_arg0, [0, 0, 0, 0, 0, 0])
}

pub fn msg_arg1() -> i32 {
    kani_host::call_i32(Op::msg_arg1, [0, 0, 0, 0, 0, 0])
}

pub fn msg_arg2() -> i32 {
    kani_host::call_i32(Op::msg_arg2, [0, 0, 0, 0, 0, 0])
}

pub fn msg_tile() -> i32 {
    kani_host::call_i32(Op::msg_tile, [0, 0, 0, 0, 0, 0])
}

pub fn msg_seat() -> i32 {
    kani_host::call_i32(Op::msg_seat, [0, 0, 0, 0, 0, 0])
}

pub fn msg_text(p: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::msg_text, [p, n, 0, 0, 0, 0])
}

pub fn msg_reply(v: i32) {
    kani_host::call_unit(Op::msg_reply, [v, 0, 0, 0, 0, 0]);
}

pub fn state_get(player_id: i32, ptr: i32, len: i32, field: i32) -> i32 {
    kani_host::call_i32(Op::state_get, [player_id, ptr, len, field, 0, 0])
}

pub fn state_set(player_id: i32, ptr: i32, len: i32, field: i32, v: i32) -> i32 {
    kani_host::call_i32(Op::state_set, [player_id, ptr, len, field, v, 0])
}

pub fn state_add(player_id: i32, ptr: i32, len: i32, delta: i32) -> i32 {
    kani_host::call_i32(Op::state_add, [player_id, ptr, len, delta, 0, 0])
}

pub fn prefetch(player_id: i32, req_ptr: i32, req_len: i32, out_ptr: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::prefetch, [player_id, req_ptr, req_len, out_ptr, cap, 0])
}

pub fn group_pool(player_id: i32, np: i32, nl: i32) -> i32 {
    kani_host::call_i32(Op::group_pool, [player_id, np, nl, 0, 0, 0])
}

pub fn add_group_pool(player_id: i32, np: i32, nl: i32, n: i32, max: i32) -> i32 {
    kani_host::call_i32(Op::add_group_pool, [player_id, np, nl, n, max, 0])
}

pub fn add_group_pool_shuffled(player_id: i32, np: i32, nl: i32, n: i32, max: i32) -> i32 {
    kani_host::call_i32(Op::add_group_pool_shuffled, [player_id, np, nl, n, max, 0])
}

pub fn group_skill(player_id: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::group_skill, [player_id, buf, cap, 0, 0, 0])
}

pub fn persona_skill(player_id: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::persona_skill, [player_id, buf, cap, 0, 0, 0])
}

pub fn persona(player_id: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::persona, [player_id, buf, cap, 0, 0, 0])
}

pub fn group_skills(player_id: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::group_skills, [player_id, buf, cap, 0, 0, 0])
}

pub fn add_group_skill(player_id: i32, p: i32, n: i32, extra: i32) -> i32 {
    kani_host::call_i32(Op::add_group_skill, [player_id, p, n, extra, 0, 0])
}

pub fn invoke_entry(
    player_id: i32,
    card_p: i32,
    card_n: i32,
    entry_p: i32,
    entry_n: i32,
    flags: i32,
) -> i32 {
    kani_host::call_i32(
        Op::invoke_entry,
        [player_id, card_p, card_n, entry_p, entry_n, flags],
    )
}

pub fn invoke_frame(out_ptr: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::invoke_frame, [out_ptr, cap, 0, 0, 0, 0])
}

pub fn raise_bought(player_id: i32, tile: i32) -> i32 {
    kani_host::call_i32(Op::raise_bought, [player_id, tile, 0, 0, 0, 0])
}

pub fn raise(player_id: i32, kind_p: i32, kind_l: i32, value: i32, source: i32) -> i32 {
    kani_host::call_i32(Op::raise, [player_id, kind_p, kind_l, value, source, 0])
}

pub fn gain_marker(
    player_id: i32,
    name_p: i32,
    name_l: i32,
    n: i32,
    why_p: i32,
    why_l: i32,
) -> i32 {
    kani_host::call_i32(
        Op::gain_marker,
        [player_id, name_p, name_l, n, why_p, why_l],
    )
}

pub fn spend_marker(
    player_id: i32,
    name_p: i32,
    name_l: i32,
    n: i32,
    why_p: i32,
    why_l: i32,
) -> i32 {
    kani_host::call_i32(
        Op::spend_marker,
        [player_id, name_p, name_l, n, why_p, why_l],
    )
}

pub fn add_marker_max(player_id: i32, name_p: i32, name_l: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::add_marker_max, [player_id, name_p, name_l, n, 0, 0])
}

pub fn raise_after(player_id: i32, name_p: i32, name_l: i32, value: i32) {
    kani_host::call_unit(Op::raise_after, [player_id, name_p, name_l, value, 0, 0]);
}

pub fn skip_main_move(player_id: i32, locked: i32) {
    kani_host::call_unit(Op::skip_main_move, [player_id, locked, 0, 0, 0, 0]);
}

pub fn clear_move_skip(player_id: i32) {
    kani_host::call_unit(Op::clear_move_skip, [player_id, 0, 0, 0, 0, 0]);
}

pub fn give_extra_turn(player_id: i32) {
    kani_host::call_unit(Op::give_extra_turn, [player_id, 0, 0, 0, 0, 0]);
}

pub fn end_turn_now(player_id: i32) {
    kani_host::call_unit(Op::end_turn_now, [player_id, 0, 0, 0, 0, 0]);
}

pub fn teleport_as(player_id: i32, tile: i32, settles: i32, is_main_move: i32) {
    kani_host::call_unit(
        Op::teleport_as,
        [player_id, tile, settles, is_main_move, 0, 0],
    );
}

pub fn log_as(player_id: i32, kp: i32, kn: i32, p: i32, n: i32) {
    kani_host::call_unit(Op::log_as, [player_id, kp, kn, p, n, 0]);
}

pub fn can_pay(player_id: i32) -> i32 {
    kani_host::call_i32(Op::can_pay, [player_id, 0, 0, 0, 0, 0])
}

pub fn cant_move(player_id: i32) -> i32 {
    kani_host::call_i32(Op::cant_move, [player_id, 0, 0, 0, 0, 0])
}

pub fn cant_move_code_for_activation(player_id: i32, activation_ordinal: i32) -> i32 {
    kani_host::call_i32(
        Op::cant_move_code_for_activation,
        [player_id, activation_ordinal, 0, 0, 0, 0],
    )
}

pub fn turn_player() -> i32 {
    kani_host::call_i32(Op::turn_player, [0, 0, 0, 0, 0, 0])
}

pub fn round_no() -> i32 {
    kani_host::call_i32(Op::round_no, [0, 0, 0, 0, 0, 0])
}

pub fn turn_key() -> i32 {
    kani_host::call_i32(Op::turn_key, [0, 0, 0, 0, 0, 0])
}

pub fn dice_immune() -> i32 {
    kani_host::call_i32(Op::dice_immune, [0, 0, 0, 0, 0, 0])
}

pub fn set_dice_immune(on: i32) -> i32 {
    kani_host::call_i32(Op::set_dice_immune, [on, 0, 0, 0, 0, 0])
}

pub fn persona_is(player_id: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::persona_is, [player_id, ptr, len, 0, 0, 0])
}

pub fn set_persona(player_id: i32, ptr: i32, len: i32) {
    kani_host::call_unit(Op::set_persona, [player_id, ptr, len, 0, 0, 0]);
}

pub fn in_group(player_id: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::in_group, [player_id, ptr, len, 0, 0, 0])
}

pub fn opt_int(v: i32) {
    kani_host::call_unit(Op::opt_int, [v, 0, 0, 0, 0, 0]);
}

pub fn opt_str(ptr: i32, len: i32) {
    kani_host::call_unit(Op::opt_str, [ptr, len, 0, 0, 0, 0]);
}

pub fn opt_tile(tile: i32, lp: i32, ll: i32) {
    kani_host::call_unit(Op::opt_tile, [tile, lp, ll, 0, 0, 0]);
}

pub fn opt_price(price: i32) {
    kani_host::call_unit(Op::opt_price, [price, 0, 0, 0, 0, 0]);
}

pub fn opt_ai(ai: i32) {
    kani_host::call_unit(Op::opt_ai, [ai, 0, 0, 0, 0, 0]);
}

pub fn opt_count(count: i32) {
    kani_host::call_unit(Op::opt_count, [count, 0, 0, 0, 0, 0]);
}

pub fn ask(
    kind: i32,
    player_id: i32,
    title_ptr: i32,
    title_len: i32,
    text_ptr: i32,
    text_len: i32,
) -> i32 {
    kani_host::call_i32(
        Op::ask,
        [kind, player_id, title_ptr, title_len, text_ptr, text_len],
    )
}

pub fn trig_kind(p: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::trig_kind, [p, n, 0, 0, 0, 0])
}

pub fn trig_player() -> i32 {
    kani_host::call_i32(Op::trig_player, [0, 0, 0, 0, 0, 0])
}

pub fn trig_target() -> i32 {
    kani_host::call_i32(Op::trig_target, [0, 0, 0, 0, 0, 0])
}

pub fn trig_tile() -> i32 {
    kani_host::call_i32(Op::trig_tile, [0, 0, 0, 0, 0, 0])
}

pub fn trig_position() -> i32 {
    kani_host::call_i32(Op::trig_position, [0, 0, 0, 0, 0, 0])
}

pub fn trig_move_path_length() -> i32 {
    kani_host::call_i32(Op::trig_move_path_length, [0, 0, 0, 0, 0, 0])
}

pub fn trig_move_path(index: i32) -> i32 {
    kani_host::call_i32(Op::trig_move_path, [index, 0, 0, 0, 0, 0])
}

pub fn trig_value() -> i32 {
    kani_host::call_i32(Op::trig_value, [0, 0, 0, 0, 0, 0])
}

pub fn trig_name(p: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::trig_name, [p, n, 0, 0, 0, 0])
}

pub fn trig_uid() -> i32 {
    kani_host::call_i32(Op::trig_uid, [0, 0, 0, 0, 0, 0])
}

pub fn trig_instance() -> i32 {
    kani_host::call_i32(Op::trig_instance, [0, 0, 0, 0, 0, 0])
}

pub fn trigger_zone(buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::trigger_zone, [buf, cap, 0, 0, 0, 0])
}

pub fn trig_play_outcome() -> i32 {
    kani_host::call_i32(Op::trig_play_outcome, [0, 0, 0, 0, 0, 0])
}

pub fn trig_out_cause() -> i32 {
    kani_host::call_i32(Op::trig_out_cause, [0, 0, 0, 0, 0, 0])
}

pub fn body_enter(p: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::body_enter, [p, n, 0, 0, 0, 0])
}

pub fn body_leave() {
    kani_host::call_unit(Op::body_leave, [0, 0, 0, 0, 0, 0]);
}

pub fn counter_max_at(uid: i32, np: i32, nl: i32) -> i32 {
    kani_host::call_i32(Op::counter_max_at, [uid, np, nl, 0, 0, 0])
}

pub fn set_counter_max_at(uid: i32, np: i32, nl: i32, max: i32) -> i32 {
    kani_host::call_i32(Op::set_counter_max_at, [uid, np, nl, max, 0, 0])
}

pub fn effective_card_at(uid: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::effective_card_at, [uid, buf, cap, 0, 0, 0])
}

pub fn set_effective_card_at(uid: i32, np: i32, nl: i32) -> i32 {
    kani_host::call_i32(Op::set_effective_card_at, [uid, np, nl, 0, 0, 0])
}

pub fn trig_step() -> i32 {
    kani_host::call_i32(Op::trig_step, [0, 0, 0, 0, 0, 0])
}

pub fn trig_by_card() -> i32 {
    kani_host::call_i32(Op::trig_by_card, [0, 0, 0, 0, 0, 0])
}

pub fn trig_by_card_instance() -> i32 {
    kani_host::call_i32(Op::trig_by_card_instance, [0, 0, 0, 0, 0, 0])
}

pub fn trig_settle_facts() -> i32 {
    kani_host::call_i32(Op::trig_settle_facts, [0, 0, 0, 0, 0, 0])
}

pub fn trig_settle_paid_value() -> i32 {
    kani_host::call_i32(Op::trig_settle_paid_value, [0, 0, 0, 0, 0, 0])
}

pub fn trig_redirected_from() -> i32 {
    kani_host::call_i32(Op::trig_redirected_from, [0, 0, 0, 0, 0, 0])
}

pub fn draw_event_as(player_id: i32, tile: i32) -> i32 {
    kani_host::call_i32(Op::draw_event_as, [player_id, tile, 0, 0, 0, 0])
}

pub fn event_defer() -> i32 {
    kani_host::call_i32(Op::event_defer, [0, 0, 0, 0, 0, 0])
}

pub fn world_snapshot() -> i32 {
    kani_host::call_i32(Op::world_snapshot, [0, 0, 0, 0, 0, 0])
}

pub fn world_restore(key: i32) -> i32 {
    kani_host::call_i32(Op::world_restore, [key, 0, 0, 0, 0, 0])
}

pub fn world_snapshot_drop(key: i32) -> i32 {
    kani_host::call_i32(Op::world_snapshot_drop, [key, 0, 0, 0, 0, 0])
}

pub fn discard_next_fx(player_id: i32) -> i32 {
    kani_host::call_i32(Op::discard_next_fx, [player_id, 0, 0, 0, 0, 0])
}

pub fn auction(player_id: i32, tile: i32) -> i32 {
    kani_host::call_i32(Op::auction, [player_id, tile, 0, 0, 0, 0])
}

pub fn persona_skins(player_id: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::persona_skins, [player_id, buf, cap, 0, 0, 0])
}

pub fn trig_pay_is_rent() -> i32 {
    kani_host::call_i32(Op::trig_pay_is_rent, [0, 0, 0, 0, 0, 0])
}

pub fn trig_move_kind() -> i32 {
    kani_host::call_i32(Op::trig_move_kind, [0, 0, 0, 0, 0, 0])
}

pub fn trig_move_settles() -> i32 {
    kani_host::call_i32(Op::trig_move_settles, [0, 0, 0, 0, 0, 0])
}

pub fn trig_move_tag(kp: i32, kl: i32) -> i32 {
    kani_host::call_i32(Op::trig_move_tag, [kp, kl, 0, 0, 0, 0])
}

pub fn trig_move_main() -> i32 {
    kani_host::call_i32(Op::trig_move_main, [0, 0, 0, 0, 0, 0])
}

pub fn trig_settle_redirect() -> i32 {
    kani_host::call_i32(Op::trig_settle_redirect, [0, 0, 0, 0, 0, 0])
}

pub fn trig_move_dir() -> i32 {
    kani_host::call_i32(Op::trig_move_dir, [0, 0, 0, 0, 0, 0])
}

pub fn trig_move_remaining() -> i32 {
    kani_host::call_i32(Op::trig_move_remaining, [0, 0, 0, 0, 0, 0])
}

pub fn trig_move_from() -> i32 {
    kani_host::call_i32(Op::trig_move_from, [0, 0, 0, 0, 0, 0])
}

pub fn trig_move_total() -> i32 {
    kani_host::call_i32(Op::trig_move_total, [0, 0, 0, 0, 0, 0])
}

pub fn trig_cards(buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::trig_cards, [buf, cap, 0, 0, 0, 0])
}

pub fn trig_card_tags(buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::trig_card_tags, [buf, cap, 0, 0, 0, 0])
}

pub fn trig_move_roll() -> i32 {
    kani_host::call_i32(Op::trig_move_roll, [0, 0, 0, 0, 0, 0])
}

pub fn trig_roll_source() -> i32 {
    kani_host::call_i32(Op::trig_roll_source, [0, 0, 0, 0, 0, 0])
}

pub fn trig_buy_kind() -> i32 {
    kani_host::call_i32(Op::trig_buy_kind, [0, 0, 0, 0, 0, 0])
}

pub fn trig_seller() -> i32 {
    kani_host::call_i32(Op::trig_seller, [0, 0, 0, 0, 0, 0])
}

pub fn trig_price() -> i32 {
    kani_host::call_i32(Op::trig_price, [0, 0, 0, 0, 0, 0])
}

pub fn trig_set_price(v: i32) {
    kani_host::call_unit(Op::trig_set_price, [v, 0, 0, 0, 0, 0]);
}

pub fn trig_deal_owner() -> i32 {
    kani_host::call_i32(Op::trig_deal_owner, [0, 0, 0, 0, 0, 0])
}

pub fn trig_set_deal_owner(v: i32) {
    kani_host::call_unit(Op::trig_set_deal_owner, [v, 0, 0, 0, 0, 0]);
}

pub fn trig_deal_houses() -> i32 {
    kani_host::call_i32(Op::trig_deal_houses, [0, 0, 0, 0, 0, 0])
}

pub fn trig_set_deal_houses(v: i32) {
    kani_host::call_unit(Op::trig_set_deal_houses, [v, 0, 0, 0, 0, 0]);
}

pub fn trig_deal_mortgaged() -> i32 {
    kani_host::call_i32(Op::trig_deal_mortgaged, [0, 0, 0, 0, 0, 0])
}

pub fn trig_set_deal_mortgaged(v: i32) {
    kani_host::call_unit(Op::trig_set_deal_mortgaged, [v, 0, 0, 0, 0, 0]);
}

pub fn trig_set_reason(ptr: i32, len: i32) {
    kani_host::call_unit(Op::trig_set_reason, [ptr, len, 0, 0, 0, 0]);
}

pub fn trig_set_move_roll(v: i32) {
    kani_host::call_unit(Op::trig_set_move_roll, [v, 0, 0, 0, 0, 0]);
}

pub fn trig_set_pay_amount(v: i32) {
    kani_host::call_unit(Op::trig_set_pay_amount, [v, 0, 0, 0, 0, 0]);
}

pub fn trig_set_pay_kind(kind: i32) {
    kani_host::call_unit(Op::trig_set_pay_kind, [kind, 0, 0, 0, 0, 0]);
}

pub fn trig_set_pay_shape(shape: i32) -> i32 {
    kani_host::call_i32(Op::trig_set_pay_shape, [shape, 0, 0, 0, 0, 0])
}

pub fn trig_set_pay_target(to: i32) {
    kani_host::call_unit(Op::trig_set_pay_target, [to, 0, 0, 0, 0, 0]);
}

pub fn join_redirect_target() -> i32 {
    kani_host::call_i32(Op::join_redirect_target, [0, 0, 0, 0, 0, 0])
}

pub fn set_join_used() {
    kani_host::call_unit(Op::set_join_used, [0, 0, 0, 0, 0, 0]);
}

pub fn join_opener() -> i32 {
    kani_host::call_i32(Op::join_opener, [0, 0, 0, 0, 0, 0])
}

pub fn join_seats(p: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::join_seats, [p, n, 0, 0, 0, 0])
}

pub fn join_shield() -> i32 {
    kani_host::call_i32(Op::join_shield, [0, 0, 0, 0, 0, 0])
}

pub fn join_open() -> i32 {
    kani_host::call_i32(Op::join_open, [0, 0, 0, 0, 0, 0])
}

pub fn join_opened() -> i32 {
    kani_host::call_i32(Op::join_opened, [0, 0, 0, 0, 0, 0])
}

pub fn join_joiner_count() -> i32 {
    kani_host::call_i32(Op::join_joiner_count, [0, 0, 0, 0, 0, 0])
}

pub fn join_joiner(i: i32) -> i32 {
    kani_host::call_i32(Op::join_joiner, [i, 0, 0, 0, 0, 0])
}

pub fn join_joiner_shielded(i: i32) -> i32 {
    kani_host::call_i32(Op::join_joiner_shielded, [i, 0, 0, 0, 0, 0])
}

pub fn join_designation(i: i32) -> i32 {
    kani_host::call_i32(Op::join_designation, [i, 0, 0, 0, 0, 0])
}

pub fn trigger_pending_negation() -> i32 {
    kani_host::call_i32(Op::trigger_pending_negation, [0, 0, 0, 0, 0, 0])
}

pub fn trigger_pay_split_ran() -> i32 {
    kani_host::call_i32(Op::trigger_pay_split_ran, [0, 0, 0, 0, 0, 0])
}

pub fn trigger_extreme_armed() -> i32 {
    kani_host::call_i32(Op::trigger_extreme_armed, [0, 0, 0, 0, 0, 0])
}

pub fn trigger_subject_card(p: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::trigger_subject_card, [p, n, 0, 0, 0, 0])
}

pub fn trigger_link_copied(p: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::trigger_link_copied, [p, n, 0, 0, 0, 0])
}

pub fn trigger_chain_depth() -> i32 {
    kani_host::call_i32(Op::trigger_chain_depth, [0, 0, 0, 0, 0, 0])
}

pub fn trigger_answered_kind(i: i32, p: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::trigger_answered_kind, [i, p, n, 0, 0, 0])
}

pub fn countered_by_this_turn(seat: i32, p: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::countered_by_this_turn, [seat, p, n, 0, 0, 0])
}

pub fn trig_set_cancelled() {
    kani_host::call_unit(Op::trig_set_cancelled, [0, 0, 0, 0, 0, 0]);
}

pub fn trig_set_negate_effect() {
    kani_host::call_unit(Op::trig_set_negate_effect, [0, 0, 0, 0, 0, 0]);
}

pub fn trig_set_spare(seat: i32) {
    kani_host::call_unit(Op::trig_set_spare, [seat, 0, 0, 0, 0, 0]);
}

pub fn trig_set_abnormal_allowed() {
    kani_host::call_unit(Op::trig_set_abnormal_allowed, [0, 0, 0, 0, 0, 0]);
}

pub fn trig_cancelled() -> i32 {
    kani_host::call_i32(Op::trig_cancelled, [0, 0, 0, 0, 0, 0])
}

pub fn trig_seq() -> i32 {
    kani_host::call_i32(Op::trig_seq, [0, 0, 0, 0, 0, 0])
}

pub fn trig_answers() -> i32 {
    kani_host::call_i32(Op::trig_answers, [0, 0, 0, 0, 0, 0])
}

pub fn trig_effect_count() -> i32 {
    kani_host::call_i32(Op::trig_effect_count, [0, 0, 0, 0, 0, 0])
}

pub fn trig_effect_kind(i: i32, p: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::trig_effect_kind, [i, p, n, 0, 0, 0])
}

pub fn trig_effect_target(i: i32) -> i32 {
    kani_host::call_i32(Op::trig_effect_target, [i, 0, 0, 0, 0, 0])
}

pub fn trig_effect_from(i: i32) -> i32 {
    kani_host::call_i32(Op::trig_effect_from, [i, 0, 0, 0, 0, 0])
}

pub fn trig_effect_tile(i: i32) -> i32 {
    kani_host::call_i32(Op::trig_effect_tile, [i, 0, 0, 0, 0, 0])
}

pub fn trig_effect_value(i: i32) -> i32 {
    kani_host::call_i32(Op::trig_effect_value, [i, 0, 0, 0, 0, 0])
}

pub fn declare_effect(kind_p: i32, kind_l: i32, target: i32, from: i32, tile: i32, value: i32) {
    kani_host::call_unit(
        Op::declare_effect,
        [kind_p, kind_l, target, from, tile, value],
    );
}

pub fn trig_card_is(ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::trig_card_is, [ptr, len, 0, 0, 0, 0])
}

pub fn play_card(id_ptr: i32, id_len: i32, player_id: i32) -> i32 {
    kani_host::call_i32(Op::play_card, [id_ptr, id_len, player_id, 0, 0, 0])
}

pub fn run_planned_move(player_id: i32) -> i32 {
    kani_host::call_i32(Op::run_planned_move, [player_id, 0, 0, 0, 0, 0])
}

pub fn query_guard(player_id: i32, ptr: i32, len: i32, e_ptr: i32, e_len: i32) -> i32 {
    kani_host::call_i32(Op::query_guard, [player_id, ptr, len, e_ptr, e_len, 0])
}

pub fn declared_arg(out_ptr: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::declared_arg, [out_ptr, cap, 0, 0, 0, 0])
}

pub fn set_roller(player_id: i32) {
    kani_host::call_unit(Op::set_roller, [player_id, 0, 0, 0, 0, 0]);
}

pub fn set_steps(n: i32) {
    kani_host::call_unit(Op::set_steps, [n, 0, 0, 0, 0, 0]);
}

pub fn plan_claim() {
    kani_host::call_unit(Op::plan_claim, [0; 6]);
}

pub fn plan_claimed() -> i32 {
    kani_host::call_i32(Op::plan_claimed, [0; 6])
}

pub fn set_reverse(on: i32) {
    kani_host::call_unit(Op::set_reverse, [on, 0, 0, 0, 0, 0]);
}

pub fn set_signed(on: i32) {
    kani_host::call_unit(Op::set_signed, [on, 0, 0, 0, 0, 0]);
}

pub fn set_stop_at(n: i32) {
    kani_host::call_unit(Op::set_stop_at, [n, 0, 0, 0, 0, 0]);
}

pub fn set_parity(n: i32) {
    kani_host::call_unit(Op::set_parity, [n, 0, 0, 0, 0, 0]);
}

pub fn set_settles(on: i32) {
    kani_host::call_unit(Op::set_settles, [on, 0, 0, 0, 0, 0]);
}

pub fn set_settle_tile(n: i32) {
    kani_host::call_unit(Op::set_settle_tile, [n, 0, 0, 0, 0, 0]);
}

pub fn set_pay_factor(n: i32) {
    kani_host::call_unit(Op::set_pay_factor, [n, 0, 0, 0, 0, 0]);
}

pub fn multiply_pay_factor(milli: i32, scope: i32) {
    kani_host::call_unit(Op::multiply_pay_factor, [milli, scope, 0, 0, 0, 0]);
}

pub fn pay_factor() -> i32 {
    kani_host::call_i32(Op::pay_factor, [0, 0, 0, 0, 0, 0])
}

pub fn settle_tile() -> i32 {
    kani_host::call_i32(Op::settle_tile, [0, 0, 0, 0, 0, 0])
}

pub fn settle_outcome() -> i32 {
    kani_host::call_i32(Op::settle_outcome, [0, 0, 0, 0, 0, 0])
}

pub fn paid_in_settle_by(seat: i32) -> i32 {
    kani_host::call_i32(Op::paid_in_settle_by, [seat, 0, 0, 0, 0, 0])
}

pub fn rent_quote(payer: i32, tile: i32) -> i32 {
    kani_host::call_i32(Op::rent_quote, [payer, tile, 0, 0, 0, 0])
}

pub fn set_rent_factor(n: i32) {
    kani_host::call_unit(Op::set_rent_factor, [n, 0, 0, 0, 0, 0]);
}

pub fn set_no_buy(on: i32) {
    kani_host::call_unit(Op::set_no_buy, [on, 0, 0, 0, 0, 0]);
}

pub fn set_no_build(on: i32) {
    kani_host::call_unit(Op::set_no_build, [on, 0, 0, 0, 0, 0]);
}

pub fn set_build_anywhere(on: i32) {
    kani_host::call_unit(Op::set_build_anywhere, [on, 0, 0, 0, 0, 0]);
}

pub fn set_kind(kind: i32) {
    kani_host::call_unit(Op::set_kind, [kind, 0, 0, 0, 0, 0]);
}

pub fn set_teleport_to(tile: i32) {
    kani_host::call_unit(Op::set_teleport_to, [tile, 0, 0, 0, 0, 0]);
}

pub fn set_start(tile: i32, ptr: i32, len: i32) {
    kani_host::call_unit(Op::set_start, [tile, ptr, len, 0, 0, 0]);
}

pub fn set_base_dice(count: i32, sides: i32, ptr: i32, len: i32) {
    kani_host::call_unit(Op::set_base_dice, [count, sides, ptr, len, 0, 0]);
}

pub fn add_base_dice(count: i32, sides: i32, ptr: i32, len: i32) {
    kani_host::call_unit(Op::add_base_dice, [count, sides, ptr, len, 0, 0]);
}

pub fn add_extra_dice(count: i32, sides: i32, ptr: i32, len: i32) {
    kani_host::call_unit(Op::add_extra_dice, [count, sides, ptr, len, 0, 0]);
}

pub fn set_direction_dice(count: i32, sides: i32) {
    kani_host::call_unit(Op::set_direction_dice, [count, sides, 0, 0, 0, 0]);
}

pub fn direction_roll() -> i32 {
    kani_host::call_i32(Op::direction_roll, [0, 0, 0, 0, 0, 0])
}

pub fn move_stopped() -> i32 {
    kani_host::call_i32(Op::move_stopped, [0, 0, 0, 0, 0, 0])
}

pub fn set_min_roll(n: i32) {
    kani_host::call_unit(Op::set_min_roll, [n, 0, 0, 0, 0, 0]);
}

pub fn set_extra_steps(n: i32) {
    kani_host::call_unit(Op::set_extra_steps, [n, 0, 0, 0, 0, 0]);
}

pub fn add_extra_steps(n: i32) {
    kani_host::call_unit(Op::add_extra_steps, [n, 0, 0, 0, 0, 0]);
}

pub fn clear_steps() {
    kani_host::call_unit(Op::clear_steps, [0, 0, 0, 0, 0, 0]);
}

pub fn set_forced(on: i32) {
    kani_host::call_unit(Op::set_forced, [on, 0, 0, 0, 0, 0]);
}

pub fn set_main_override(on: i32) {
    kani_host::call_unit(Op::set_main_override, [on, 0, 0, 0, 0, 0]);
}

pub fn void_walk() {
    kani_host::call_unit(Op::void_walk, [0, 0, 0, 0, 0, 0]);
}

pub fn move_planned_teleport() -> i32 {
    kani_host::call_i32(Op::move_planned_teleport, [0, 0, 0, 0, 0, 0])
}

pub fn move_pay_factor() -> i32 {
    kani_host::call_i32(Op::move_pay_factor, [0, 0, 0, 0, 0, 0])
}

pub fn move_rent_factor() -> i32 {
    kani_host::call_i32(Op::move_rent_factor, [0, 0, 0, 0, 0, 0])
}

pub fn move_effective_steps() -> i32 {
    kani_host::call_i32(Op::move_effective_steps, [0, 0, 0, 0, 0, 0])
}

pub fn move_forced() -> i32 {
    kani_host::call_i32(Op::move_forced, [0, 0, 0, 0, 0, 0])
}

pub fn trig_move_rolled() -> i32 {
    kani_host::call_i32(Op::trig_move_rolled, [0, 0, 0, 0, 0, 0])
}

pub fn trigger_activation_ordinal() -> i32 {
    kani_host::call_i32(Op::trigger_activation_ordinal, [0, 0, 0, 0, 0, 0])
}

pub fn trigger_abnormal_blocked() -> i32 {
    kani_host::call_i32(Op::trigger_abnormal_blocked, [0, 0, 0, 0, 0, 0])
}

pub fn trigger_move_abnormal() -> i32 {
    kani_host::call_i32(Op::trigger_move_abnormal, [0, 0, 0, 0, 0, 0])
}

pub fn trig_move_effective_steps() -> i32 {
    kani_host::call_i32(Op::trig_move_effective_steps, [0, 0, 0, 0, 0, 0])
}

pub fn nearest_tile_on_axis(tile: i32, axis: i32) -> i32 {
    kani_host::call_i32(Op::nearest_tile_on_axis, [tile, axis, 0, 0, 0, 0])
}

pub fn farthest_tile_on_axis(tile: i32, axis: i32) -> i32 {
    kani_host::call_i32(Op::farthest_tile_on_axis, [tile, axis, 0, 0, 0, 0])
}

pub fn set_more_steps(n: i32) {
    kani_host::call_unit(Op::set_more_steps, [n, 0, 0, 0, 0, 0]);
}

pub fn set_tag(kp: i32, kl: i32, v: i32) {
    kani_host::call_unit(Op::set_tag, [kp, kl, v, 0, 0, 0]);
}

pub fn set_tag_id(key_id: i32, v: i32) {
    kani_host::call_unit(Op::set_tag_id, [key_id, v, 0, 0, 0, 0]);
}

pub fn recorded_roll() -> i32 {
    kani_host::call_i32(Op::recorded_roll, [0, 0, 0, 0, 0, 0])
}

pub fn set_settle_as_agent(on: i32) {
    kani_host::call_unit(Op::set_settle_as_agent, [on, 0, 0, 0, 0, 0]);
}

pub fn plan_add_follower(player_id: i32) {
    kani_host::call_unit(Op::plan_add_follower, [player_id, 0, 0, 0, 0, 0]);
}

pub fn move_stop_at() -> i32 {
    kani_host::call_i32(Op::move_stop_at, [0, 0, 0, 0, 0, 0])
}

pub fn move_parity() -> i32 {
    kani_host::call_i32(Op::move_parity, [0, 0, 0, 0, 0, 0])
}

pub fn move_settles() -> i32 {
    kani_host::call_i32(Op::move_settles, [0, 0, 0, 0, 0, 0])
}

pub fn move_steps() -> i32 {
    kani_host::call_i32(Op::move_steps, [0, 0, 0, 0, 0, 0])
}

pub fn move_remaining() -> i32 {
    kani_host::call_i32(Op::move_remaining, [0, 0, 0, 0, 0, 0])
}

pub fn move_total() -> i32 {
    kani_host::call_i32(Op::move_total, [0, 0, 0, 0, 0, 0])
}

pub fn move_dir() -> i32 {
    kani_host::call_i32(Op::move_dir, [0, 0, 0, 0, 0, 0])
}

pub fn abnormal_count(player_id: i32) -> i32 {
    kani_host::call_i32(Op::abnormal_count, [player_id, 0, 0, 0, 0, 0])
}

pub fn abnormal_origin(player_id: i32) -> i32 {
    kani_host::call_i32(Op::abnormal_origin, [player_id, 0, 0, 0, 0, 0])
}

pub fn target(player_id: i32, tile: i32, single_target: i32) -> i32 {
    kani_host::call_i32(Op::target, [player_id, tile, single_target, 0, 0, 0])
}

pub fn targeted_count(player_id: i32) -> i32 {
    kani_host::call_i32(Op::targeted_count, [player_id, 0, 0, 0, 0, 0])
}

pub fn gains_this_turn(player_id: i32) -> i32 {
    kani_host::call_i32(Op::gains_this_turn, [player_id, 0, 0, 0, 0, 0])
}

pub fn lost_this_turn(player_id: i32) -> i32 {
    kani_host::call_i32(Op::lost_this_turn, [player_id, 0, 0, 0, 0, 0])
}

pub fn placed_tile(player_id: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::placed_tile, [player_id, ptr, len, 0, 0, 0])
}

pub fn play_doubled() -> i32 {
    kani_host::call_i32(Op::play_doubled, [0, 0, 0, 0, 0, 0])
}

pub fn set_play_doubled(n: i32) {
    kani_host::call_unit(Op::set_play_doubled, [n, 0, 0, 0, 0, 0]);
}

pub fn schedule_turn_end(player_id: i32, mode: i32, id_ptr: i32, id_len: i32) {
    kani_host::call_unit(
        Op::schedule_turn_end,
        [player_id, mode, id_ptr, id_len, 0, 0],
    );
}

pub fn set_no_money_loss(player_id: i32) {
    kani_host::call_unit(Op::set_no_money_loss, [player_id, 0, 0, 0, 0, 0]);
}

pub fn set_fixed_roll(n: i32, source: i32) {
    kani_host::call_unit(Op::set_fixed_roll, [n, source, 0, 0, 0, 0]);
}

pub fn fixed_roll() -> i32 {
    kani_host::call_i32(Op::fixed_roll, [0, 0, 0, 0, 0, 0])
}

pub fn set_next_steps(player_id: i32, n: i32) {
    kani_host::call_unit(Op::set_next_steps, [player_id, n, 0, 0, 0, 0]);
}

pub fn turn_main_steps() -> i32 {
    kani_host::call_i32(Op::turn_main_steps, [0, 0, 0, 0, 0, 0])
}

pub fn card_build(player_id: i32, tile: i32) -> i32 {
    kani_host::call_i32(Op::card_build, [player_id, tile, 0, 0, 0, 0])
}

#[allow(clippy::too_many_arguments)]
pub fn card_build_as(
    player_id: i32,
    tile: i32,
    charge: i32,
    amount: i32,
    numerator: i32,
    denominator: i32,
    owner_required: i32,
) -> i32 {
    // Six call slots for seven arguments: the `Scaled` pair is packed (the
    // stub answers a constant, so the halves only need to reach the model as
    // one word).
    kani_host::call_i32(
        Op::card_build_as,
        [
            player_id,
            tile,
            charge,
            amount,
            (denominator << 16) | (numerator & 0xFFFF),
            owner_required,
        ],
    )
}

pub fn set_can_build(on: i32) {
    kani_host::call_unit(Op::set_can_build, [on, 0, 0, 0, 0, 0]);
}

pub fn clear_dice() {
    kani_host::call_unit(Op::clear_dice, [0, 0, 0, 0, 0, 0]);
}

pub fn can_build_on(player_id: i32, tile: i32) -> i32 {
    kani_host::call_i32(Op::can_build_on, [player_id, tile, 0, 0, 0, 0])
}

pub fn card_buy(player_id: i32, tile: i32) -> i32 {
    kani_host::call_i32(Op::card_buy, [player_id, tile, 0, 0, 0, 0])
}

pub fn buy_quotes(player_id: i32, kind: i32, buf: i32, n: i32, out: i32) -> i32 {
    kani_host::call_i32(Op::buy_quotes, [player_id, kind, buf, n, out, 0])
}

pub fn ai_agent_choice(player_id: i32, buf: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::ai_agent_choice, [player_id, buf, n, 0, 0, 0])
}

pub fn buy(player_id: i32, tile: i32, kind: i32) -> i32 {
    kani_host::call_i32(Op::buy, [player_id, tile, kind, 0, 0, 0])
}

pub fn acquire(player_id: i32, from: i32, tile: i32, price: i32) -> i32 {
    kani_host::call_i32(Op::acquire, [player_id, from, tile, price, 0, 0])
}

pub fn agent_offer(player_id: i32, agent: i32, tile: i32, kind: i32) -> i32 {
    kani_host::call_i32(Op::agent_offer, [player_id, agent, tile, kind, 0, 0])
}

pub fn card_immune(player_id: i32, cp: i32, cl: i32) -> i32 {
    kani_host::call_i32(Op::card_immune, [player_id, cp, cl, 0, 0, 0])
}

pub fn card_mortgage(player_id: i32, tile: i32) -> i32 {
    kani_host::call_i32(Op::card_mortgage, [player_id, tile, 0, 0, 0, 0])
}

pub fn commit_mortgage(player_id: i32, tile: i32, amount: i32) -> i32 {
    kani_host::call_i32(Op::commit_mortgage, [player_id, tile, amount, 0, 0, 0])
}

pub fn commit_redeem(player_id: i32, tile: i32, amount: i32) -> i32 {
    kani_host::call_i32(Op::commit_redeem, [player_id, tile, amount, 0, 0, 0])
}

pub fn pay_buy(player_id: i32, tile: i32, amount: i32, kind: i32) -> i32 {
    kani_host::call_i32(Op::pay_buy, [player_id, tile, amount, kind, 0, 0])
}

pub fn pay_build(player_id: i32, tile: i32, amount: i32) -> i32 {
    kani_host::call_i32(Op::pay_build, [player_id, tile, amount, 0, 0, 0])
}

pub fn assign_deed(player_id: i32, tile: i32, owner: i32, houses: i32, mortgaged: i32) -> i32 {
    kani_host::call_i32(
        Op::assign_deed,
        [player_id, tile, owner, houses, mortgaged, 0],
    )
}

pub fn card_text_mentions(cp: i32, cl: i32, np: i32, nl: i32) -> i32 {
    kani_host::call_i32(Op::card_text_mentions, [cp, cl, np, nl, 0, 0])
}

pub fn card_prop(ip: i32, il: i32, kp: i32, kl: i32) -> i32 {
    kani_host::call_i32(Op::card_prop, [ip, il, kp, kl, 0, 0])
}

pub fn card_derived(ip: i32, il: i32) -> i32 {
    kani_host::call_i32(Op::card_derived, [ip, il, 0, 0, 0, 0])
}

pub fn gain_fixed(player_id: i32, amount: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::gain_fixed, [player_id, amount, ptr, len, 0, 0])
}

pub fn paid_in_settle() -> i32 {
    kani_host::call_i32(Op::paid_in_settle, [0, 0, 0, 0, 0, 0])
}

pub fn place_card_on(player_id: i32, tile: i32, cp: i32, cl: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::place_card_on, [player_id, tile, cp, cl, ptr, len])
}

pub fn play_from_hand() -> i32 {
    kani_host::call_i32(Op::play_from_hand, [0, 0, 0, 0, 0, 0])
}

pub fn set_build_discount(n: i32, layers: i32) {
    kani_host::call_unit(Op::set_build_discount, [n, layers, 0, 0, 0, 0]);
}

pub fn set_card_immune(player_id: i32, cp: i32, cl: i32, on: i32) -> i32 {
    kani_host::call_i32(Op::set_card_immune, [player_id, cp, cl, on, 0, 0])
}

pub fn set_card_tile(player_id: i32, cp: i32, cl: i32, tile: i32) -> i32 {
    kani_host::call_i32(Op::set_card_tile, [player_id, cp, cl, tile, 0, 0])
}

pub fn set_extreme(v: i32) {
    kani_host::call_unit(Op::set_extreme, [v, 0, 0, 0, 0, 0]);
}

pub fn turn_rolls(buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::turn_rolls, [buf, cap, 0, 0, 0, 0])
}

pub fn turn_snapshot(player_id: i32, buf: i32) -> i32 {
    kani_host::call_i32(Op::turn_snapshot, [player_id, buf, 0, 0, 0, 0])
}

pub fn turn_start_pos(player_id: i32) -> i32 {
    kani_host::call_i32(Op::turn_start_pos, [player_id, 0, 0, 0, 0, 0])
}

pub fn unplace_card_named(player_id: i32, cp: i32, cl: i32) -> i32 {
    kani_host::call_i32(Op::unplace_card_named, [player_id, cp, cl, 0, 0, 0])
}

pub fn held_names(player_id: i32, p: i32, n: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::held_names, [player_id, p, n, buf, cap, 0])
}

pub fn nearest(by: i32, kind: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::nearest, [by, kind, buf, cap, 0, 0])
}

pub fn nearest_with_prop(by: i32, kind: i32, kp: i32, kl: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::nearest_with_prop, [by, kind, kp, kl, buf, cap])
}

pub fn designations(player_id: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::designations, [player_id, buf, cap, 0, 0, 0])
}

pub fn event_card_ids(buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::event_card_ids, [buf, cap, 0, 0, 0, 0])
}

pub fn cancel_designation(seat: i32) {
    kani_host::call_unit(Op::cancel_designation, [seat, 0, 0, 0, 0, 0]);
}

pub fn designation_cancelled(seat: i32) -> i32 {
    kani_host::call_i32(Op::designation_cancelled, [seat, 0, 0, 0, 0, 0])
}

pub fn gate(player_id: i32, kind: i32) -> i32 {
    kani_host::call_i32(Op::gate, [player_id, kind, 0, 0, 0, 0])
}

pub fn settle_tile_at(player_id: i32, tile: i32, is_main_move: i32) -> i32 {
    kani_host::call_i32(Op::settle_tile_at, [player_id, tile, is_main_move, 0, 0, 0])
}

pub fn card_offer_build(player_id: i32, buf: i32, n: i32) -> i32 {
    kani_host::call_i32(Op::card_offer_build, [player_id, buf, n, 0, 0, 0])
}

// `do_move_roll` is `roll_direct(..., RollPurpose::Move)` in `ctx`; the old
// dedicated import is gone (v102).

pub fn roll_recast(roll_id: i32, source: i32) -> i32 {
    kani_host::call_i32(Op::roll_recast, [roll_id, source, 0, 0, 0, 0])
}

pub fn roll_move(player_id: i32, source: i32) -> i32 {
    kani_host::call_i32(Op::roll_move, [player_id, source, 0, 0, 0, 0])
}

pub fn roll_pick(roll_id: i32, index: i32) {
    kani_host::call_unit(Op::roll_pick, [roll_id, index, 0, 0, 0, 0]);
}

pub fn roll_current() -> i32 {
    kani_host::call_i32(Op::roll_current, [0, 0, 0, 0, 0, 0])
}

pub fn roll_face(roll_id: i32, index: i32) -> i32 {
    kani_host::call_i32(Op::roll_face, [roll_id, index, 0, 0, 0, 0])
}

pub fn roll_unused_face(roll_id: i32) -> i32 {
    kani_host::call_i32(Op::roll_unused_face, [roll_id, 0, 0, 0, 0, 0])
}

pub fn roll_rerolled(roll_id: i32) -> i32 {
    kani_host::call_i32(Op::roll_rerolled, [roll_id, 0, 0, 0, 0, 0])
}

pub fn rolls_by_player(player_id: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::rolls_by_player, [player_id, buf, cap, 0, 0, 0])
}

pub fn trigger_roll(buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::trigger_roll, [buf, cap, 0, 0, 0, 0])
}

pub fn set_move_settle_answer(player_id: i32, answer: i32) {
    kani_host::call_unit(Op::set_move_settle_answer, [player_id, answer, 0, 0, 0, 0]);
}

pub fn move_settle_answer(player_id: i32) -> i32 {
    kani_host::call_i32(Op::move_settle_answer, [player_id, 0, 0, 0, 0, 0])
}

pub fn set_turn_end_settle_answer(player_id: i32, answer: i32) {
    kani_host::call_unit(
        Op::set_turn_end_settle_answer,
        [player_id, answer, 0, 0, 0, 0],
    );
}

pub fn turn_end_settle_answer(player_id: i32) -> i32 {
    kani_host::call_i32(Op::turn_end_settle_answer, [player_id, 0, 0, 0, 0, 0])
}

pub fn placed_cards(player_id: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::placed_cards, [player_id, buf, cap, 0, 0, 0])
}

pub fn field_instances(player_id: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::field_instances, [player_id, buf, cap, 0, 0, 0])
}

pub fn unplace_at(uid: i32, destination: i32, cause: i32) -> i32 {
    kani_host::call_i32(Op::unplace_at, [uid, destination, cause, 0, 0, 0])
}

pub fn tile_of(uid: i32) -> i32 {
    kani_host::call_i32(Op::tile_of, [uid, 0, 0, 0, 0, 0])
}

pub fn set_tile_at(uid: i32, tile: i32) -> i32 {
    kani_host::call_i32(Op::set_tile_at, [uid, tile, 0, 0, 0, 0])
}

pub fn is_own_placement(uid: i32) -> i32 {
    kani_host::call_i32(Op::is_own_placement, [uid, 0, 0, 0, 0, 0])
}

pub fn is_face_down_at(uid: i32) -> i32 {
    kani_host::call_i32(Op::is_face_down_at, [uid, 0, 0, 0, 0, 0])
}

pub fn set_face_down_at(uid: i32, on: i32, cause: i32) -> i32 {
    kani_host::call_i32(Op::set_face_down_at, [uid, on, cause, 0, 0, 0])
}

pub fn is_immune_at(uid: i32) -> i32 {
    kani_host::call_i32(Op::is_immune_at, [uid, 0, 0, 0, 0, 0])
}

pub fn is_immune_from_at(uid: i32, by: i32) -> i32 {
    kani_host::call_i32(Op::is_immune_from_at, [uid, by, 0, 0, 0, 0])
}

pub fn set_immune_at(uid: i32, on: i32) -> i32 {
    kani_host::call_i32(Op::set_immune_at, [uid, on, 0, 0, 0, 0])
}

pub fn set_build_cost_pct(pct: i32) {
    kani_host::call_unit(Op::set_build_cost_pct, [pct, 0, 0, 0, 0, 0]);
}

pub fn set_card_face_down(player_id: i32, cp: i32, cl: i32, down: i32) -> i32 {
    kani_host::call_i32(Op::set_card_face_down, [player_id, cp, cl, down, 0, 0])
}

pub fn card_face_down(player_id: i32, cp: i32, cl: i32) -> i32 {
    kani_host::call_i32(Op::card_face_down, [player_id, cp, cl, 0, 0, 0])
}

pub fn zone_of(instance: i32) -> i32 {
    kani_host::call_i32(Op::zone_of, [instance, 0, 0, 0, 0, 0])
}

pub fn attachment_host(instance: i32) -> i32 {
    kani_host::call_i32(Op::attachment_host, [instance, 0, 0, 0, 0, 0])
}

pub fn attached_cards(host: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::attached_cards, [host, buf, cap, 0, 0, 0])
}

pub fn created_cards(creator: i32, buf: i32, cap: i32) -> i32 {
    kani_host::call_i32(Op::created_cards, [creator, buf, cap, 0, 0, 0])
}

pub fn earliest_owned_tile(player_id: i32) -> i32 {
    kani_host::call_i32(Op::earliest_owned_tile, [player_id, 0, 0, 0, 0, 0])
}

pub fn instance_owner(instance: i32) -> i32 {
    kani_host::call_i32(Op::instance_owner, [instance, 0, 0, 0, 0, 0])
}

pub fn attach_card(host: i32, ptr: i32, len: i32, cause: i32, face_down: i32) -> i32 {
    kani_host::call_i32(Op::attach_card, [host, ptr, len, cause, face_down, 0])
}

pub fn detach_card(instance: i32, dest: i32, cause: i32) -> i32 {
    kani_host::call_i32(Op::detach_card, [instance, dest, cause, 0, 0, 0])
}

pub fn set_instance_owner(instance: i32, owner: i32) -> i32 {
    kani_host::call_i32(Op::set_instance_owner, [instance, owner, 0, 0, 0, 0])
}

pub fn set_created_by_at(instance: i32, creator: i32) -> i32 {
    kani_host::call_i32(Op::set_created_by_at, [instance, creator, 0, 0, 0, 0])
}

pub fn set_ineffective_at(instance: i32, on: i32) -> i32 {
    kani_host::call_i32(Op::set_ineffective_at, [instance, on, 0, 0, 0, 0])
}

pub fn is_ineffective_at(instance: i32) -> i32 {
    kani_host::call_i32(Op::is_ineffective_at, [instance, 0, 0, 0, 0, 0])
}

pub fn rehome_card(tile: i32, owner: i32) -> i32 {
    kani_host::call_i32(Op::rehome_card, [tile, owner, 0, 0, 0, 0])
}

pub fn play_hand_card(player_id: i32, ptr: i32, len: i32) -> i32 {
    kani_host::call_i32(Op::play_hand_card, [player_id, ptr, len, 0, 0, 0])
}

pub fn add_co_owner(tile: i32, player_id: i32) -> i32 {
    kani_host::call_i32(Op::add_co_owner, [tile, player_id, 0, 0, 0, 0])
}

pub fn is_co_owner(tile: i32, player_id: i32) -> i32 {
    kani_host::call_i32(Op::is_co_owner, [tile, player_id, 0, 0, 0, 0])
}

pub fn owns_tile(tile: i32, player_id: i32) -> i32 {
    kani_host::call_i32(Op::owns_tile, [tile, player_id, 0, 0, 0, 0])
}

pub fn mortgaged_for(tile: i32, player_id: i32) -> i32 {
    kani_host::call_i32(Op::mortgaged_for, [tile, player_id, 0, 0, 0, 0])
}
