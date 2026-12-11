//! Unit `r`: clause proofs (Roselia cards).
//!
//! Per clause (KANI-FOUNDATION.md): iff + no-op/cover + mutant. Specs live in
//! `crate::spec::r` and come from the 规则书 clause docs only.
//!
//! ## Concrete-user pattern (TRIAGE-LOG `ppcost` FLOOR bisect)
//!
//! A symbolic player index (`any_player_in`) is a BMC cliff: CBMC never
//! returns. With `n_players = 2` and a **concrete** user seat the proof
//! verifies in minutes. Iff harnesses are `*_iff_at(user)` called from two
//! `#[kani::proof]`s with `user = 0` and `user = 1` (every clause here is
//! seat-symmetric 「自己的」 / self-facing). Mutants use a single concrete
//! user (disagreement is also seat-symmetric).
//!
//! Per-body host-op subset (`host_subset!`) covers only the ops that body
//! reaches; anything else hits `outside_subset` (loud FAIL). Direct
//! `*_kani` body calls keep CBMC's call graph at ONE body (no `call_body_idx`
//! trampoline IF-chain).

use card_sdk::kani_host::{Args, Op};

use crate::board;
use crate::harness::{self, SparsePlay};
use crate::host;
use crate::intern;
use crate::invoke;
use crate::spec::r as spec;
use crate::world::{self, Effect, MAX_LOG, MAX_PLAYERS};

// ---------------------------------------------------------------------------
// Per-body host-op subsets (outside → loud FAIL).
//
// Ops listed are what the unmodified body reaches (aliases folded:
// `add_held_by_name`→add_held, `set_crystals`/`decay`→set/add_counter_self,
// `ask_*`→ask, `place_card`→place_card_at, `is_deed`→tile_is).
// Dead-path ops under the harness isolation are listed too, so an isolation
// break surfaces as a spec failure rather than an undeclared-op panic.
// ---------------------------------------------------------------------------

/// `R:[衍生] 觉悟` play — `set_dest` + `gain`.
crate::host_subset!(resolve_dispatch {
    set_dest => arm_set_fate,
    gain | gain_typed | gain_fixed => arm_gain,
});

/// `R:曲奇时间` play — discard size, shuffle, log, gain.
crate::host_subset!(cookie_dispatch {
    discard_size => arm_discard_size,
    shuffle_into_deck => arm_shuffle_into_deck,
    log | effect => arm_log,
    gain | gain_typed | gain_fixed => arm_gain,
});

/// `R:Sprechchor` play body only (`cant_play` is not invoked).
crate::host_subset!(sprechchor_dispatch {
    roll | roll_direct => arm_roll,
    gain | gain_typed | gain_fixed => arm_gain,
});

/// `R:（亚子）黑暗大魔姬亚子` counteract — stun, cancel pay, off-hand draw.
/// `play_from_hand` is a protocol stub (always 0 = off-hand).
crate::host_subset!(ako_dark_dispatch {
    apply_abnormal => arm_apply_abnormal,
    log | log_as | effect => arm_log,
    trig_set_pay_amount => arm_trig_set_pay_amount,
    is_placed => arm_is_placed,
    // `stun::add` / `stun::get` ride the generic state surface + the abnormal
    // gate (status host).
    gate => arm_gate,
    state_get => arm_state_get,
    state_set => arm_state_set,
    state_add => arm_state_add,
    raise_after => arm_raise_after,
    // `stun::add`'s `source_of` names the grant's source.
    trig_player => arm_trig_player,
    draw => arm_draw,
});

/// `R:Fire bird` play — pay 1600, ask X, place, set crystals.
crate::host_subset!(fire_bird_play_dispatch {
    pay => arm_pay,
    pay_command => arm_pay_command,
    ask => arm_ask,
    opt_str => arm_opt,
    set_dest => arm_set_fate,
    place_card_at => arm_place_card,
    set_counter_self => arm_set_counter_self,
    // The turn-end tick countdown (`set_turns_left` → `set_self_prop`); the
    // play proof does not read it back.
    set_self_prop => arm_set_self_prop,
    set_prop_at => arm_set_prop_at,
    set_ineffective_at => arm_set_ineffective_at,
    self_uid => arm_self_uid,
    log | effect => arm_log,
});

/// `R:Fire bird` TurnEnd — pay 400 + crystal decay.
crate::host_subset!(fire_bird_burn_dispatch {
    pay => arm_pay,
    pay_command => arm_pay_command,
    add_counter_self => arm_add_counter_self,
    // The turn-end tick reads `turnsLeft` back (`dec_turns_left`); the crystal
    // decay reads the count before the add.
    self_prop => arm_self_prop,
    set_self_prop => arm_set_self_prop,
    counter_self => arm_counter_self,
    log | effect => arm_log,
});

/// `R:NFO` play — roll + face 1..=6 (6 runs 1..=5). Face 2's move/split and
/// face 4's replay are listed (the sparse world usually early-returns them;
/// if isolation breaks the body runs and the face-1 slice is unaffected).
crate::host_subset!(nfo_play_dispatch {
    roll | roll_direct => arm_roll,
    schedule_turn_end => arm_schedule_turn_end,
    log | effect => arm_log,
    // `ctx::player_out` reads `player_count` under Kani before the out bit.
    player_out => arm_player_out,
    player_count => arm_player_count,
    gain | gain_typed | gain_fixed => arm_gain,
    tile_count => arm_tile_count,
    player_pos => arm_player_pos,
    others_count => arm_others_count,
    others_at => arm_others_at,
    players_on_count => arm_players_on_count,
    players_on_at => arm_players_on_at,
    tile_forward | dist => arm_dist,
    set_steps | set_settles => arm_protocol_stub,
    run_planned_move => arm_card_move,
    tile_steps_ahead => arm_tile_steps_ahead,
    pay_total | pay_leg => arm_pay_to,
    set_dest => arm_set_fate,
    place_card_at => arm_place_card,
    cards_in => arm_cards_in,
    query_guard | declared_arg | play_card => arm_protocol_stub,
    ask | opt_str | opt_int | opt_tile | opt_price | opt_ai => arm_ask,
    take_card => arm_take_card,
    to_discard => arm_to_discard,
    add_to_dest => arm_add_to_dest,
    add_held => arm_add_held,
    // face 5 keeps a lingering hook alive and adds crystals to the character
    // card -- the mock has no persona skill, so the player-token fallback runs.
    linger => arm_linger,
    persona_skill => arm_band_skill,
    card_counter => arm_card_counter,
    add_card_counter => arm_add_card_counter,
    count_held | count_held_name => arm_count_held,
    // The opener / designation gates read the cancellation flag (ABI-04).
    designation_cancelled => arm_designation_cancelled,
    cancel_designation => arm_cancel_designation,
    // v108 plan flags / walk control / geometry readers (G04).
    set_forced | set_main_override | void_walk | clear_steps | add_extra_steps => arm_stub_zero,
    move_planned_teleport | move_pay_factor | move_rent_factor | move_effective_steps
        | move_forced | trig_move_rolled | trig_move_effective_steps => arm_stub_zero,
    nearest_tile_on_axis | farthest_tile_on_axis => arm_stub_neg,
    // 「移动到你前方最近一名玩家的前方一格」 -- `nearest_ahead`.
    nearest | nearest_with_prop => arm_nearest,
});

