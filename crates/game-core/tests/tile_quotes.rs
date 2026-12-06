//! `Match::tile_quotes` -- the board-caption figures.
//!
//! One quote per buyable tile, always from **the viewer's** seat: someone
//! else's land is the rent the viewer pays (`-`), while the viewer's own
//! tiles quote the next build stage on their turn and the income the tile
//! generates otherwise. A viewer with no seat gets the seat-independent
//! reading. See `purchase::tile_quotes`.

#![allow(clippy::field_reassign_with_default)]

use std::sync::Arc;

use game_core::data::GameData;
use game_core::engine::purchase::{self, BuyQuery, Quote};
use game_core::engine::rules::CardRules;
use game_core::engine::{Match, StubRules, World};
use game_core::net::RoomMember;
use game_core::scoring::ScoreWeights;
use game_core::state::{prop, FieldCard, MoneyFlow, TileQuote, TileQuoteKind};
use game_core::MatchMode;

mod common;
use common::data_arc as data;
use common::Pump;

fn members(n: i32) -> Vec<RoomMember> {
    (1..=n)
        .map(|i| RoomMember {
            id: i,
            player: format!("P{i}"),
            bot: true,
            ..Default::default()
        })
        .collect()
}

fn solo(seed: u64, rules: Arc<dyn CardRules>) -> Match {
    let mut m = Match::new(
        data(),
        rules,
        &members(3),
        seed,
        MatchMode::Solo,
        ScoreWeights::default(),
    );
    m.quick_start();
    // Bots are clients now (`docs/BOT-DRIVE.md`) and stay `ai = false`; these
    // fixtures only read quotes, so let the engine clear setup. An answering
    // routine restores its pre-prompt snapshot (bits off) -- re-arm each tick.
    for _ in 0..2_000 {
        for i in 1..=3 {
            m.set_machine_seat(i, true);
        }
        if m.state().prompt.id == 0 && !m.state().busy {
            break;
        }
        m.pump_tick(0.25);
    }
    for i in 1..=3 {
        m.set_machine_seat(i, true);
    }
    m
}

fn stub(seed: u64) -> Match {
    solo(seed, Arc::new(StubRules))
}

/// The seat `member` is sitting at. Setup shuffles seats, so never assume
/// member 1 is player 0.
fn seat(m: &Match, member: i32) -> i32 {
    let s = m.state().player_of(member);
    assert!(s >= 0, "member {member} has a seat");
    s
}

/// Some other seated member (not `member`).
fn other_member(m: &Match, member: i32) -> i32 {
    m.state()
        .players
        .iter()
        .map(|p| p.member)
        .find(|&id| id != member)
        .expect("another seat")
}

fn first_tile(f: impl Fn(&game_core::data::TileData) -> bool) -> usize {
    let d = data();
    d.tiles.iter().position(f).expect("tile exists")
}

/// A deed with a real build ladder (`rent.len() >= 2`).
fn prop_tile() -> usize {
    first_tile(|t| t.is_buyable() && t.rent.len() >= 2)
}

/// A deed with no upgrade ladder (`rent.len() < 2`).
fn flat_deed_tile() -> usize {
    first_tile(|t| t.is_buyable() && t.rent.len() < 2)
}

/// Put the turn on `seat` -- the viewer's own-tile quote follows it.
fn turn_to(m: &mut Match, seat: i32) {
    m.world_mut().st.turn = seat;
}

/// Tile `t`'s quote, or panic with the whole vector for debugging.
fn q(m: &Match, member: i32, t: usize) -> TileQuote {
    let qs = m.tile_quotes(member);
    qs.get(t)
        .and_then(|x| x.as_ref().copied())
        .unwrap_or_else(|| panic!("tile {t} has a quote: {:?}", qs))
}

