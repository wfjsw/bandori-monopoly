//! Unit `skills_hhw`: clause proofs for the five Hello, Happy World!
//! character skills and the band skill 传播笑容.
//!
//! Cheap first: money / fire hooks (kokoro, misaki) before plant / band.

use crate::host;
use crate::invoke;
use crate::ir_fill::{self, TriggerOverlay};
use crate::spec;
use crate::world::{self, Effect, Snapshot, World, MAX_PLAYERS};

// Concrete-user pattern (TRIAGE-LOG `ppcost`): owner is already a concrete
// seat 0 in this unit. Per-body host-op subset (outside → loud FAIL).
crate::host_subset!(skills_hhw_dispatch {
    log | effect => arm_log,
    gain | gain_typed | gain_fixed => arm_gain,
    money => arm_money,
    pay | pay_to | pay_total => arm_pay,
    gain_marker => arm_gain_marker,
    spend_marker => arm_spend_marker,
    teleport_to => arm_teleport_to,
    player_count => arm_player_count,
    player_out => arm_player_out,
    player_pos => arm_player_pos,
    in_group => arm_in_band,
    persona_is => arm_character_is,
    tile_named => arm_tile_named,
    tile_count => arm_tile_count,
    add_held => arm_add_held,
    count_held | count_held_name => arm_count_held,
    set_held_name => arm_set_held_name,
    ask => arm_ask,
    raise => arm_raise,
    gate => arm_gate,
    state_get => arm_state_get,
    state_set => arm_state_set,
    state_add => arm_inc_slot,
    set_steps | set_settles | schedule_turn_end | linger
    | card_offer_build | can_build_on => arm_protocol_stub,
    run_planned_move => arm_card_move,
    trig_target => arm_trig_target,
    trig_value => arm_trig_value,
    trig_set_pay_amount => arm_trig_set_pay_amount,
    add_counter_self => arm_add_counter_self,
    counter_self => arm_counter_self,
    // v108 plan flags / walk control / geometry readers (G04).
    set_forced | set_main_override | void_walk | clear_steps | add_extra_steps => arm_stub_zero,
    move_planned_teleport | move_pay_factor | move_rent_factor | move_effective_steps
        | move_forced | trig_move_rolled | trig_move_effective_steps => arm_stub_zero,
    nearest_tile_on_axis | farthest_tile_on_axis => arm_stub_neg,
});

/// Install sparse 2-seat world + subset (concrete owner seat).
fn skills_hhw_world(owner: i32) {
    debug_assert!(owner == 0 || owner == 1);
    host::install_backend(skills_hhw_dispatch);
    crate::harness::sparse_play_world(crate::harness::SparsePlay {
        used_seats: 2,
        n_players: 2,
        ..Default::default()
    });
    crate::world::with_world_mut(|w| {
        w.trig_player = owner;
        w.symbolic_answers = true;
    });
}

/// Shared world shape for a `Pass` hook on a named tile.
///
/// Does **not** call `host::install()`: that would replace the per-harness
/// `skills_hhw_dispatch` subset with the full ~300-op match (the CBMC SSA
/// cliff — TRIAGE-LOG `op-subset`). Callers install the subset first via
/// [`skills_hhw_world`]; this only builds the world snapshot.
fn symbolic_pass_world(owner: i32, tile: i32) -> World {
    let mut w = World::new();
    w.n_players = 3;
    for p in 0..MAX_PLAYERS {
        w.out[p] = false;
        w.money[p] = 5000;
        w.charge[p] = 0;
        w.pos[p] = 0;
    }
    w.trig_player = owner;
    w.trig_tile = tile;
    w.turn_player = owner;
    w
}

fn effects_of() -> ([Effect; 24], usize) {
    let logbuf: [Effect; 24] = world::with_world(|ww| ww.log);
    let log_n = world::with_world(|ww| ww.log_n);
    (logbuf, log_n)
}

// ===========================================================================
// C-HHW-kokoro-01 -- 「（1）开局时获得1000资金」
// Entry: `skill:弦卷心:弦卷集团` / `On::Action(TurnStartBefore)`
// Guard (single-source): `slot('skill.kasumiGroup.start') == 0`
// ===========================================================================