/// `R:NFO` AtEnd — one [停留] layer.
crate::host_subset!(nfo_at_end_dispatch {
    apply_abnormal => arm_apply_abnormal,
    designation_cancelled => arm_designation_cancelled,
    // `stay::add` is the status host's kernel: abnormal gate, state key
    // writes, the raise, and the grant's `source_of`.
    gate => arm_gate,
    state_get => arm_state_get,
    state_set => arm_state_set,
    state_add => arm_state_add,
    raise_after => arm_raise_after,
    trig_player => arm_trig_player,
    log_as => arm_log,
    // The [停留] move-gate latch / un-latch.
    skip_main_move => arm_skip_main_move,
    clear_move_skip => arm_clear_move_skip,
    log | effect => arm_log,
});

/// `R:学生会的检查` counteract — insert 觉悟, no-build prop, optional place.
/// Isolation (no owned deed with a house cost) keeps the body at the insert;
/// the post-return ops (`pay` / place / `rent_of` for the refund threshold) are
/// listed so an isolation break is a spec failure.
crate::host_subset!(council_dispatch {
    add_to_dest => arm_add_to_dest,
    log | effect => arm_log,
    set_self_prop => arm_set_self_prop,
    linger => arm_protocol_stub,
    player_pos => arm_player_pos,
    owned_count => arm_owned_count,
    owned_at => arm_owned_at,
    dist => arm_dist,
    build_cost => arm_build_cost,
    rent_of => arm_rent_of,
    ask => arm_ask,
    pay => arm_pay,
    set_dest => arm_set_fate,
    place_card_on => arm_place_card_on,
    state_set => arm_state_set,
});

/// `R:（燐子）Ringing Bloom` play — place + (2) house-count override.
crate::host_subset!(ringing_bloom_dispatch {
    set_dest => arm_set_fate,
    place_card_at => arm_place_card,
    log | effect => arm_log,
    owned_count => arm_owned_count,
    owned_at => arm_owned_at,
    tile_is => arm_tile_is,
    houses_of => arm_houses_of,
    set_self_prop => arm_set_self_prop,
    set_tile_prop => arm_set_tile_prop,
});

// ---------------------------------------------------------------------------
// shared sparse 2-seat world (concrete user; see module docs)
// ---------------------------------------------------------------------------

/// Sparse 2-seat world **in place**. `user` is a concrete seat in `{0, 1}`.
/// Install the per-body `host_subset!` backend first.
fn sparse_r_world(user: i32) {
    debug_assert!(user == 0 || user == 1);
    harness::sparse_play_world(SparsePlay {
        used_seats: 2,
        n_players: 2,
        ..Default::default()
    });
    world::with_world_mut(|w| {
        w.trig_player = user;
        w.symbolic_answers = true;
    });
}

fn log_slice() -> ([Effect; MAX_LOG], usize) {
    world::with_world(|w| (w.log, w.log_n))
}

/// `state_key::STUN` as a world key (the status verbs write the state key, not
/// the `w.stun` pilot slot — `arm_apply_abnormal` is no longer on this path).
fn stun_key() -> crate::intern::NameId {
    crate::intern::intern(bandori_std::state_key::STUN)
}

fn effects_of(logbuf: &[Effect; MAX_LOG], log_n: usize) -> &[Effect] {
    &logbuf[..log_n]
}

// ===========================================================================
// C-R-觉悟-01 / C-R-觉悟-02 -- `R:[衍生] 觉悟`
// 「[特]：此卡[移除]时获得1000资金。」 「[手]：[移除]此卡。」
// ===========================================================================

/// Shared iff body at a concrete seat (ppcost). `user` ∈ {0, 1}.
fn resolve_play_iff_at(user: i32) {
    host::install_backend(resolve_dispatch);
    sparse_r_world(user);

    let condition = world::snapshot();
    invoke::unwrap_done(card_roselia::resolve::resolve_kani(user));
    let post = world::snapshot();
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);

    kani::cover!(log_n == 1, "one effect");
    crate::kassert!(
        spec::resolve_play_log_ok(effects, user),
        "C-R-觉悟-01: exactly GainMoney 1000"
    );
    crate::kassert!(
        spec::resolve_play_post_ok(&condition, &post, user),
        "C-R-觉悟-01: only the user's money moves, +1000"
    );
}

/// C-R-觉悟-01 iff at seat 0 (`n_players = 2`).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn resolve_play_iff() {
    resolve_play_iff_at(0);
}

/// Same iff at seat 1 — two harnesses cover every seat
/// (seat-symmetric clause 「自己的」; symbolic user is a BMC cliff).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn resolve_play_user1_iff() {
    resolve_play_iff_at(1);
}

/// MUTANT companion: the off-by-one / wrong-amount spec must NOT match.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn resolve_play_mutant_is_detected() {
    let user = 0i32;
    host::install_backend(resolve_dispatch);
    sparse_r_world(user);
    invoke::unwrap_done(card_roselia::resolve::resolve_kani(user));
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    crate::kassert!(
        !spec::resolve_play_log_ok_mutant(effects, user),
        "mutant: card does not pay 2000"
    );
}

/// MUTANT (should_panic): the wrong-amount spec fails against the real body.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST)]
#[kani::unwind(24)]
#[kani::should_panic]
pub fn resolve_play_mutant_2000() {
    let user = 0i32;
    host::install_backend(resolve_dispatch);
    sparse_r_world(user);
    invoke::unwrap_done(card_roselia::resolve::resolve_kani(user));
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    crate::kassert!(
        spec::resolve_play_log_ok_mutant(effects, user),
        "mutant: not a 2000 spec"
    );
}