#[test]
fn unowned_shows_the_buy_price() {
    let mut m = stub(1);
    let t = prop_tile();
    let tile = &data().tiles[t];
    let me = seat(&m, 1);
    turn_to(&mut m, me);
    let qq = q(&m, 1, t);
    assert_eq!(qq.kind, TileQuoteKind::Buy);
    assert_eq!(qq.flow, MoneyFlow::MayPay);
    assert_eq!(qq.value, tile.price, "land price, no houses standing");
    assert_eq!(qq.max, None);
}

#[test]
fn mine_with_a_next_building_shows_the_build_cost() {
    let mut m = stub(2);
    let t = prop_tile();
    let me = seat(&m, 1);
    turn_to(&mut m, me);
    m.world_mut().st.owners[t] = me;
    let house = data().tiles[t].house;
    let qq = q(&m, 1, t);
    assert_eq!(qq.kind, TileQuoteKind::Build);
    assert_eq!(qq.flow, MoneyFlow::MayPay);
    assert_eq!(qq.value, house);
}

#[test]
fn mine_at_the_build_cap_shows_own_rent() {
    let mut m = stub(3);
    let t = prop_tile();
    let tile = &data().tiles[t];
    let cap = tile.rent.len() - 1;
    let me = seat(&m, 1);
    turn_to(&mut m, me);
    m.world_mut().st.owners[t] = me;
    m.world_mut().st.houses[t] = cap as i32;
    let qq = q(&m, 1, t);
    assert_eq!(qq.kind, TileQuoteKind::OwnRent);
    assert_eq!(qq.flow, MoneyFlow::Receive);
    assert_eq!(qq.value, tile.rent[cap], "capped rent, collected");
    assert_eq!(qq.max, None);
}

#[test]
fn mine_on_a_flat_deed_shows_own_rent_because_it_cannot_upgrade() {
    let mut m = stub(4);
    let t = flat_deed_tile();
    let me = seat(&m, 1);
    turn_to(&mut m, me);
    m.world_mut().st.owners[t] = me;
    let qq = q(&m, 1, t);
    assert_eq!(qq.kind, TileQuoteKind::OwnRent);
    assert_eq!(qq.flow, MoneyFlow::Receive);
    // No upgrade ladder: the table rent is the (empty-table) base.
    let tile = &data().tiles[t];
    let rent = tile.rent.first().copied().unwrap_or(0);
    assert_eq!(qq.value, rent);
    assert_eq!(qq.max, None);
}

#[test]
fn others_tile_shows_the_rent_it_costs() {
    let mut m = stub(5);
    let t = prop_tile();
    let tile = &data().tiles[t];
    let me = seat(&m, 1);
    turn_to(&mut m, me);
    let other = seat(&m, other_member(&m, 1));
    m.world_mut().st.owners[t] = other;
    m.world_mut().st.houses[t] = 1;
    let qq = q(&m, 1, t);
    assert_eq!(qq.kind, TileQuoteKind::Rent);
    assert_eq!(qq.flow, MoneyFlow::MustPay, "rent leaves the viewer");
    assert_eq!(qq.value, tile.rent[1]);
}

#[test]
fn rent_houses_override_is_honoured() {
    let mut m = stub(6);
    let t = prop_tile();
    let tile = &data().tiles[t];
    let me = seat(&m, 1);
    turn_to(&mut m, me);
    let other_member = other_member(&m, 1);
    let other = seat(&m, other_member);
    m.world_mut().st.owners[t] = other;
    m.world_mut().st.houses[t] = 0;
    // 「房屋数视为 2」 on the owner's field.
    let mut fc = FieldCard::default();
    fc.owner = other;
    fc.user = other;
    fc.props.insert(prop::RENT_HOUSES.to_string(), 2);
    m.world_mut().st.players[other as usize].field.push(fc);
    let qq = q(&m, 1, t);
    assert_eq!(qq.kind, TileQuoteKind::Rent);
    assert_eq!(
        qq.value, tile.rent[2],
        "counted houses, not the standing ones"
    );
}