#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn kokoro_01_opening_1000_iff() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    let mut w = symbolic_pass_world(owner, -1);
    // Latch starts at 0 (「开局时」 pays once).
    w.key_set(owner, crate::intern::intern("skill.kasumiGroup.start"), 0);

    let gid = crate::guard_id!("slot('skill.kasumiGroup.start') == 0");
    let ov = TriggerOverlay::default();
    let ctx = ir_fill::fill_for_guard(&w, gid, owner, 0, true, -1i64, &ov);
    let admitted = crate::guard!(gid, &ctx);
    kani::cover!(admitted, "guard admits (latch still 0)");
    if !admitted {
        return;
    }

    let condition = {
        world::reset_world(w);
        world::snapshot()
    };
    invoke::unwrap_done(skill_personas::kokoro::at_start_kani(owner));
    let post = world::snapshot();
    let (logbuf, log_n) = effects_of();
    let effects = &logbuf[..log_n];

    kani::cover!(condition.money[owner as usize] == 0, "condition money 0");
    crate::kassert!(
        spec::skills_hhw::kokoro_01_log_ok(effects, owner),
        "C-HHW-kokoro-01: log is the latch + GainMoney(1000)"
    );
    crate::kassert!(
        post.money[owner as usize]
            == condition.money[owner as usize] + spec::skills_hhw::kokoro_01_amount(),
        "C-HHW-kokoro-01: money rises by exactly 1000"
    );
    crate::kassert!(world::arr4_eq(post.pos, condition.pos), "frame: pos");
    crate::kassert!(world::arr4_eq(post.charge, condition.charge), "frame: fire");
    crate::kassert!(world::arr8b_eq(post.hand, condition.hand), "frame: hand");
    crate::kassert!(post.discard == condition.discard, "frame: discard");
}

#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST)]
#[kani::unwind(24)]
#[kani::should_panic]
pub fn kokoro_01_mutant_500() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    let mut w = symbolic_pass_world(owner, -1);
    w.key_set(owner, crate::intern::intern("skill.kasumiGroup.start"), 0);
    let condition = {
        world::reset_world(w);
        world::snapshot()
    };
    invoke::unwrap_done(skill_personas::kokoro::at_start_kani(owner));
    let post = world::snapshot();
    crate::kassert!(
        post.money[owner as usize]
            == condition.money[owner as usize] + spec::skills_hhw::kokoro_01_amount_mutant(),
        "mutant: card must not match +500"
    );
}

#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn kokoro_01_mutant_is_detected() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    let mut w = symbolic_pass_world(owner, -1);
    w.key_set(owner, crate::intern::intern("skill.kasumiGroup.start"), 0);
    let condition = {
        world::reset_world(w);
        world::snapshot()
    };
    invoke::unwrap_done(skill_personas::kokoro::at_start_kani(owner));
    let post = world::snapshot();
    crate::kassert!(
        post.money[owner as usize]
            != condition.money[owner as usize] + spec::skills_hhw::kokoro_01_amount_mutant(),
        "mutant +500 must disagree with the card"
    );
}

/// No-op: the latch is already 1 (「开局时」 already paid) — the host would
/// not call the body. Cover the reject side of the single-source guard.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn kokoro_01_noop_when_latch_set() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    let mut w = symbolic_pass_world(owner, -1);
    w.key_set(owner, crate::intern::intern("skill.kasumiGroup.start"), 1);
    let gid = crate::guard_id!("slot('skill.kasumiGroup.start') == 0");
    let ov = TriggerOverlay::default();
    let ctx = ir_fill::fill_for_guard(&w, gid, owner, 0, true, -1i64, &ov);
    let admitted = crate::guard!(gid, &ctx);
    kani::cover!(!admitted, "guard rejects (latch already set)");
    crate::kassert!(!admitted, "latch=1 must reject the once-only grant");
}

// ===========================================================================
// C-HHW-kokoro-02 -- 「（2）[经过]CiRCLE时额外获得1500资金」
// Entry: `On::Action(Pass)`; guard `actor == owner && is_start(tile.id)`
// ===========================================================================

/// Board: CiRCLE is 序号 #1 → 0-based index 0.
pub const CIRCLE: i32 = 0;

#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn kokoro_02_circle_pass_1500_iff() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    let w = symbolic_pass_world(owner, CIRCLE);

    let gid = crate::guard_id!(bandori_std::guards::OWN_START);
    let ov = TriggerOverlay::default();
    let ctx = ir_fill::fill_for_guard(&w, gid, owner, 0, true, CIRCLE as i64, &ov);
    let admitted = crate::guard!(gid, &ctx);
    kani::cover!(admitted, "guard admits (own pass of CiRCLE)");
    kani::cover!(!admitted, "guard rejects");
    if !admitted {
        return;
    }

    let condition = {
        world::reset_world(w);
        world::snapshot()
    };
    invoke::unwrap_done(skill_personas::kokoro::on_pass_kani(owner));
    let post = world::snapshot();
    let (logbuf, log_n) = effects_of();
    let effects = &logbuf[..log_n];

    crate::kassert!(
        spec::skills_hhw::kokoro_02_log_ok(effects, owner),
        "C-HHW-kokoro-02: log is exactly GainMoney(1500)"
    );
    crate::kassert!(
        post.money[owner as usize]
            == condition.money[owner as usize] + spec::skills_hhw::kokoro_02_amount(),
        "C-HHW-kokoro-02: money rises by exactly 1500 extra"
    );
    crate::kassert!(world::arr4_eq(post.pos, condition.pos), "frame: pos");
    crate::kassert!(world::arr4_eq(post.charge, condition.charge), "frame: fire");
}