// ===========================================================================
// C-R-曲奇时间-02 -- +500·X
// Clause 01's shuffle is present in the body (`shuffle_into_deck`) but the
// pile-multiset clause is not the assertion here; X is the pre-discard size.
// ===========================================================================

/// Shared iff body at a concrete seat (ppcost). `user` ∈ {0, 1}.
fn cookie_pay_iff_at(user: i32) {
    host::install_backend(cookie_dispatch);
    sparse_r_world(user);
    let n: u8 = kani::any();
    kani::assume(n >= 1 && n <= 8);
    world::with_world_mut(|w| {
        w.discard_n = n;
        let mut i = 0usize;
        while i < n as usize {
            w.discard_pile[i] = kani::any();
            i += 1;
        }
    });
    let x = spec::cookie_x(n as i32);

    let condition = world::snapshot();
    // Gate: discard non-empty (the book's condition). The `cant_play` gate is
    // covered by the non-empty discard assumption; we call the play body.
    invoke::unwrap_done(card_roselia::cookie_time::play_kani(user));
    let post = world::snapshot();
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);

    kani::cover!(x == 1, "X=1");
    kani::cover!(x == 3, "X=3");
    kani::cover!(x == 8, "X=8");
    crate::kassert!(
        spec::cookie_pay_log_ok(effects, user, x),
        "C-R-曲奇时间-02: exactly GainMoney 500*X"
    );
    crate::kassert!(
        spec::cookie_pay_post_ok(&condition, &post, user, x),
        "C-R-曲奇时间-02: money +500*X only"
    );
}

/// C-R-曲奇时间-02 iff at seat 0 (`n_players = 2`).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(32)]
pub fn cookie_pay_iff() {
    cookie_pay_iff_at(0);
}

/// Same iff at seat 1 (seat-symmetric 「自己弃牌堆」).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(32)]
pub fn cookie_pay_user1_iff() {
    cookie_pay_iff_at(1);
}

/// MUTANT companion.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(32)]
pub fn cookie_pay_mutant_is_detected() {
    let user = 0i32;
    host::install_backend(cookie_dispatch);
    sparse_r_world(user);
    let n: u8 = kani::any();
    kani::assume(n >= 1 && n <= 8);
    world::with_world_mut(|w| w.discard_n = n);
    let x = spec::cookie_x(n as i32);
    invoke::unwrap_done(card_roselia::cookie_time::play_kani(user));
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    let wrong = spec::cookie_pay_amount_mutant(x);
    crate::kassert!(
        !matches!(effects.first(), Some(Effect::GainMoney { n, .. }) if *n == wrong),
        "mutant: gain is not 500*(X+1)"
    );
}

// ===========================================================================
// C-R-Sprechchor-02 -- 1000 + X*120
// ===========================================================================

/// Shared iff body at a concrete seat (ppcost). `user` ∈ {0, 1}.
fn sprechchor_pay_iff_at(user: i32) {
    host::install_backend(sprechchor_dispatch);
    sparse_r_world(user);

    let condition = world::snapshot();
    invoke::unwrap_done(card_roselia::sprechchor::sprechchor_kani(user));
    let post = world::snapshot();
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);

    // Recover the rolled face from the gain amount: n = 1000 + X*120.
    crate::kassert!(log_n == 1, "C-R-Sprechchor-02: exactly one effect");
    let n = match effects.first() {
        Some(Effect::GainMoney { n, .. }) => *n,
        _ => {
            crate::kassert!(false, "C-R-Sprechchor-02: effect must be GainMoney");
            0
        }
    };
    let x = (n - 1000) / 120;
    kani::cover!(x == 1, "face 1");
    kani::cover!(x == 20, "face 20");
    crate::kassert!(
        spec::sprechchor_face_ok(x),
        "C-R-Sprechchor-02: face in 1..=20"
    );
    crate::kassert!(
        spec::sprechchor_log_ok(effects, user, x),
        "C-R-Sprechchor-02: gain is exactly 1000+X*120"
    );
    crate::kassert!(
        spec::sprechchor_post_ok(&condition, &post, user, x),
        "C-R-Sprechchor-02: only the user's money moves"
    );
}

/// C-R-Sprechchor-02 iff at seat 0 (`n_players = 2`).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn sprechchor_pay_iff() {
    sprechchor_pay_iff_at(0);
}

/// Same iff at seat 1 (seat-symmetric 「自己」).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn sprechchor_pay_user1_iff() {
    sprechchor_pay_iff_at(1);
}

/// MUTANT companion.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn sprechchor_pay_mutant_is_detected() {
    let user = 0i32;
    host::install_backend(sprechchor_dispatch);
    sparse_r_world(user);
    invoke::unwrap_done(card_roselia::sprechchor::sprechchor_kani(user));
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    let n = match effects.first() {
        Some(Effect::GainMoney { n, .. }) => *n,
        _ => -1,
    };
    let x = (n - 1000) / 120;
    crate::kassert!(
        n != spec::sprechchor_gain_mutant(x),
        "mutant: gain is not 1000+(X+1)*120"
    );
}

// ===========================================================================
// C-R-黑暗大魔姬亚子-02 / -03 -- stun + off-hand draw
// The body keys the draw on `is_placed()` (the declaration's own origin), so
// the world pins a placed instance (`field_n = 1`) and the harness proves the
// off-hand activation. The from-hand no-draw half is BLOCKED-HOST (see the
// unit table).
// ===========================================================================

