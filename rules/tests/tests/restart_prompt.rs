//! A pending prompt survives save → restore (server restart): same id, still answerable.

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
use game_core::engine::Match;
use game_core::net::NetMessage;

#[test]
fn buy_prompt_answerable_after_restore() {
    let mut t = Table::vanilla(2);
    let land = tile("购物中心");
    t.set_money(0, 10_000);
    t.begin_turn(0);
    t.set_pos(0, (land + 59) % 60);
    t.dice(&[1]);
    t.roll(0).unwrap();
    let p = t.expect_prompt();
    let json = t.m.save();
    let mut m2 = Match::restore(data(), rules(), &json).unwrap();
    assert_eq!(m2.state().prompt.id, p.id);
    for _ in 0..50 {
        m2.tick(0.1);
    }
    assert_eq!(m2.state().prompt.id, p.id, "tick changed prompt");
    let r = m2.act(
        1,
        &NetMessage {
            prompt: p.id,
            value: 0,
            ..NetMessage::act("answer")
        },
    );
    assert!(r.is_ok(), "{:?}", r.err().map(|e| e.key().to_string()));
}