#[test]
fn others_flat_deed_shows_the_rent_it_costs() {
    let mut m = stub(7);
    let t = flat_deed_tile();
    let me = seat(&m, 1);
    turn_to(&mut m, me);
    let other = seat(&m, other_member(&m, 1));
    m.world_mut().st.owners[t] = other;
    let qq = q(&m, 1, t);
    assert_eq!(qq.kind, TileQuoteKind::Rent);
    assert_eq!(qq.flow, MoneyFlow::MustPay);
    let tile = &data().tiles[t];
    let rent = tile.rent.first().copied().unwrap_or(0);
    assert_eq!(qq.value, rent);
    assert_eq!(qq.max, None);
}

#[test]
fn mortgaged_others_shows_the_force_buy_price() {
    let mut m = stub(8);
    let t = prop_tile();
    let tile = &data().tiles[t];
    let other = seat(&m, other_member(&m, 1));
    // The owner is acting; the viewer still sees the force-buy, not a build.
    turn_to(&mut m, other);
    m.world_mut().st.owners[t] = other;
    m.world_mut().st.mortgaged[t] = true;
    let qq = q(&m, 1, t);
    assert_eq!(qq.kind, TileQuoteKind::ForceBuy);
    assert_eq!(qq.flow, MoneyFlow::MayPay);
    assert_eq!(qq.value, 2 * tile.price, "2x deed value");
}

#[test]
fn mortgaged_mine_shows_the_redeem_price() {
    // Decision: force-buy does not apply to one's own deed; the natural cost
    // is the redeem price (60% of the land price, ties even).
    let mut m = stub(9);
    let t = prop_tile();
    let tile = &data().tiles[t];
    let me = seat(&m, 1);
    turn_to(&mut m, me);
    m.world_mut().st.owners[t] = me;
    m.world_mut().st.mortgaged[t] = true;
    let qq = q(&m, 1, t);
    assert_eq!(qq.kind, TileQuoteKind::Redeem);
    assert_eq!(qq.flow, MoneyFlow::MayPay);
    assert_eq!(qq.value, (tile.price as f64 * 0.6).round_ties_even() as i32);
}

#[test]
fn the_viewer_perspective_wins_over_the_turn_seat() {
    let mut m = stub(10);
    let t = prop_tile();
    let tile = &data().tiles[t];
    let mine = seat(&m, 1);
    let other = seat(&m, other_member(&m, 1));
    m.world_mut().st.owners[t] = other;

    // The owner is acting, but the viewer does not own the tile: it stays
    // the rent the viewer pays, never the owner's build price.
    turn_to(&mut m, other);
    let qq = q(&m, 1, t);
    assert_eq!(qq.kind, TileQuoteKind::Rent);
    assert_eq!(qq.flow, MoneyFlow::MustPay, "money leaves the viewer");
    assert_eq!(qq.value, tile.rent[0]);

    // The viewer owns it: on their turn it is their next stage.
    m.world_mut().st.owners[t] = mine;
    turn_to(&mut m, mine);
    let qq = q(&m, 1, t);
    assert_eq!(qq.kind, TileQuoteKind::Build);
    assert_eq!(qq.value, tile.house);

    // Off the viewer's turn the same own tile reads as income.
    turn_to(&mut m, other);
    let qq = q(&m, 1, t);
    assert_eq!(qq.kind, TileQuoteKind::OwnRent);
    assert_eq!(qq.flow, MoneyFlow::Receive);
}

#[test]
fn a_spectator_gets_the_seat_independent_reading() {
    let mut m = stub(11);
    let t = prop_tile();
    let tile = &data().tiles[t];
    let owner = seat(&m, other_member(&m, 1));
    turn_to(&mut m, owner);

    // Unowned: the buy price.
    let qq = q(&m, 99, t);
    assert_eq!(qq.kind, TileQuoteKind::Buy);
    assert_eq!(qq.value, tile.price);

    // Owned by the acting seat: no viewer owns it, so rent -- not Build.
    m.world_mut().st.owners[t] = owner;
    let qq = q(&m, 99, t);
    assert_eq!(qq.kind, TileQuoteKind::Rent);
    assert_eq!(qq.flow, MoneyFlow::MustPay);

    // Mortgaged: the force-buy list price.
    m.world_mut().st.mortgaged[t] = true;
    let qq = q(&m, 99, t);
    assert_eq!(qq.kind, TileQuoteKind::ForceBuy);
    assert_eq!(qq.value, 2 * tile.price);
}