/// Shared iff body at a concrete seat (ppcost). `user` ∈ {0, 1}.
/// `trig_target` is the other living seat (the pay's counterparty).
fn ako_dark_offhand_iff_at(user: i32) {
    host::install_backend(ako_dark_dispatch);
    sparse_r_world(user);
    let pay_amount = kani::any();
    kani::assume(pay_amount > 0 && pay_amount <= 10_000);
    world::with_world_mut(|w| {
        w.pay_amount = pay_amount;
        w.trig_value = pay_amount;
        // The other seat in a 2-player world (clause is self-facing; which
        // other player is the pay target does not change the body).
        w.trig_target = 1 - user;
        // The declaration came from a placed instance (off-hand).
        w.field_n = 1;
    });

    let condition = world::snapshot();
    let pre_stun = world::with_world(|w| w.key_get(user, stun_key()));
    invoke::unwrap_done(card_roselia::ako_dark::counteract_kani(user));
    let post = world::snapshot();
    let post_stun = world::with_world(|w| w.key_get(user, stun_key()));
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);

    kani::cover!(log_n == 3, "stun + cancel + draw");
    crate::kassert!(
        spec::ako_dark_offhand_log_ok(effects, user),
        "C-R-黑暗大魔姬亚子-02/03: GiveStun{1} + set_pay_amount{0} + Draw{1}"
    );
    crate::kassert!(
        spec::ako_dark_stun_ok(pre_stun, post_stun),
        "C-R-黑暗大魔姬亚子-02: +1 stun layer (state key)"
    );
    crate::kassert!(
        spec::ako_dark_post_ok(&condition, &post, user),
        "C-R-黑暗大魔姬亚子-02: pay zeroed, money unchanged"
    );
}

/// C-R-黑暗大魔姬亚子-02/03 iff at seat 0 (`n_players = 2`).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn ako_dark_offhand_iff() {
    ako_dark_offhand_iff_at(0);
}

/// Same iff at seat 1 (seat-symmetric 「自己」; target is the other seat).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn ako_dark_offhand_user1_iff() {
    ako_dark_offhand_iff_at(1);
}

/// MUTANT companion: not a 2-stun spec.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn ako_dark_mutant_is_detected() {
    let user = 0i32;
    host::install_backend(ako_dark_dispatch);
    sparse_r_world(user);
    world::with_world_mut(|w| {
        w.pay_amount = 500;
        w.trig_value = 500;
        w.trig_target = 1;
    });
    let pre_stun = world::with_world(|w| w.key_get(user, stun_key()));
    invoke::unwrap_done(card_roselia::ako_dark::counteract_kani(user));
    let post_stun = world::with_world(|w| w.key_get(user, stun_key()));
    crate::kassert!(
        !spec::ako_dark_stun_ok_mutant(pre_stun, post_stun),
        "mutant: stun delta is not 2"
    );
}

// ===========================================================================
// C-R-Fire bird-01 -- pay 1600, place, X crystals
// OPEN-CHARGE-X: the body offers 1..=10 and pins `x.max(1)`.
// NOTE: `ctx::ask_number` under Kani only supports ranges of width ≤ 4 and
// `kani::assert`s on 1..=10. That SDK limit fails this harness closed (no
// #[ignore]); it is not a body or spec gap.
// ===========================================================================

/// Shared iff body at a concrete seat (ppcost). `user` ∈ {0, 1}.
fn fire_bird_place_iff_at(user: i32) {
    host::install_backend(fire_bird_play_dispatch);
    sparse_r_world(user);
    // Condition from the clause doc: the user has ≥1600 money.
    world::with_world_mut(|w| {
        let m = w.money[user as usize];
        if m < spec::fire_bird_cost() {
            w.money[user as usize] = spec::fire_bird_cost();
        }
    });

    let condition = world::snapshot();
    invoke::unwrap_done(card_roselia::fire_bird::play_kani(user));
    let post = world::snapshot();
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    let card = crate::world::card_slot_of("R:Fire bird");

    kani::cover!(log_n >= 2, "pay + place");
    crate::kassert!(
        spec::fire_bird_place_log_ok(effects, user, card),
        "C-R-Fire bird-01: PayMoney 1600 + PlaceCard"
    );
    crate::kassert!(
        spec::fire_bird_place_post_ok(&condition, &post, user),
        "C-R-Fire bird-01: money -1600"
    );
}

/// C-R-Fire bird-01 iff at seat 0 (`n_players = 2`).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(32)]
pub fn fire_bird_place_iff() {
    fire_bird_place_iff_at(0);
}

/// Same iff at seat 1 (seat-symmetric 「自己场地」).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(32)]
pub fn fire_bird_place_user1_iff() {
    fire_bird_place_iff_at(1);
}

/// MUTANT companion.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(32)]
pub fn fire_bird_place_mutant_is_detected() {
    let user = 0i32;
    host::install_backend(fire_bird_play_dispatch);
    sparse_r_world(user);
    world::with_world_mut(|w| {
        w.money[user as usize] = spec::fire_bird_cost();
    });
    invoke::unwrap_done(card_roselia::fire_bird::play_kani(user));
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    let card = crate::world::card_slot_of("R:Fire bird");
    crate::kassert!(
        !spec::fire_bird_place_log_ok_mutant(effects, user, card),
        "mutant: first effect is not a 1600 gain"
    );
}

/// A payer who cannot cover 1600 arms 「视为此卡未生效」 (CH-07, C-Q5(a)): no
/// place, no X, and the play's waste bit is set.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(32)]
pub fn fire_bird_shortfall_wasted_iff() {
    let user = 0i32;
    host::install_backend(fire_bird_play_dispatch);
    sparse_r_world(user);
    world::with_world_mut(|w| {
        // A hand play's `self_uid()` is `-1` (the waste bit rides the play).
        w.bound_uid = -1;
        w.money[user as usize] = 0;
        w.pay_shortfall = true;
    });
    invoke::unwrap_done(card_roselia::fire_bird::play_kani(user));
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    crate::kassert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::PlaceCard { .. })),
        "C-R-Fire bird: no placement on a shortfall"
    );
    crate::kassert!(
        world::with_world(|w| w.play_ineffective),
        "C-R-Fire bird: the waste bit is armed"
    );
}

// ===========================================================================
// C-R-Fire bird-02 -- turn-end burn 400 + 1 crystal
// ===========================================================================

/// Shared iff body at a concrete seat (ppcost). `user` ∈ {0, 1}.
fn fire_bird_burn_iff_at(user: i32) {
    host::install_backend(fire_bird_burn_dispatch);
    sparse_r_world(user);
    world::with_world_mut(|w| {
        let m = w.money[user as usize];
        if m < spec::fire_bird_burn_pay() {
            w.money[user as usize] = spec::fire_bird_burn_pay();
        }
        // Crystals present for the decay half (pay is unconditional).
        w.key_set(user, crate::intern::intern("crystals"), 1);
    });

    let condition = world::snapshot();
    invoke::unwrap_done(card_roselia::fire_bird::turn_end_kani(user));
    let post = world::snapshot();
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);

    kani::cover!(log_n >= 1, "pay 400");
    crate::kassert!(
        spec::fire_bird_burn_log_ok(effects, user),
        "C-R-Fire bird-02: PayMoney 400 (+ crystal decay)"
    );
    crate::kassert!(
        spec::only_player_money_delta(&condition, &post, user, -spec::fire_bird_burn_pay(), 1),
        "C-R-Fire bird-02: money -400"
    );
}

