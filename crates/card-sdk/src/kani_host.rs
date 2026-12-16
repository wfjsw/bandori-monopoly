//! Generic host-import dispatch for Kani verification (no game vocabulary).
//!
//! Under `cfg(kani)` the `extern "C-unwind"` `ruleset_*` imports cannot be
//! linked to host shims (Kani treats them as foreign C calls; see
//! kani#2423). Instead `super::sys` becomes ordinary Rust that funnels every
//! import through [`call`]. The verifier crate (`rules-kani`) installs a
//! backend with [`install`] at proof start.
//!
//! Keep this module generic: opcodes and arg shapes only.

#![allow(missing_docs)]

/// Opcodes, one per `ruleset_*` import (see `ctx/sys.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u16)]
pub enum Op {
    roll = 0,
    roll_direct = 1,
    log = 2,
    effect = 3,
    tile_count = 4,
    tile_named = 5,
    tile_owner = 6,
    player_pos = 7,
    tile_steps_ahead = 8,
    rent_of = 9,
    buy_price = 10,
    build_cost = 11,
    mortgage_value = 12,
    owned_count = 13,
    owned_at = 14,
    // v56: six kind/class ops -> tile_is / tile_attr / tile_in (15,19 free).
    tile_is = 16,
    tile_attr = 17,
    tile_in = 18,
    tile_group = 20,
    tile_price = 21,
    houses_of = 22,
    rent_houses_of = 23,
    set_houses = 24,
    add_house = 25,
    mortgaged_of = 26,
    set_mortgaged = 27,
    set_owner = 28,
    dist = 29,
    tile_forward = 30,
    neighbor = 31,
    players_on_count = 32,
    players_on_at = 33,
    player_count = 34,
    player_out = 35,
    others_count = 36,
    others_at = 37,
    money = 38,
    gain = 39,
    gain_typed = 40,
    pay = 41,
    pay_to = 42,
    pay_total = 43,
    pay_leg = 44,
    draw = 45,
    draw_event = 46,
    pay_rent = 47,
    offer_buy = 48,
    offer_force_buy = 49,
    offer_build = 50,
    add_to_dest = 51,
    // 52/53 freed (was add_to_deck / add_to_deck_at)
    take_card = 54,
    cards_in = 55,
    to_discard = 56,
    hand_count = 57,
    hand_size = 58,
    discard_count = 59,
    deck_count = 60,
    discard_size = 61,
    discard_from_hand = 62,
    shuffle_into_deck = 63,
    place_card_at = 64,
    set_dest = 65,
    set_transfer_to_dest = 66,
    send_to_dest = 67,
    transfer_to_dest = 68,
    rent_unit_mult = 69,
    add_rent_unit_bonus = 70,
    teleport_to = 71,
    unplace_card = 72,
    event_expire = 73,
    event_is_active = 74,
    event_deck_push = 75,
    event_banish = 76,
    self_tile = 77,
    set_self_tile = 78,
    self_face_down = 79,
    set_self_face_down = 80,
    self_immune = 81,
    set_self_immune = 82,
    is_placed = 83,
    self_prop = 84,
    set_self_prop = 85,
    tile_prop = 86,
    set_tile_prop = 87,
    prop_at = 88,
    set_prop_at = 89,
    counter_self = 90,
    add_counter_self = 91,
    set_counter_self = 92,
    counter_at = 93,
    add_counter_at = 94,
    card_counter = 95,
    add_card_counter = 96,
    place_mark = 97,
    count_marks_f = 98,
    bump_mark_f = 99,
    remove_marks_f = 100,
    mark_src_at = 101,
    mark_instance_at = 102,
    count_held = 103,
    add_held = 104,
    count_held_name = 105,
    set_held_name = 106,
    move_units = 107,
    self_uid = 108,
    send = 109,
    msg_sender_uid = 110,
    msg_sender_seat = 111,
    msg_name = 112,
    msg_arg0 = 113,
    msg_arg1 = 114,
    msg_arg2 = 115,
    msg_tile = 116,
    msg_seat = 117,
    msg_text = 118,
    msg_reply = 119,
    state_get = 120,
    state_set = 121,
    state_add = 122,
    // 123/124/125 retired (slot/set_slot/inc_slot sugar; use state_get/state_set/state_add).
    group_pool = 126,
    add_group_pool = 127,
    group_skill = 128,
    persona_skill = 129,
    group_skills = 130,
    add_group_skill = 131,
    /// Model alias of [`Self::invoke_entry`] with `entry::PRESS`: the host
    /// import `ruleset_invoke_skill` still exists (`HostOps`), and this is the
    /// op id it keeps.
    invoke_skill = 132,
    raise_bought = 133,
    raise = 134,
    // 135/136 retired (charge / charge_max named readers; use state_get).
    gain_marker = 137,
    /// HostOps bridge only (the guest `apply_abnormal` import is gone -- rules
    /// compose `gate` + `state::*` + `raise_after`). The C export
    /// `ruleset_apply_abnormal` still routes here for native-rules.
    apply_abnormal = 138,
    // 139 retired (second abnormal-kind grant).
    // 140 was the third abnormal-kind grant.
    give_extra_turn = 141,
    can_pay = 142,
    cant_move = 143,
    spend_marker = 144,
    // 145/146/147 retired (status-layer readers; use state_get).
    turn_player = 148,
    round_no = 149,
    turn_key = 150,
    persona_is = 151,
    in_group = 152,
    opt_int = 153,
    opt_str = 154,
    opt_tile = 155,
    opt_price = 156,
    opt_ai = 157,
    ask = 158,
    trig_kind = 159,
    trig_player = 160,
    trig_target = 161,
    trig_tile = 162,
    trig_value = 163,
    trig_name = 164,
    trig_step = 165,
    trig_by_card = 166,
    trig_pay_is_rent = 167,
    trig_move_kind = 168,
    trig_move_settles = 169,
    trig_move_tag = 170,
    trig_move_main = 171,
    trig_move_dir = 172,
    trig_move_remaining = 173,
    trig_move_from = 174,
    trig_move_total = 175,
    trig_cards = 176,
    trig_move_roll = 177,
    trig_roll_source = 178,
    trig_buy_kind = 179,
    trig_seller = 180,
    trig_price = 181,
    trig_set_price = 182,
    trig_deal_owner = 183,
    trig_set_deal_owner = 184,
    trig_deal_houses = 185,
    trig_set_deal_houses = 186,
    trig_deal_mortgaged = 187,
    trig_set_deal_mortgaged = 188,
    trig_set_reason = 189,
    trig_set_move_roll = 190,
    trig_set_pay_amount = 191,
    trig_set_pay_target = 192,
    trig_set_cancelled = 193,
    trig_set_negate_effect = 194,
    trig_set_spare = 195,
    trig_cancelled = 196,
    trig_seq = 197,
    trig_answers = 198,
    trig_effect_count = 199,
    trig_effect_kind = 200,
    trig_effect_target = 201,
    trig_effect_from = 202,
    trig_effect_tile = 203,
    trig_effect_value = 204,
    declare_effect = 205,
    trig_card_is = 206,
    play_card = 207,
    run_planned_move = 208,
    /// Retired (v98): folded into `query_guard` via `entry::PRESS`.
    /// Never reuse this id.
    card_replayable = 209,
    set_roller = 210,
    set_steps = 211,
    set_reverse = 212,
    set_signed = 213,
    set_stop_at = 214,
    set_parity = 215,
    set_settles = 216,
    set_settle_tile = 217,
    set_pay_factor = 218,
    set_rent_factor = 219,
    set_no_buy = 220,
    set_no_build = 221,
    set_build_anywhere = 222,
    set_kind = 223,
    set_teleport_to = 224,
    set_start = 225,
    set_base_dice = 226,
    add_base_dice = 227,
    add_extra_dice = 228,
    move_stopped = 229,
    set_min_roll = 230,
    set_extra_steps = 231,
    set_more_steps = 232,
    set_tag = 233,
    set_settle_as_agent = 234,
    plan_add_follower = 235,
    move_stop_at = 236,
    move_parity = 237,
    move_settles = 238,
    move_steps = 239,
    move_remaining = 240,
    move_total = 241,
    move_dir = 242,
    abnormal_count = 243,
    target = 244,
    targeted_count = 245,
    gains_this_turn = 246,
    placed_tile = 247,
    play_doubled = 248,
    set_play_doubled = 249,
    schedule_turn_end = 250,
    set_no_money_loss = 251,
    set_fixed_roll = 252,
    fixed_roll = 253,
    set_next_steps = 254,
    turn_main_steps = 255,
    // 256 retired (named marker-cap move; use add_marker_max).
    card_build = 257,
    set_can_build = 258,
    clear_dice = 259,
    can_build_on = 260,
    card_buy = 261,
    buy_quotes = 262,
    ai_agent_choice = 263,
    buy = 264,
    acquire = 265,
    agent_offer = 266,
    card_immune = 268,
    card_mortgage = 269,
    card_text_mentions = 270,
    gain_fixed = 271,
    // is_agent = 272 (removed v56)
    paid_in_settle = 273,
    place_card_on = 274,
    play_from_hand = 275,
    set_build_discount = 276,
    set_card_immune = 277,
    set_card_tile = 278,
    set_extreme = 279,
    turn_rolls = 280,
    turn_snapshot = 281,
    turn_start_pos = 282,
    // is_color = 283 (removed v56)
    unplace_card_named = 284,
    held_names = 285,
    designations = 286,
    cancel_designation = 287,
    designation_cancelled = 288,
    gate = 289,
    settle_tile_at = 290,
    card_offer_build = 291,
    // do_move_roll (was 292) is gone: `ctx::do_move_roll` is
    // `roll_direct(..., RollPurpose::Move)` (v102).
    // is_live_house_for = 293 (removed v56)
    placed_cards = 294,
    field_instances = 295,
    unplace_at = 296,
    tile_of = 297,
    set_tile_at = 298,
    is_face_down_at = 299,
    set_face_down_at = 300,
    is_immune_at = 301,
    set_immune_at = 302,
    set_build_cost_pct = 303,
    set_card_face_down = 304,
    card_face_down = 305,
    // v55 flash family -- once-per-flash identity lives host-side.
    flash = 306,
    no_flash = 307,
    flash_card = 308,
    flash_card_keyed = 309,
    flash_tile = 310,
    // 真奈 join (CH-05) -- declaration-scoped self-redirect.
    join_redirect_target = 311,
    set_join_used = 312,
    // Raw money adjustment (v57 closeout) -- no payment pipeline.
    adjust_money = 313,
    // Static card property read (v62) -- `CardRules::card_prop` guest face.
    card_prop = 314,
    // v72: write the persona **name** `persona_is` matches (character swap).
    set_persona = 315,
    commit_mortgage = 316,
    commit_redeem = 317,
    set_tag_id = 318,
    recorded_roll = 319,
    pay_buy = 320,
    pay_build = 321,
    assign_deed = 322,
    // v73: paired-mark placement (one unit bound to two tiles).
    place_mark_pair = 323,
    mark_partner = 324,
    trig_settle_redirect = 325,
    // A rent-shaped 「收费」 at milli_scale of the tile's ordinary-settle rent.
    charge_rent = 326,
    end_turn_now = 327,
    teleport_as = 328,
    log_as = 329,
    // v88: generic marker cap + move-latch verbs.
    add_marker_max = 330,
    skip_main_move = 331,
    clear_move_skip = 332,
    // v89: state flag word + post-commit raise with opaque wire name.
    // 333 retired (state_set_flags; use state_set field FLAGS).
    raise_after = 334,
    // v97: multi-select choice -- how many of the pushed options the ask wants.
    opt_count = 335,
    // v98: named-entry applicability + the activation arg buffer.
    query_guard = 336,
    declared_arg = 337,
    // v99: live ceiling on a held-token row (`Counter.max`), `max < 0` leaves
    // the stored one alone. Fire's 「上限M」 reads back through this.
    held_max = 338,
    // v100: mark refs -- resolve / drop one row by its stable uid.
    mark_tile = 339,
    remove_mark = 340,
    // v105: raise identity, resolution frame and per-instance counter cap.
    trig_uid = 341,
    trig_instance = 342,
    body_enter = 343,
    body_leave = 344,
    counter_max_at = 345,
    set_counter_max_at = 346,
    // v111 (G05): the card a stand-in's instance runs, and the per-move offer
    // claim (`G05-placed-card-press` §5, §6.2).
    effective_card_at = 347,
    set_effective_card_at = 348,
    plan_claimed = 349,
    /// The write half of the pair. G05 names 349 for the reader only; the
    /// claim takes the next free slot, and G08 shifts its band to 351.
    plan_claim = 350,
    // v107 (G02): payment commands, pay-window kind/shape writes, scoped
    // factors and the settle / quote readers (`G02-pay-pipeline` §5.9).
    pay_command = 369,
    trig_set_pay_kind = 370,
    trig_set_pay_shape = 371,
    multiply_pay_factor = 372,
    pay_factor = 373,
    settle_tile = 374,
    settle_outcome = 375,
    paid_in_settle_by = 376,
    rent_quote = 377,
    // v111 (G04): command-scoped plans, walk control and board geometry
    // (`G04-move-plan` §3.3).
    set_forced = 378,
    set_main_override = 379,
    void_walk = 380,
    clear_steps = 381,
    add_extra_steps = 382,
    move_planned_teleport = 383,
    move_pay_factor = 384,
    move_rent_factor = 385,
    move_effective_steps = 386,
    move_forced = 387,
    trig_move_rolled = 388,
    trig_move_effective_steps = 389,
    nearest_tile_on_axis = 390,
    farthest_tile_on_axis = 391,
    // v109: roll transactions (design G03).
    roll_recast = 398,
    roll_move = 399,
    roll_pick = 400,
    roll_current = 401,
    roll_face = 402,
    roll_unused_face = 403,
    roll_rerolled = 404,
    rolls_by_player = 405,
    trigger_roll = 406,
    // The settle answers (both halves of 「是否触发结算」).
    set_move_settle_answer = 407,
    move_settle_answer = 408,
    set_turn_end_settle_answer = 409,
    turn_end_settle_answer = 410,
    // v112 (G06): join window, pending-answer readers, counter history.
    join_opener = 411,
    join_seats = 412,
    join_shield = 413,
    join_open = 414,
    join_opened = 415,
    join_joiner_count = 416,
    join_joiner = 417,
    join_joiner_shielded = 418,
    join_designation = 419,
    trigger_pending_negation = 420,
    trigger_extreme_armed = 421,
    trigger_subject_card = 422,
    trigger_link_copied = 423,
    trigger_chain_depth = 424,
    trigger_answered_kind = 425,
    countered_by_this_turn = 426,
    // v111 (G05/G13 invocation surface). 431-440 is this group's README band.
    invoke_entry = 431,
    invoke_frame = 432,
    // v113 (G07 designation/nearest surface). 441-450 is this group's band.
    nearest = 441,
    nearest_with_prop = 442,
    // v114 (G12 status / blocked-ness / immunity surface). Tail of G07's band.
    trigger_activation_ordinal = 443,
    trigger_abnormal_blocked = 444,
    trigger_move_abnormal = 445,
    cant_move_code_for_activation = 446,
    is_immune_from_at = 447,
    set_self_immune_except_owner = 448,
    dice_immune = 449,
    set_dice_immune = 450,
    // v116 (G11 inspection/reveal surface). 451-454 is this group's band.
    inspection_begin = 451,
    inspection_end = 452,
    reveal_pile = 453,
    reveal_card = 454,
    // v117 (G09 tile/build/path surface). 455-466 is this group's band.
    trig_position = 455,
    position_of_tile = 456,
    tile_at = 457,
    tile_extra_count = 458,
    self_position = 459,
    build_price = 460,
    build_cost_percent = 461,
    build_discount = 462,
    tile_buildable = 463,
    card_build_as = 464,
    trig_move_path_length = 465,
    trig_move_path = 466,
    // v118 (G08): the zone family (467-485 of the README band).
    zone_of = 467,
    attachment_host = 468,
    attached_cards = 469,
    created_cards = 470,
    earliest_owned_tile = 471,
    instance_owner = 472,
    attach_card = 473,
    detach_card = 474,
    set_instance_owner = 475,
    set_created_by_at = 476,
    set_ineffective_at = 477,
    is_ineffective_at = 478,
    rehome_card = 479,
    play_hand_card = 480,
    set_dest_unwatched = 481,
    // The trigger readers lose their own ids to the fifteen imports; they take
    // the ids after them.
    trigger_zone = 482,
    trig_play_outcome = 483,
    trig_out_cause = 484,
    is_own_placement = 485,
    // v119 (G10 outcome/cause/world surface). G08's zone family ends at 485;
    // this group takes 486-494.
    trig_by_card_instance = 486,
    trig_settle_facts = 487,
    trig_settle_paid_value = 488,
    trig_redirected_from = 489,
    draw_event_as = 490,
    event_defer = 491,
    world_snapshot = 492,
    world_restore = 493,
    world_snapshot_drop = 494,
    // v121 (ABI-08): one-shot "discard the next drawn card".
    discard_next_fx = 495,
    // v122 (ABI-09): ordinary auction, cosmetic skin list.
    auction = 496,
    persona_skins = 497,
    // v123: the character-card pile read.
    persona = 498,
    // STA-02: the [不可阻挡] `abnormalChoice` yes answer.
    trig_set_abnormal_allowed = 499,
    // AB payment pipeline: ABI-11 lost-this-turn, NFO-CANCEL-01 split-ran,
    // ABI-12 the tri-state tile prop.
    lost_this_turn = 500,
    trigger_pay_split_ran = 501,
    tile_prop_state = 502,
    /// [`Self::add_group_pool`] tagged as a reshuffle-time add (the
    /// 「只有洗牌时可以…添加奇迹水晶」 carve-out).
    add_group_pool_shuffled = 503,
    /// Card tags of the trigger cards ([主] / [手] / …).
    trig_card_tags = 504,
    /// Add a co-holder to a tile's deed (「视为同时拥有」).
    add_co_owner = 505,
    is_co_owner = 506,
    owns_tile = 507,
    /// Is this player's own stake of the tile mortgaged?
    mortgaged_for = 508,
    // v124 (W3-KAORU-02): the plan's direction die (own recorded face).
    set_direction_dice = 509,
    direction_roll = 510,
    // v124 (EVENT-04): manifest metadata reads (derived flag, event roster).
    card_derived = 511,
    event_card_ids = 512,
    // C-Q68: 「起始地点」 -- the pre-abnormal position.
    abnormal_origin = 513,
    // v126: selective state/prop bulk read.
    prefetch = 514,
}

/// Six i32 wire slots, matching the ABI's arg convention.
pub type Args = [i32; 6];

/// Host backend: one entry point, six i32 slots in, i64 out.
pub type Backend = fn(Op, Args) -> i64;

static mut BACKEND: Option<Backend> = None;

/// Install the symbolic host. Call once at the top of every proof.
pub fn install(f: Backend) {
    unsafe {
        BACKEND = Some(f);
    }
}

/// Dispatch one import to the installed backend.
pub fn call(op: Op, a: Args) -> i64 {
    let f = unsafe { BACKEND };
    let f = f.expect("rules-kani host backend not installed");
    f(op, a)
}

/// `call` truncated to i32 (most imports).
pub fn call_i32(op: Op, a: Args) -> i32 {
    call(op, a) as i32
}

/// `call` as unit.
pub fn call_unit(op: Op, a: Args) {
    let _ = call(op, a);
}
