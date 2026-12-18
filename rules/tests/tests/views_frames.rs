//! The shared-base quote path (`tile_quotes_base` + `tile_quotes_viewer`) that
//! `views()` uses: one seat-independent pass per batch, one cheap overlay per
//! seat. The overlay must reproduce the single-call answer exactly.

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

use common::{characters, data, Table};

fn ten() -> Vec<String> {
    characters().into_iter().take(10).collect()
}

fn boards() -> Vec<usize> {
    (0..data().tiles.len())
        .filter(|&i| data().tiles[i].is_buyable())
        .collect()
}

/// Own / mortgage / build a spread of tiles: every third stays unowned, the
/// rest go round-robin, every fourth is mortgaged and every fifth built.
fn arrange(t: &mut Table) {
    let n = t.n;
    for (k, &tile) in boards().iter().enumerate() {
        if k % 3 == 2 {
            continue;
        }
        let w = t.m.world_mut();
        w.set_tile_owner(tile as i32, (k % n) as i32);
        if k % 4 == 0 {
            w.st.mortgaged[tile] = true;
        }
        if k % 5 == 0 {
            w.st.houses[tile] = 1;
        }
    }
}

#[test]
fn the_viewer_overlay_reproduces_the_single_call() {
    let chars = ten();
    let cs: Vec<&str> = chars.iter().map(String::as_str).collect();
    let mut t = Table::new(&cs);
    let base = t.m.tile_quotes_base();
    for member in 1..=t.n as i32 {
        assert_eq!(
            t.m.tile_quotes(member),
            t.m.tile_quotes_from(&base, member),
            "before any deed"
        );
    }
    arrange(&mut t);
    let base = t.m.tile_quotes_base();
    for member in 1..=t.n as i32 {
        assert_eq!(
            t.m.tile_quotes(member),
            t.m.tile_quotes_from(&base, member),
            "member {member}"
        );
    }
}

#[test]
fn an_unknown_member_keeps_the_seat_independent_reading() {
    let chars = ten();
    let cs: Vec<&str> = chars.iter().map(String::as_str).collect();
    let mut t = Table::new(&cs);
    arrange(&mut t);
    let base = t.m.tile_quotes_base();
    assert_eq!(t.m.tile_quotes(-1), base);
    assert_eq!(t.m.tile_quotes_from(&base, -1), base);
}

#[test]
fn bench_frame_work() {
    let chars = ten();
    let cs: Vec<&str> = chars.iter().map(String::as_str).collect();
    let t = Table::new(&cs);
    let m = &t.m;
    let n = 10;
    for who in 1..=n {
        let _ = m.view_extras_typed(who);
    }
    let t0 = std::time::Instant::now();
    let base = m.tile_quotes_base();
    let base_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let t0 = std::time::Instant::now();
    for who in 1..=n {
        let _ = m.tile_quotes_from(&base, who);
    }
    let new_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let t0 = std::time::Instant::now();
    for who in 1..=n {
        let _ = m.tile_quotes(who);
    }
    let old_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("quotes: base={base_ms:.2}ms old(10 seats)={old_ms:.2}ms new(base+10)={new_ms:.2}ms");
}

#[test]
fn duplicate_copies_do_not_change_a_quote() {
    let chars = ten();
    let cs: Vec<&str> = chars.iter().map(String::as_str).collect();
    let mut t = Table::new(&cs);
    arrange(&mut t);
    // Every seat here holds 星之鼓动 twice; the quote collapses the copies for
    // the stages a repeat cannot stack, so a forced full walk must agree.
    let t0 = std::time::Instant::now();
    let deduped: Vec<_> = (1..=10).map(|m| t.m.tile_quotes(m)).collect();
    let deduped_ms = t0.elapsed();
    std::env::set_var("QUOTE_FULL", "1");
    let t0 = std::time::Instant::now();
    let full: Vec<_> = (1..=10).map(|m| t.m.tile_quotes(m)).collect();
    let full_ms = t0.elapsed();
    std::env::remove_var("QUOTE_FULL");
    assert_eq!(full, deduped);
    println!("full={full_ms:?} deduped={deduped_ms:?}");
}