/// C-R-Fire bird-02 iff at seat 0 (`n_players = 2`).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn fire_bird_burn_iff() {
    fire_bird_burn_iff_at(0);
}

/// Same iff at seat 1 (seat-symmetric 「自己」).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn fire_bird_burn_user1_iff() {
    fire_bird_burn_iff_at(1);
}

/// MUTANT companion.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn fire_bird_burn_mutant_is_detected() {
    let user = 0i32;
    host::install_backend(fire_bird_burn_dispatch);
    sparse_r_world(user);
    invoke::unwrap_done(card_roselia::fire_bird::turn_end_kani(user));
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    crate::kassert!(
        !spec::fire_bird_burn_log_ok_mutant(effects, user),
        "mutant: not a 400 gain"
    );
}

// ===========================================================================
// C-R-NFO-03 -- face 1 = +1500
// The roll is symbolic 1..=6 inside the body; cover each face and assert the
// face-1 slice exactly. Faces 2-6 have their own clauses (unit table).
// C-R-NFO-02 is the separate `AtEnd` entry.
// ===========================================================================

/// Shared iff body at a concrete seat (ppcost). `user` ∈ {0, 1}.
fn nfo_face1_iff_at(user: i32) {
    host::install_backend(nfo_play_dispatch);
    sparse_r_world(user);

    let condition = world::snapshot();
    invoke::unwrap_done(card_roselia::nfo::play_kani(user));
    let post = world::snapshot();
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);

    // Recover the face from the gain amount when face 1 fired.
    let face1 = log_n == 1
        && matches!(effects[0], Effect::GainMoney { player: p, n } if p == user && n == spec::nfo_face1_gain());
    kani::cover!(face1, "face 1 fires");
    kani::cover!(!face1, "other face");
    if face1 {
        crate::kassert!(
            spec::nfo_face1_log_ok(effects, user),
            "C-R-NFO-03: exactly GainMoney 1500"
        );
        crate::kassert!(
            spec::only_player_money_delta(&condition, &post, user, spec::nfo_face1_gain(), 1),
            "C-R-NFO-03: money +1500 only"
        );
    }
}

/// C-R-NFO-03 (face-1 slice) iff at seat 0 (`n_players = 2`).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(32)]
pub fn nfo_face1_iff() {
    nfo_face1_iff_at(0);
}

/// Same iff at seat 1 (seat-symmetric 「自己」).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(32)]
pub fn nfo_face1_user1_iff() {
    nfo_face1_iff_at(1);
}

/// MUTANT companion for face 1.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(32)]
pub fn nfo_face1_mutant_is_detected() {
    let user = 0i32;
    host::install_backend(nfo_play_dispatch);
    sparse_r_world(user);
    invoke::unwrap_done(card_roselia::nfo::play_kani(user));
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    let face1 = log_n == 1
        && matches!(effects[0], Effect::GainMoney { player: p, n } if p == user && n == spec::nfo_face1_gain());
    if face1 {
        let wrong = spec::nfo_face1_gain_mutant();
        crate::kassert!(
            !matches!(effects[0], Effect::GainMoney { n, .. } if n == wrong),
            "mutant: face-1 gain is not 1400"
        );
    }
}

/// Shared iff body at a concrete seat (ppcost). `user` ∈ {0, 1}.
fn nfo_stay_iff_at(user: i32) {
    host::install_backend(nfo_at_end_dispatch);
    sparse_r_world(user);

    let condition = world::snapshot();
    invoke::unwrap_done(card_roselia::nfo::at_end_kani(user));
    let post = world::snapshot();
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);

    crate::kassert!(
        spec::nfo_stay_log_ok(effects, user),
        "C-R-NFO-02: exactly GiveStay{1}"
    );
    crate::kassert!(
        post.stay[user as usize] == condition.stay[user as usize] + 1,
        "C-R-NFO-02: +1 [停留]"
    );
}

/// C-R-NFO-02 iff at seat 0 (`n_players = 2`).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(16)]
pub fn nfo_stay_iff() {
    nfo_stay_iff_at(0);
}

/// Same iff at seat 1 (seat-symmetric 「自己」).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(16)]
pub fn nfo_stay_user1_iff() {
    nfo_stay_iff_at(1);
}

/// MUTANT companion for the stay layer.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(16)]
pub fn nfo_stay_mutant_is_detected() {
    let user = 0i32;
    host::install_backend(nfo_at_end_dispatch);
    sparse_r_world(user);
    invoke::unwrap_done(card_roselia::nfo::at_end_kani(user));
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    let two = spec::nfo_stay_n_mutant();
    crate::kassert!(
        !matches!(effects.first(), Some(Effect::GiveStay { n, .. }) if *n == two),
        "mutant: stay is not 2 layers"
    );
}

// ===========================================================================
// C-R-学生会的检查-02 -- add one `R:[衍生] 觉悟` to the draw pile
// 「向抽牌堆中加入一张"觉悟"」
// Isolation: no owned deed with a house build cost, so the optional
// placement branch is not offered (the insert is unconditional).
// ===========================================================================

/// Shared iff body at a concrete seat (ppcost). `user` ∈ {0, 1}.
fn student_council_add_resolve_iff_at(user: i32) {
    host::install_backend(council_dispatch);
    sparse_r_world(user);
    // Isolation: no owned tiles (sparse world leaves `owner = -1`).
    world::with_world_mut(|w| w.deck_n = 0);

    let condition = world::snapshot();
    let pre_deck_n = world::with_world(|w| w.deck_n as i32);
    invoke::unwrap_done(card_roselia::council_check::counteract_kani(user));
    let post = world::snapshot();
    let post_deck_n = world::with_world(|w| w.deck_n as i32);

    kani::cover!(post_deck_n == 1, "one card in deck");
    crate::kassert!(
        spec::student_council_add_resolve_delta(pre_deck_n, post_deck_n),
        "C-R-学生会的检查-02: deck gains exactly one 觉悟"
    );
    let _ = condition;
    let _ = post;
    // No effect-log entry: `add_to_dest` is a silent pile write.
    let (logbuf, log_n) = log_slice();
    let _ = logbuf;
    crate::kassert!(
        log_n == 0,
        "C-R-学生会的检查-02: insert is not an effect-log row"
    );
}

