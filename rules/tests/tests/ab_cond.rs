//! COND-01: a condition on a later entry of one hook window must see the
//! state write an earlier entry's body just made.
//!
//! The probe `TEST:condLiveProbe` has two `rollPlan` entries: the first sets
//! `slot('cond.live')`, the second is gated on it and logs. Before the fix the
//! condition was admitted against the pre-window world snapshot, so the second
//! entry never ran; the body's own `state::get` would have seen the write.

#![allow(
    unused_variables,
    unused_imports,
    unused_must_use,
    unused_parens,
    non_snake_case,
    clippy::duplicated_attributes
)]
#![allow(
    clippy::needless_range_loop,
    clippy::if_same_then_else,
    clippy::collapsible_if,
    clippy::nonminimal_bool,
    clippy::identity_op,
    clippy::unnecessary_cast,
    clippy::redundant_closure_for_method_calls,
    clippy::or_fun_call
)]
#![allow(dead_code)]

mod common;
use common::*;

fn drain(t: &mut Table) {
    for _ in 0..40 {
        if t.prompt().is_none() {
            return;
        }
        t.decline();
    }
    panic!("drain: prompts never stopped: {}", t.dump_prompt());
}

#[test]
fn a_slot_condition_sees_an_earlier_entry_write_in_the_same_window() {
    let space = tile("Space");
    let mut t = Table::vanilla(2);
    t.strip_skills();
    t.clean();
    t.place_raw(0, "TEST:condLiveProbe");
    t.set_pos(0, space - 1);
    t.begin_turn(0);
    t.dice(&[1]);
    t.roll(0).unwrap();
    drain(&mut t);
    // Passive plan filters are silent, so observe the two slot writes rather
    // than looking for body logs. The second body writes 2 only after its
    // condition sees the first body's 1.
    assert_eq!(
        t.state(0, "cond.live"),
        2,
        "the gated entry read the stale snapshot: {:?}",
        t.recent_keys(64)
    );
}