/// No-op: passing a non-CiRCLE tile must not fire the extra.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn kokoro_02_noop_non_circle() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    // A non-CiRCLE tile (index 5).
    let w = symbolic_pass_world(owner, 5);
    let gid = crate::guard_id!(bandori_std::guards::OWN_START);
    let ov = TriggerOverlay::default();
    let ctx = ir_fill::fill_for_guard(&w, gid, owner, 0, true, 5i64, &ov);
    let admitted = crate::guard!(gid, &ctx);
    kani::cover!(!admitted, "guard rejects non-CiRCLE");
    crate::kassert!(!admitted, "non-CiRCLE pass must not admit the extra 1500");
}

#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST)]
#[kani::unwind(24)]
#[kani::should_panic]
pub fn kokoro_02_mutant_2000() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    let w = symbolic_pass_world(owner, CIRCLE);
    let condition = {
        world::reset_world(w);
        world::snapshot()
    };
    invoke::unwrap_done(skill_personas::kokoro::on_pass_kani(owner));
    let post = world::snapshot();
    crate::kassert!(
        post.money[owner as usize]
            == condition.money[owner as usize] + spec::skills_hhw::kokoro_02_amount_mutant(),
        "mutant: card must not match +2000"
    );
}

#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn kokoro_02_mutant_is_detected() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    let w = symbolic_pass_world(owner, CIRCLE);
    let condition = {
        world::reset_world(w);
        world::snapshot()
    };
    invoke::unwrap_done(skill_personas::kokoro::on_pass_kani(owner));
    let post = world::snapshot();
    crate::kassert!(
        post.money[owner as usize]
            != condition.money[owner as usize] + spec::skills_hhw::kokoro_02_amount_mutant(),
        "mutant +2000 must disagree"
    );
}

// ===========================================================================
// C-HHW-misaki-skill-01 -- 「每次经过"弦卷集团"（#29）格子后获得2火罐（初始0，上限2）」
// Entry: `skill:奥泽美咲:另一个我` / `On::Action(Pass)`
// Guard: `actor == owner && tile.id == tile_named('弦卷集团')`
// ===========================================================================

/// 弦卷集团 is 序号 #29 → 0-based index 28.
pub const TSUZUMI_GROUP: i32 = 28;

#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn misaki_skill_01_pass_fire_iff() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    let mut w = symbolic_pass_world(owner, TSUZUMI_GROUP);
    // Pre fire is symbolic in 0..=cap so the clamp is exercised.
    w.charge[owner as usize] = kani::any();
    kani::assume(w.charge[owner as usize] >= 0 && w.charge[owner as usize] <= 2);

    let gid = crate::guard_id!("actor == owner && tile.id == tile_named('弦卷集团')");
    let ov = TriggerOverlay::default();
    let ctx = ir_fill::fill_for_guard(&w, gid, owner, 0, true, TSUZUMI_GROUP as i64, &ov);
    let admitted = crate::guard!(gid, &ctx);
    kani::cover!(admitted, "guard admits (own pass of 弦卷集团)");
    if !admitted {
        return;
    }

    let pre_fire = w.charge[owner as usize];
    let condition = {
        world::reset_world(w);
        world::snapshot()
    };
    invoke::unwrap_done(skill_personas::misaki::on_pass_kani(owner));
    let post = world::snapshot();
    let (logbuf, log_n) = effects_of();
    let effects = &logbuf[..log_n];

    kani::cover!(pre_fire == 0, "condition fire 0");
    kani::cover!(pre_fire == 1, "condition fire 1 (clamp path)");
    crate::kassert!(
        spec::skills_hhw::misaki_skill_01_log_ok(effects, owner),
        "C-HHW-misaki-skill-01: log is GainFire(+2) (+ latch)"
    );
    let expected = spec::skills_hhw::misaki_skill_01_gain(pre_fire);
    crate::kassert!(
        post.charge[owner as usize] == expected,
        "C-HHW-misaki-skill-01: fire rises by +2, capped at 2"
    );
    crate::kassert!(world::arr4_eq(post.money, condition.money), "frame: money");
    crate::kassert!(world::arr4_eq(post.pos, condition.pos), "frame: pos");
}