/// C-R-学生会的检查-02 iff at seat 0 (`n_players = 2`).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn student_council_add_resolve_iff() {
    student_council_add_resolve_iff_at(0);
}

/// Same iff at seat 1 (seat-symmetric 「抽牌堆」).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn student_council_add_resolve_user1_iff() {
    student_council_add_resolve_iff_at(1);
}

/// MUTANT companion: the deck must not grow by 2.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn student_council_add_resolve_mutant_is_detected() {
    let user = 0i32;
    host::install_backend(council_dispatch);
    sparse_r_world(user);
    world::with_world_mut(|w| w.deck_n = 0);
    invoke::unwrap_done(card_roselia::council_check::counteract_kani(user));
    let post_deck_n = world::with_world(|w| w.deck_n as i32);
    crate::kassert!(post_deck_n != 2, "mutant: deck did not grow by 2");
}

// ===========================================================================
// C-R-Ringing Bloom-01 -- place on own field
// 「（1）将此卡放置于自身场上」
// Clauses 02/03 are the rent pipeline (PROTOCOL-LEVEL).
// ===========================================================================

/// Shared iff body at a concrete seat (ppcost). `user` ∈ {0, 1}.
fn ringing_bloom_place_iff_at(user: i32) {
    host::install_backend(ringing_bloom_dispatch);
    sparse_r_world(user);

    let _pre = world::snapshot();
    invoke::unwrap_done(card_roselia::ringing_bloom::play_kani(user));
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    let card = crate::world::card_slot_of("R:（燐子）Ringing Bloom");

    kani::cover!(log_n == 1, "place");
    crate::kassert!(
        spec::ringing_bloom_place_log_ok(effects, user, card),
        "C-R-Ringing Bloom-01: exactly PlaceCard on the user's field"
    );
}

/// C-R-Ringing Bloom-01 iff at seat 0 (`n_players = 2`).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn ringing_bloom_place_iff() {
    ringing_bloom_place_iff_at(0);
}

/// Same iff at seat 1 (seat-symmetric 「自身场上」).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn ringing_bloom_place_user1_iff() {
    ringing_bloom_place_iff_at(1);
}

/// MUTANT companion.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn ringing_bloom_place_mutant_is_detected() {
    let user = 0i32;
    host::install_backend(ringing_bloom_dispatch);
    sparse_r_world(user);
    invoke::unwrap_done(card_roselia::ringing_bloom::play_kani(user));
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    crate::kassert!(
        !spec::ringing_bloom_place_log_ok_mutant(effects, user),
        "mutant: not a two-PlaceCard body"
    );
}

// ===========================================================================
// C-R-蓝玫瑰的骄傲-01 — 20% of the owned Livehouse deed values
// 「（1）若你拥有的Livehouse格子多于或等于你拥有的其他格子，获得相当于这些
//   Livehouse格子地契价值20%的资金。」
//
// G15: the Kani host used to answer `buyable` as "unowned property", so every
// owned deed fell out of `livehouses()` and the clause was vacuous. The model
// now answers the production class table (`board::tile_in`): `buyable` =
// `price > 0`, `livehouse` = buyable ∧ group 6. `deed_setup` asserts the
// capability (IN-1/IN-2/IN-3) on every fixture, so a model regression fails
// loudly instead of silently proving a 0/0 world.
//
// Clause (2) is protocol-level under Kani (move plan), but the not-rich
// harnesses observe that it ran: narration 1, no gain, frame intact.
// ===========================================================================

/// Real group-6 **buyable** deeds, engine index (name, printed price):
/// 50 Live House Galaxy 1400 · 42 Space 1200 · 40 武道馆 3400 · 8 RiNG 1 1000.
const LIVE: [i32; 4] = [50, 42, 40, 8];
/// Non-group-6 owned "others": 2 天文馆 2600 · 3 水族馆 3200 · 4 主要街道
/// agent (price 0, an owned tile that is not buyable at all).
const OTHER: [i32; 3] = [2, 3, 4];

/// Every host op the unmodified body reaches; anything else is a loud
/// `outside_subset` FAIL. `tile_group` is `ctx::is_color`'s `cfg(kani)` twin
/// and `position_of_tile` is the inline board-index identity.
fn blue_rose_dispatch(op: Op, a: Args) -> i64 {
    match op {
        Op::player_pos => host::arm_player_pos(a),
        Op::tile_count => host::arm_tile_count(a),
        Op::tile_in => host::arm_tile_in(a),
        Op::tile_group => host::arm_tile_group(a),
        Op::tile_price => host::arm_tile_price(a),
        Op::tile_owner => host::arm_tile_owner(a),
        Op::tile_forward | Op::dist => host::arm_dist(a),
        Op::tile_named => host::arm_tile_named(a),
        Op::owned_count => host::arm_owned_count(a),
        Op::owned_at => host::arm_owned_at(a),
        Op::position_of_tile => a[0] as i64,
        Op::gain | Op::gain_typed | Op::gain_fixed => host::arm_gain(a),
        Op::log | Op::effect => host::arm_log(a),
        Op::set_kind | Op::set_settles => host::arm_protocol_stub(a),
        Op::set_teleport_to => host::arm_set_teleport_to(a),
        Op::run_planned_move => host::arm_card_move(a),
        other => host::outside_subset(other),
    }
}

/// `world.narration_n` (the non-frame log counter).
fn narration_n() -> usize {
    world::with_world(|w| w.narration_n)
}

/// The fixture's printed prices through the same `tile_price` host the body
/// uses.
fn prices_of(live: &[i32]) -> Vec<i32> {
    live.iter().map(|&t| card_sdk::ctx::tile_price(t)).collect()
}