#[test]
fn no_turn_and_no_seat_is_the_seat_independent_reading() {
    let mut m = stub(12);
    let t = prop_tile();
    let tile = &data().tiles[t];
    m.world_mut().st.turn = -1;

    // Unowned: base land price, no player-scoped modifiers.
    let qq = q(&m, 99, t);
    assert_eq!(qq.kind, TileQuoteKind::Buy);
    assert_eq!(qq.value, tile.price);

    // Owned by someone: the rent a landing costs.
    let other = seat(&m, other_member(&m, 1));
    m.world_mut().st.owners[t] = other;
    let qq = q(&m, 99, t);
    assert_eq!(qq.kind, TileQuoteKind::Rent);
    assert_eq!(qq.flow, MoneyFlow::MustPay);

    // Mortgaged: the force-buy list price.
    m.world_mut().st.mortgaged[t] = true;
    let qq = q(&m, 99, t);
    assert_eq!(qq.kind, TileQuoteKind::ForceBuy);
    assert_eq!(qq.value, 2 * tile.price);
}

#[test]
fn a_buy_price_modifier_is_reflected() {
    /// A ruleset whose `buy_quote` takes 1000 off every quote -- the shape of
    /// a `BuyAdd` stage, enough to prove the caption rides `rules.buy_quote`
    /// and not a UI re-derivation.
    struct DiscountRules;
    impl CardRules for DiscountRules {
        fn play(
            &self,
            cx: &mut game_core::engine::PlayCtx,
            player_id: usize,
            card: &str,
        ) -> game_core::engine::Flow<game_core::engine::Dest> {
            StubRules.play(cx, player_id, card)
        }
        fn event(
            &self,
            cx: &mut game_core::engine::PlayCtx,
            player_id: usize,
            id: &str,
        ) -> game_core::engine::Flow<bool> {
            StubRules.event(cx, player_id, id)
        }
        fn buy_quote(&self, w: &World, d: &GameData, q: &BuyQuery) -> Vec<Quote> {
            q.tiles
                .iter()
                .map(|&t| {
                    let base = purchase::base_quote(d, &w.st, t, q.kind);
                    Quote {
                        price: (base - 1000).max(0),
                        eligible: true,
                    }
                })
                .collect()
        }
    }

    let mut m = solo(13, Arc::new(DiscountRules));
    let t = prop_tile();
    let tile = &data().tiles[t];
    let me = seat(&m, 1);
    turn_to(&mut m, me);
    let qq = q(&m, 1, t);
    assert_eq!(qq.kind, TileQuoteKind::Buy);
    assert_eq!(qq.value, tile.price - 1000, "BuyAdd-style discount lands");

    // Force-buy goes through the same quote path.
    let mut m = solo(13, Arc::new(DiscountRules));
    let me = seat(&m, 1);
    turn_to(&mut m, me);
    let other = seat(&m, other_member(&m, 1));
    m.world_mut().st.owners[t] = other;
    m.world_mut().st.mortgaged[t] = true;
    let qq = q(&m, 1, t);
    assert_eq!(qq.kind, TileQuoteKind::ForceBuy);
    assert_eq!(qq.value, (2 * tile.price) - 1000);
}

#[test]
fn non_buyable_tiles_carry_no_quote() {
    let m = stub(14);
    let d = data();
    let qs = m.tile_quotes(1);
    for (i, tile) in d.tiles.iter().enumerate() {
        if tile.is_buyable() {
            continue;
        }
        assert!(
            qs.get(i).and_then(|x| x.as_ref()).is_none(),
            "tile {} ({}) is not a quote tile",
            i,
            tile.kind
        );
    }
}