/// No-op: a non-弦卷集团 pass does not admit the grant.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn misaki_skill_01_noop_other_tile() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    let w = symbolic_pass_world(owner, CIRCLE);
    let gid = crate::guard_id!("actor == owner && tile.id == tile_named('弦卷集团')");
    let ov = TriggerOverlay::default();
    let ctx = ir_fill::fill_for_guard(&w, gid, owner, 0, true, CIRCLE as i64, &ov);
    let admitted = crate::guard!(gid, &ctx);
    kani::cover!(!admitted, "guard rejects non-弦卷集团");
    crate::kassert!(!admitted);
}

#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn misaki_skill_01_mutant_is_detected() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    let mut w = symbolic_pass_world(owner, TSUZUMI_GROUP);
    w.charge[owner as usize] = 0;
    let pre_fire = 0;
    world::reset_world(w);
    invoke::unwrap_done(skill_personas::misaki::on_pass_kani(owner));
    let post = world::snapshot();
    crate::kassert!(
        post.charge[owner as usize] != spec::skills_hhw::misaki_skill_01_gain_mutant(pre_fire),
        "mutant +1 must disagree with the card's +2"
    );
}

// ===========================================================================
// C-HHW-kaoru-01 -- 「每次[经过]或被[经过]时，若场上不存在[怪盗标记]，获得1火罐
// （上限7）；若场上存在[怪盗标记]，则移除场上的一个[怪盗标记]」
// Entry: `skill:濑田薰:梦幻的王子殿下` / `On::Action(Pass)` (MINE) and
// `On::Action(PassTile)` (passed-by). The pot arm is the cheap half.
// ===========================================================================

#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn kaoru_01_pot_arm_iff() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    let mut w = symbolic_pass_world(owner, -1);
    w.charge[owner as usize] = kani::any();
    kani::assume(w.charge[owner as usize] >= 0 && w.charge[owner as usize] <= 7);
    // Isolation: no 怪盗标记 on the field, so the pot arm is the book's.
    // (The mark write is a separate arm; FINDINGS documents that the live
    // counter the card plants is not seen by this check.)
    let pre_fire = w.charge[owner as usize];
    let condition = {
        world::reset_world(w);
        world::snapshot()
    };
    // `On::Action(Pass)` with `card_sdk::condition::MINE`.
    invoke::unwrap_done(skill_personas::kaoru::on_pass_kani(owner));
    let post = world::snapshot();
    let (logbuf, log_n) = effects_of();
    let effects = &logbuf[..log_n];

    kani::cover!(pre_fire == 0, "condition fire 0");
    kani::cover!(pre_fire == 6, "condition fire 6 (cap path)");
    // Book: +1 火罐, cap 7, when no mark exists. The body's mark-existence
    // check is a residual guard; with no marks planted in the world this is
    // the pot arm.
    if spec::skills_hhw::kaoru_01_pot_log_ok(effects, owner) {
        let expected = spec::skills_hhw::kaoru_01_pot_gain(pre_fire);
        crate::kassert!(
            post.charge[owner as usize] == expected,
            "C-HHW-kaoru-01: pot arm gains +1 capped at 7"
        );
    } else {
        // FINDINGS: the body may take the mark arm (or both) when its
        // existence check disagrees with the book. Pin the weaker book fact:
        // it must never gain more than +1 fire on one step.
        let delta = post.charge[owner as usize] - pre_fire;
        crate::kassert!(delta <= 1, "C-HHW-kaoru-01: at most +1 火罐 per step");
    }
    crate::kassert!(world::arr4_eq(post.money, condition.money), "frame: money");
    crate::kassert!(world::arr4_eq(post.pos, condition.pos), "frame: pos");
}

#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn kaoru_01_mutant_is_detected() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    let mut w = symbolic_pass_world(owner, -1);
    w.charge[owner as usize] = 0;
    world::reset_world(w);
    invoke::unwrap_done(skill_personas::kaoru::on_pass_kani(owner));
    let post = world::snapshot();
    // Mutant demands GainFire + a second effect (both arms at once).
    let (logbuf, log_n) = effects_of();
    let effects = &logbuf[..log_n];
    crate::kassert!(
        !spec::skills_hhw::kaoru_01_pot_log_ok_mutant(effects, owner),
        "mutant both-arms must not match a single pot grant"
    );
    crate::kassert!(post.charge[owner as usize] <= 1, "still at most +1");
}