/// G15 invariant over the installed world: every **owned** tile answers
/// `livehouse` iff it answers `buyable ∧ color:6`, in the body's own filter
/// order. Returns the owned Livehouse count.
fn assert_owned_livehouse(user: i32, live: &[i32], other: &[i32]) -> i32 {
    // Only the fixture tiles are owned (IN-3 asserts that), so walk the
    // fixture instead of rescanning all 60 tiles: the same IN-1 obligation on
    // the same set, one scan fewer per proof.
    let mut n = 0;
    for &t in live.iter().chain(other.iter()) {
        let buy = card_sdk::ctx::tile_in(-1, t, "buyable");
        let color = bandori_std::ctx::is_color(user, t, 6);
        let is_live = card_sdk::ctx::tile_in(user, t, "livehouse");
        crate::kassert!(
            is_live == (buy && color),
            "IN-1: livehouse == buyable ∧ color:6"
        );
        crate::kassert!(
            buy == (board::TILES[t as usize].price > 0),
            "IN-1: buyable == price > 0 (ownership-independent)"
        );
        if is_live {
            n += 1;
        }
    }
    n
}

/// Install the sparse 2-seat backend world, clear every tile, put `user`'s
/// owners on the concrete fixtures, set concrete money, then run IN-2/IN-3.
fn deed_setup(user: i32, live: &[i32], other: &[i32]) {
    debug_assert!(user == 0 || user == 1);
    crate::kassert!(
        live.len() + other.len() <= 8,
        "IN-3: fixture fits the 8-deed `owned_tiles` cap"
    );
    host::install_backend(blue_rose_dispatch);
    // `World::new()` (the `WORLD` initializer) plus the ownership fixture, not
    // `sparse_r_world`: the card reads no fan counter and the fixture overwrites
    // money concretely, so the symbolic fan / `key_set` props are pure symex
    // cost on this 3×60-tile walk.
    world::with_world_mut(|w| {
        w.trig_player = user;
        w.symbolic_answers = true;
        w.pos = [10, 20, 0, 0];
        let mut t = 0;
        while t < 60 {
            w.tiles[t].owner = -1;
            t += 1;
        }
        for &t in live {
            w.tiles[t as usize].owner = user;
        }
        for &t in other {
            w.tiles[t as usize].owner = user;
        }
        // Concrete so the gain can never saturate (payout <= 1200 here).
        w.money = [10_000; MAX_PLAYERS];
    });
    let mut owned = 0;
    let mut t = 0;
    while t < 60 {
        if world::with_world(|w| w.tiles[t].owner == user) {
            owned += 1;
        }
        t += 1;
    }
    crate::kassert!(
        owned == (live.len() + other.len()) as i32,
        "IN-3: the world owns exactly the fixture"
    );
    crate::kassert!(
        assert_owned_livehouse(user, live, other) == live.len() as i32,
        "IN-2: the fixture's Livehouses pass the card's own filter"
    );
}

/// Frame after clause (1): positions / fire / stay / hand / discard unchanged.
fn assert_rose_frame(condition: &world::Snapshot, post: &world::Snapshot) {
    crate::kassert!(world::arr4_eq(post.pos, condition.pos), "frame: pos");
    crate::kassert!(world::arr4_eq(post.charge, condition.charge), "frame: fire");
    crate::kassert!(world::arr4_eq(post.stay, condition.stay), "frame: stay");
    crate::kassert!(world::arr8b_eq(post.hand, condition.hand), "frame: hand");
    crate::kassert!(
        world::arr8b_eq(post.discard, condition.discard),
        "frame: discard"
    );
}

/// Shared clause-(1) iff at a concrete seat over a rich fixture.
fn blue_rose_payout_iff_at(user: i32, live: &[i32], other: &[i32]) {
    deed_setup(user, live, other);
    let condition = world::snapshot();
    let pre_pos = world::with_world(|w| w.pos);
    invoke::unwrap_done(card_roselia::blue_rose::play_kani(user));
    let post = world::snapshot();
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    let amount = spec::blue_rose_payout(&prices_of(live));

    // The fixture is concrete, so only the reachable half gets a cover; a
    // `cover!` that no path can satisfy would fail verification.
    if live.is_empty() {
        kani::cover!(log_n == 0, "zero payout (0/0 world)");
    } else {
        kani::cover!(log_n == 1, "one payout effect");
    }
    crate::kassert!(
        spec::blue_rose_rich(live.len() as i32, other.len() as i32),
        "C-R-蓝玫瑰的骄傲-01: the rich predicate holds"
    );
    if amount > 0 {
        crate::kassert!(
            spec::blue_rose_payout_log_ok(effects, user, amount),
            "C-R-蓝玫瑰的骄傲-01: exactly GainMoney 20% of the Livehouse prices"
        );
        crate::kassert!(
            spec::only_player_money_delta(&condition, &post, user, amount, 1),
            "C-R-蓝玫瑰的骄傲-01: only the user's money moves, by the payout"
        );
    } else {
        // `gain(0)` logs no effect: the 0/0 world asserts emptiness instead.
        crate::kassert!(effects.is_empty(), "zero payout logs no effect");
        for p in 0..MAX_PLAYERS {
            crate::kassert!(post.money[p] == condition.money[p], "0/0 frame: money");
        }
    }
    crate::kassert!(world::with_world(|w| w.pos) == pre_pos, "frame: pos (read)");
    assert_rose_frame(&condition, &post);
    crate::kassert!(narration_n() == 0, "clause (1) does not log a move");
    // A payout never rewrites ownership.
    for &t in live.iter().chain(other.iter()) {
        crate::kassert!(
            world::with_world(|w| w.tiles[t as usize].owner) == user,
            "frame: fixture owners unchanged"
        );
    }
}

/// Shared clause-(2) no-op: not rich ⇒ no gain, one teleport narration, frame.
fn blue_rose_not_rich_noop_at(user: i32, live: &[i32], other: &[i32]) {
    deed_setup(user, live, other);
    let condition = world::snapshot();
    invoke::unwrap_done(card_roselia::blue_rose::play_kani(user));
    let post = world::snapshot();
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);

    crate::kassert!(
        !spec::blue_rose_rich(live.len() as i32, other.len() as i32),
        "C-R-蓝玫瑰的骄傲-01: the rich predicate is false"
    );
    crate::kassert!(effects.is_empty(), "not rich: no gain effect");
    for p in 0..MAX_PLAYERS {
        crate::kassert!(post.money[p] == condition.money[p], "noop frame: money");
    }
    crate::kassert!(narration_n() == 1, "clause (2) is logged (it ran)");
    assert_rose_frame(&condition, &post);
    let _ = &logbuf;
}

/// B1 — equality boundary (1 live, 1 other): 1400 · 20% = 280.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(80)]
pub fn blue_rose_payout_equality_iff() {
    blue_rose_payout_iff_at(0, &LIVE[..1], &OTHER[..1]);
}

/// B1 at seat 1.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(80)]
pub fn blue_rose_payout_equality_user1_iff() {
    blue_rose_payout_iff_at(1, &LIVE[..1], &OTHER[..1]);
}

/// B2 — majority (2 live, 1 other): (1400+1200) · 20% = 520.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(80)]
pub fn blue_rose_payout_majority_iff() {
    blue_rose_payout_iff_at(0, &LIVE[..2], &OTHER[..1]);
}

/// B2 at seat 1.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(80)]
pub fn blue_rose_payout_majority_user1_iff() {
    blue_rose_payout_iff_at(1, &LIVE[..2], &OTHER[..1]);
}

/// B3 — the sum spans three deeds (3 live, 2 other): 6000 · 20% = 1200.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(80)]
pub fn blue_rose_payout_sum_iff() {
    blue_rose_payout_iff_at(0, &LIVE[..3], &OTHER[..2]);
}

/// B3 at seat 1.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(80)]
pub fn blue_rose_payout_sum_user1_iff() {
    blue_rose_payout_iff_at(1, &LIVE[..3], &OTHER[..2]);
}

/// B4 — no deeds at all (0, 0): the book's 0 ≥ 0 takes clause (1), pays 0,
/// and must not take the teleport.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(80)]
pub fn blue_rose_zero_deed_iff() {
    blue_rose_payout_iff_at(0, &[], &[]);
}

/// B4 at seat 1.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(80)]
pub fn blue_rose_zero_deed_user1_iff() {
    blue_rose_payout_iff_at(1, &[], &[]);
}

/// B5 — not rich, zero live (0 live, 2 other).
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(80)]
pub fn blue_rose_not_rich_noop() {
    blue_rose_not_rich_noop_at(0, &[], &OTHER[..2]);
}

/// B5 at seat 1.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(80)]
pub fn blue_rose_not_rich_user1_noop() {
    blue_rose_not_rich_noop_at(1, &[], &OTHER[..2]);
}

/// B6 — below the threshold (1 live, 2 other): strict majority fails.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(80)]
pub fn blue_rose_payout_below_threshold_noop() {
    blue_rose_not_rich_noop_at(0, &LIVE[..1], &OTHER[..2]);
}

/// B6 at seat 1.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(80)]
pub fn blue_rose_payout_below_threshold_user1_noop() {
    blue_rose_not_rich_noop_at(1, &LIVE[..1], &OTHER[..2]);
}

/// B7 — `payout_log_ok` exactness (pure): true only for exactly one
/// `GainMoney{p, n}`; false for n ± 1, for the other seat, and when an extra
/// `PayMoney` rides along.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(12)]
pub fn blue_rose_payout_log_ok_is_exact() {
    let n: i32 = kani::any();
    kani::assume(n > 0 && n <= 10_000);
    let good = [Effect::GainMoney { player: 0, n }];
    crate::kassert!(
        spec::blue_rose_payout_log_ok(&good, 0, n),
        "the exact one-effect log matches"
    );
    let low = [Effect::GainMoney {
        player: 0,
        n: n - 1,
    }];
    crate::kassert!(!spec::blue_rose_payout_log_ok(&low, 0, n), "n − 1 differs");
    let high = [Effect::GainMoney {
        player: 0,
        n: n + 1,
    }];
    crate::kassert!(!spec::blue_rose_payout_log_ok(&high, 0, n), "n + 1 differs");
    let seat = [Effect::GainMoney { player: 1, n }];
    crate::kassert!(
        !spec::blue_rose_payout_log_ok(&seat, 0, n),
        "the other seat differs"
    );
    let extra = [
        Effect::PayMoney { player: 0, n: 1 },
        Effect::GainMoney { player: 0, n },
    ];
    crate::kassert!(
        !spec::blue_rose_payout_log_ok(&extra, 0, n),
        "an extra effect differs"
    );
    kani::cover!(n == 280, "the equality-fitfixture payout");
}

/// X1 — the 25% mutant is detected: [50] pays 280 while the mutant says 350,
/// and the money delta is not 350.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(80)]
pub fn blue_rose_payout_mutant_is_detected() {
    let user = 0i32;
    blue_rose_payout_iff_at(user, &LIVE[..1], &OTHER[..1]);
    // Re-run the fixture to read the body's own answer against the mutant.
    deed_setup(user, &LIVE[..1], &OTHER[..1]);
    let condition = world::snapshot();
    invoke::unwrap_done(card_roselia::blue_rose::play_kani(user));
    let post = world::snapshot();
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    let mutant = spec::blue_rose_payout_mutant(&[1400]);
    kani::cover!(mutant == 350, "the mutant wants 25%");
    crate::kassert!(
        !spec::blue_rose_payout_log_ok(effects, user, mutant),
        "X1: the 25% amount does not match the logged gain"
    );
    crate::kassert!(
        post.money[user as usize] != condition.money[user as usize].saturating_add(mutant),
        "X1: the money delta is not 350"
    );
}

/// X2 — a strict `>` predicate is detected at the equality boundary: the body
/// logs the gain, the mutant predicate says no.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(80)]
pub fn blue_rose_rich_strict_mutant_is_detected() {
    let user = 0i32;
    deed_setup(user, &LIVE[..1], &OTHER[..1]);
    invoke::unwrap_done(card_roselia::blue_rose::play_kani(user));
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    crate::kassert!(
        !spec::blue_rose_rich_strict(1, 1),
        "strict mutant rejects equality"
    );
    crate::kassert!(
        spec::blue_rose_payout_log_ok(effects, user, spec::blue_rose_payout(&[1400])),
        "the body still logs the equality-boundary gain"
    );
}

/// X3 — asserting the 25% spec against the body must FAIL.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(80)]
#[kani::should_panic]
pub fn blue_rose_payout_mutant_350() {
    let user = 0i32;
    deed_setup(user, &LIVE[..1], &OTHER[..1]);
    invoke::unwrap_done(card_roselia::blue_rose::play_kani(user));
    let (logbuf, log_n) = log_slice();
    let effects = effects_of(&logbuf, log_n);
    crate::kassert!(
        spec::blue_rose_payout_log_ok(effects, user, 350),
        "mutant: the body pays 350 (25%)"
    );
}