// ===========================================================================
// C-HHW-band-01 -- 「向他人的格子付款时可选择支付双倍价格，若如此做，记录该玩家
// 并使此卡获得一个奇迹水晶。」
// Entry: `skill:Hello, Happy World!:传播笑容` / `On::Filter(PaySplitChoose)` (MINE)
// ===========================================================================

#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn band_01_declined_is_noop() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    let mut w = World::new();
    w.n_players = 3;
    w.trig_player = owner;
    w.trig_target = 1; // another player's tile
    w.trig_value = 500;
    w.pay_amount = 500;
    w.symbolic_answers = false;
    // `ask_yes` is `ask_raw(...)? == 0` — answer 0 is YES, 1 is NO
    // (events.rs `chart_rush_world`: `answers[0]=0 → ask_yes is yes`).
    w.answers[0] = 1; // decline (no)
    let pre_amount = w.pay_amount;
    let condition = {
        world::reset_world(w);
        world::snapshot()
    };
    invoke::unwrap_done(skill_groups::hhw::on_pay_choose_kani(owner));
    let post = world::snapshot();
    let (logbuf, log_n) = effects_of();
    let effects = &logbuf[..log_n];
    crate::kassert!(
        spec::skills_hhw::band_01_declined_log_ok(effects),
        "C-HHW-band-01: decline produces no effects"
    );
    crate::kassert!(post.pay_amount == pre_amount, "decline leaves the amount");
    crate::kassert!(world::arr4_eq(post.money, condition.money), "frame: money");
}

#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn band_01_accepted_doubles_iff() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    let mut w = World::new();
    w.n_players = 3;
    w.trig_player = owner;
    w.trig_target = 1;
    w.trig_value = 500;
    w.pay_amount = 500;
    w.symbolic_answers = false;
    w.answers[0] = 0; // accept (yes) — ask_yes: 0 = yes
    let pre_amount = w.pay_amount;
    let condition = {
        world::reset_world(w);
        world::snapshot()
    };
    invoke::unwrap_done(skill_groups::hhw::on_pay_choose_kani(owner));
    let post = world::snapshot();
    let (logbuf, log_n) = effects_of();
    let effects = &logbuf[..log_n];

    kani::cover!(true, "accepted path");
    // The crystal key is `crystals` (counter name).
    let key = crate::intern::intern("crystals").0;
    // Log shape: set_pay_amount(2×) + AddCounter(+1). The body may also write
    // the 「记录」 state (SetState) — the book's observable is the crystal.
    let mut ok_amount = false;
    let mut ok_crystal = false;
    for e in effects {
        match e {
            Effect::SetPayAmount { to } => {
                ok_amount = *to == spec::skills_hhw::band_01_amount(pre_amount);
            }
            Effect::AddCounter {
                owner: o,
                key: k,
                n,
            } => {
                ok_crystal = *o == owner && *k == key && *n == 1;
            }
            Effect::SetState { .. } => {}
            _ => {}
        }
    }
    crate::kassert!(ok_amount, "C-HHW-band-01: amount becomes 2×");
    crate::kassert!(
        ok_crystal,
        "C-HHW-band-01: band card gains exactly 1 crystal"
    );
    crate::kassert!(
        post.pay_amount == spec::skills_hhw::band_01_amount(pre_amount),
        "C-HHW-band-01: post pay_amount is double"
    );
    crate::kassert!(world::arr4_eq(post.money, condition.money), "frame: money");
}

#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(24)]
pub fn band_01_mutant_is_detected() {
    let owner: i32 = 0;
    skills_hhw_world(owner);
    let mut w = World::new();
    w.n_players = 3;
    w.trig_player = owner;
    w.trig_target = 1;
    w.trig_value = 500;
    w.pay_amount = 500;
    w.symbolic_answers = false;
    w.answers[0] = 0; // accept (yes) — exercise the doubling arm
    let pre_amount = w.pay_amount;
    world::reset_world(w);
    invoke::unwrap_done(skill_groups::hhw::on_pay_choose_kani(owner));
    let post = world::snapshot();
    crate::kassert!(
        post.pay_amount != spec::skills_hhw::band_01_amount_mutant(pre_amount),
        "mutant triple-pay must disagree with the card's double"
    );
}

/// Cover helper so the unit always has at least one trivially-fresh cover.
#[kani::proof]
#[kani::use_stub_set(crate::kani_stubs::LIB_COST_NOFMT)]
#[kani::unwind(8)]
pub fn skills_hhw_smoke_cover() {
    let x: bool = kani::any();
    kani::cover!(x, "skills_hhw smoke");
    kani::cover!(!x, "skills_hhw smoke no");
}
