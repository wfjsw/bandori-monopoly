//! Match engine tests through the public API (P3).

use std::sync::Arc;

use game_core::data::GameData;
use game_core::engine::{Match, StubRules, SAVE_VERSION};
use game_core::net::{NetMessage, RoomMember};
use game_core::scoring::ScoreWeights;
use game_core::state::stage;
use game_core::state::MatchState;
use game_core::MatchMode;
mod common;
use common::data_arc as data;
use common::Pump;

fn member(id: i32, bot: bool) -> RoomMember {
    RoomMember {
        id,
        player: format!("P{id}"),
        bot,
        ..Default::default()
    }
}

fn new_match(members: &[RoomMember], seed: u64, mode: MatchMode) -> Match {
    Match::new(
        data(),
        Arc::new(StubRules),
        members,
        seed,
        mode,
        ScoreWeights::default(),
    )
}

/// Invariants that must hold at every step of every game.
fn check_invariants(st: &MatchState, d: &GameData) {
    let n = st.players.len() as i32;
    for s in &st.players {
        assert!(s.money >= 0, "negative money: {} has {}", s.player, s.money);
        assert!(s.pos >= 0 && (s.pos as usize) < d.tiles.len());
    }
    for (t, &o) in st.owners.iter().enumerate() {
        assert!(o >= -1 && o < n, "tile {t} owner {o}");
        if o >= 0 {
            assert!(d.tiles[t].is_buyable(), "unbuyable tile {t} owned");
            assert!(
                !st.players[o as usize].out(),
                "tile {t} owned by a player that is out"
            );
        }
        let max = d.tiles[t].rent.len().saturating_sub(1) as i32;
        assert!(
            st.houses[t] >= 0 && st.houses[t] <= max,
            "tile {t} has {} houses",
            st.houses[t]
        );
    }
    for w in st.events.windows(2) {
        assert!(w[0].id < w[1].id, "event ids not increasing");
    }
}

/// Tick a bot-only game until it ends (or `max_rounds` pass, then finish it).
fn play_out(m: &mut Match, max_rounds: i32, d: &GameData) -> u32 {
    let mut ticks = 0;
    let mut last_event = 0;
    while !m.ended() {
        m.pump_tick(0.25);
        ticks += 1;
        let st = m.state();
        if st.phase == "play" {
            check_invariants(&st, d);
        }
        let new = m.events_since(last_event);
        if let Some(e) = new.last() {
            assert!(
                new.windows(2).all(|w| w[1].id == w[0].id + 1),
                "event ids must be contiguous"
            );
            last_event = e.id;
        }
        if st.round > max_rounds {
            m.finish();
        }
        assert!(ticks < 2_000_000, "game did not progress");
    }
    ticks
}

#[test]
fn bot_games_play_to_the_end_and_rank_everyone() {
    let d = data();
    for seed in 1..=5u64 {
        let members: Vec<RoomMember> = (1..=4).map(|i| member(i, true)).collect();
        let mut m = new_match(&members, seed, MatchMode::Casual);
        m.quick_start();
        play_out(&mut m, 60, &d);

        let st = m.state();
        assert_eq!(st.phase, "ended");
        assert!(
            ["last", "settle", "out"].contains(&st.end_reason.as_str()),
            "{}",
            st.end_reason
        );
        let mut ranks: Vec<i32> = st.players.iter().map(|s| s.rank).collect();
        ranks.sort();
        assert_eq!(ranks, [1, 2, 3, 4], "seed {seed}");
        assert_eq!(st.players[st.winner as usize].rank, 1);
        // Something actually happened.
        let all = m.events_since(0);
        let kinds = |k: &str| all.iter().filter(|e| e.r#type == k).count();
        assert!(
            kinds("diceRollBefore") > 0 && kinds("turn") > 0,
            "seed {seed}"
        );
        // Survivors are ranked by score.
        let mut alive: Vec<_> = st.players.iter().filter(|s| !s.out()).collect();
        alive.sort_by_key(|s| s.rank);
        if st.end_reason == "settle" {
            assert!(
                alive.windows(2).all(|w| w[0].score >= w[1].score),
                "seed {seed}: survivors not ranked by score"
            );
        }
    }
}

#[test]
fn ranked_games_run_the_ban_phase() {
    // Two seats so the five-persona fixture can absorb two bans and still pick.
    let members: Vec<RoomMember> = (1..=2).map(|i| member(i, true)).collect();
    let mut m = new_match(&members, 3, MatchMode::Ranked);
    let mut saw_ban = false;
    for _ in 0..2000 {
        m.pump_tick(0.5);
        saw_ban |= m.state().phase == "ban";
        if m.state().phase == "play" {
            break;
        }
    }
    assert!(saw_ban, "ranked must ban before picking");
    let st = m.state();
    assert_eq!(st.phase, "play");
    assert!(st
        .players
        .iter()
        .all(|s| !s.persona.is_empty() && s.deck_ready));
    let mut personas: Vec<&str> = st.players.iter().map(|s| s.persona.as_str()).collect();
    personas.sort();
    personas.dedup();
    assert_eq!(personas.len(), 2, "personas are unique");
    assert!(
        st.players.iter().all(|s| !st.bans.contains(&s.persona)),
        "nobody picked a banned persona"
    );
}

/// Solo with a persona on every seat (the solo setup screen's picks) skips
/// the timed ban / pick entirely and opens the deck phase on those personas.
#[test]
fn solo_preset_personas_skip_the_pick_phase() {
    let d = data();
    let names: Vec<String> = d.personas.iter().take(3).map(|c| c.name.clone()).collect();
    let members: Vec<RoomMember> = (1..=3)
        .map(|i| RoomMember {
            id: i,
            player: format!("P{i}"),
            bot: i != 1,
            persona: names[(i - 1) as usize].clone(),
            ..Default::default()
        })
        .collect();
    let m = new_match(&members, 42, MatchMode::Solo);
    let st = m.state();
    // Past ban / pick: the human still has a deck to choose.
    assert_eq!(st.phase, "deck", "preset personas land on the deck phase");
    assert!(st.bans.is_empty(), "solo preset skips bans too");
    for mem in &members {
        let p = st
            .players
            .iter()
            .find(|p| p.member == mem.id)
            .expect("member is seated");
        assert_eq!(p.persona, mem.persona, "member {}", mem.id);
    }
    // The roll still seats everyone; only the choice phases are skipped.
    let mut rolls: Vec<i32> = st.players.iter().map(|p| p.roll).collect();
    rolls.sort_unstable();
    assert!(rolls.iter().all(|&r| (1..=20).contains(&r)), "{rolls:?}");
    // Bots submit their decks the moment the deck phase opens; the human does not.
    for p in &st.players {
        assert_eq!(p.deck_ready, p.bot, "{}", p.player);
    }
    // Deterministic: the same seed rebuilds the same match on the same picks.
    let again = new_match(&members, 42, MatchMode::Solo);
    assert_eq!(m.save(), again.save());
    let other = new_match(&members, 43, MatchMode::Solo);
    assert_ne!(m.save(), other.save(), "the seed still decides the seating");
}

/// Without presets the pick phase remains: solo's test harness (and old saves)
/// still drive it, and `quick_start` still skips it.
#[test]
fn solo_without_presets_still_picks() {
    let members: Vec<RoomMember> = (1..=3).map(|i| member(i, true)).collect();
    let m = new_match(&members, 7, MatchMode::Solo);
    assert_eq!(m.state().phase, "order");
    let mut m = m;
    m.quick_start();
    assert_eq!(m.state().phase, "play");
    assert!(m.state().players.iter().all(|p| !p.persona.is_empty()));
}

/// Online pick windows, all-human seats so only timeouts resolve picks.
/// Short `pick_seconds` keeps the expiry ticks cheap.
fn new_pick_match(members: &[RoomMember], seed: u64) -> Match {
    let clock = game_core::clock::ClockSettings {
        pick_seconds: 0.4,
        ..Default::default()
    };
    let mut m = Match::new_with_clock(
        data(),
        Arc::new(StubRules),
        members,
        seed,
        MatchMode::Casual,
        ScoreWeights::default(),
        clock,
        false,
    );
    // Casual opens on pick after the order beat (no ban).
    let mut guard = 0;
    while m.state().phase != "pick" {
        m.pump_tick(0.5);
        guard += 1;
        assert!(guard < 100, "never reached pick: {:?}", m.state().phase);
    }
    m
}

fn free_personas(m: &Match) -> Vec<String> {
    let st = m.state();
    data()
        .personas
        .iter()
        .map(|c| c.name.clone())
        .filter(|n| !st.bans.contains(n) && st.players.iter().all(|p| p.persona != *n))
        .collect()
}

/// A seat's last pick-screen click (`preselect`) is what a pick timeout
/// resolves to, while that persona is still free.
#[test]
fn pick_timeout_uses_preselect_intent() {
    let members = [member(1, false), member(2, false), member(3, false)];
    let mut m = new_pick_match(&members, 7);
    let st = m.state();
    let turn = st.turn as usize;
    let member = st.players[turn].member;
    let want = free_personas(&m).into_iter().next().expect("free persona");

    m.act(
        member,
        &NetMessage {
            persona: want.clone(),
            ..NetMessage::act("preselect")
        },
    )
    .expect("preselect a free persona");

    // Expire the current pick window.
    m.pump_tick(2.0);
    let st = m.state();
    assert_eq!(
        st.players[turn].persona, want,
        "timeout must honour the seat's preselect"
    );
}

/// A preselect whose persona is taken by another seat before the timeout
/// does not fire: the seat falls back to a random free persona.
#[test]
fn pick_timeout_ignores_a_stolen_preselect() {
    let members = [member(1, false), member(2, false), member(3, false)];
    let mut m = new_pick_match(&members, 7);
    let st = m.state();
    let first = st.turn as usize;
    let later = (first + 1) % st.players.len();
    let first_member = st.players[first].member;
    let later_member = st.players[later].member;
    let x = free_personas(&m).into_iter().next().expect("free persona");

    // The waiting seat marks a favourite first.
    m.act(
        later_member,
        &NetMessage {
            persona: x.clone(),
            ..NetMessage::act("preselect")
        },
    )
    .expect("preselect while waiting");

    // The acting seat steals it with a real pick.
    m.act(
        first_member,
        &NetMessage {
            persona: x.clone(),
            ..NetMessage::act("pick")
        },
    )
    .expect("pick the stolen persona");
    assert_eq!(m.state().players[first].persona, x);

    // Stale preselect is not stored for a taken persona.
    let err = m
        .act(
            later_member,
            &NetMessage {
                persona: x.clone(),
                ..NetMessage::act("preselect")
            },
        )
        .unwrap_err();
    assert_eq!(err.key(), "err.chara_taken");

    // Expire the waiting seat: random free, never the stolen one.
    while m.state().players[later].persona.is_empty() {
        m.pump_tick(2.0);
    }
    let got = m.state().players[later].persona.clone();
    assert_ne!(got, x, "a stolen preselect must not fire");
    let st = m.state();
    assert!(
        data().persona(&got).is_some(),
        "result is a real persona: {got}"
    );
    assert!(!st.bans.contains(&got), "result is not banned: {got}");
    assert_eq!(
        st.players.iter().filter(|p| p.persona == got).count(),
        1,
        "result is not already taken: {got}"
    );
}

/// No preselect + timeout still picks a random free persona.
#[test]
fn pick_timeout_without_preselect_is_random_free() {
    let members = [member(1, false), member(2, false), member(3, false)];
    let mut m = new_pick_match(&members, 7);
    let turn = m.state().turn as usize;

    m.pump_tick(2.0);
    let st = m.state();
    let got = st.players[turn].persona.clone();
    assert!(!got.is_empty(), "timeout still picks something");
    assert!(
        data().persona(&got).is_some(),
        "result is a real persona: {got}"
    );
    assert!(!st.bans.contains(&got), "result is not banned: {got}");
    assert_eq!(
        st.players.iter().filter(|p| p.persona == got).count(),
        1,
        "result is not already taken: {got}"
    );
}

#[test]
fn same_seed_same_game() {
    let d = data();
    let run = |seed| {
        let members: Vec<RoomMember> = (1..=3).map(|i| member(i, true)).collect();
        let mut m = new_match(&members, seed, MatchMode::Casual);
        m.quick_start();
        play_out(&mut m, 25, &d);
        (
            serde_json::to_string(&m.state()).unwrap(),
            m.events_since(0).len(),
        )
    };
    assert_eq!(run(42), run(42));
    assert_ne!(run(42).0, run(43).0);
}

/// Answer every prompt that is waiting on `member` with its first option.
fn answer_first(m: &mut Match, member: i32) {
    let st = m.state();
    if st.prompt.id != 0 {
        if let Some(player_id) = st.players.iter().position(|s| s.member == member) {
            if st.prompt.waiting(player_id as i32) {
                let msg = match st.prompt.kind.as_str() {
                    "mortgage" => NetMessage {
                        cards: st.prompt.items.clone(),
                        ..NetMessage::act("answer")
                    },
                    "auction" => NetMessage {
                        value: -1,
                        ..NetMessage::act("answer")
                    },
                    _ => NetMessage {
                        value: 0,
                        ..NetMessage::act("answer")
                    },
                };
                let msg = NetMessage {
                    prompt: st.prompt.id,
                    ..msg
                };
                m.act(member, &msg).unwrap();
            }
        }
    }
}

fn release_holds(m: &mut Match) {
    let st = m.state();
    let seq = st.seq;
    for p in st.players.iter().filter(|p| !p.ai && !p.bot && !p.out()) {
        let _ = m.anim_done(p.member, seq);
    }
}

#[test]
fn a_human_plays_a_turn_with_commands() {
    let members = [member(1, false), member(2, true), member(3, true)];
    let mut m = new_match(&members, 7, MatchMode::Casual);
    m.quick_start();

    // Opening: every seat is offered the mulligan together -- a bot's keep is
    // still a decision, and the window holds until all three are on record.
    // Checked before any tick so the machine seats have not taken their beat.
    let st = m.state();
    assert_eq!(st.prompt.kind, "mulligan");
    assert_eq!(
        st.prompt.players.len(),
        3,
        "every seat decides, bots included"
    );
    assert!(st.busy);
    assert!(
        st.prompt.answers.iter().all(|&a| a < 0),
        "nobody has decided yet"
    );
    assert_eq!(
        m.act(1, &NetMessage::act("roll")).unwrap_err().key(),
        "err.no_roll_now"
    );
    assert_eq!(
        m.act(2, &NetMessage::act("skill")).unwrap_err().key(),
        "err.skill_not_now"
    );
    let wrong = NetMessage {
        prompt: st.prompt.id + 7,
        ..NetMessage::act("answer")
    };
    assert_eq!(m.act(1, &wrong).unwrap_err().key(), "err.prompt_over");
    answer_first(&mut m, 1);
    // The human is in; the two machine seats fill their own answers on the
    // next tick -- and nothing may run in the meantime.
    assert_eq!(
        m.state().prompt.kind,
        "mulligan",
        "barrier holds for the bots"
    );
    assert!(m.state().turn < 0, "no turn has started");
    for _ in 0..40 {
        m.pump_tick(0.1);
    }
    assert_ne!(
        m.state().prompt.kind,
        "mulligan",
        "the barrier lifts once the machine seats have answered"
    );

    // Run until it is the human's turn to roll.
    let me = m
        .state()
        .players
        .iter()
        .position(|s| s.member == 1)
        .unwrap() as i32;
    let mut guard = 0;
    while !(m.state().turn == me && m.state().step == stage::OPS && !m.state().busy) {
        m.pump_tick(0.25);
        answer_first(&mut m, 1);
        guard += 1;
        assert!(guard < 10_000, "never got a turn");
    }
    assert_eq!(
        m.act(1, &NetMessage::act("end")).unwrap_err().key(),
        "err.roll_first"
    );
    assert_eq!(
        m.act(1, &NetMessage::act("fly")).unwrap_err().key(),
        "err.unknown_act"
    );
    assert!(!m.state().main_moved, "the main move is still owed");
    let before = m.state().players[me as usize].pos;
    m.act(1, &NetMessage::act("roll")).unwrap();
    while m.state().busy {
        answer_first(&mut m, 1);
        m.pump_tick(0.1);
    }
    let st = m.state();
    assert_eq!(st.step, stage::END);
    // The view must carry the spent slot, not just the gate that folds it:
    // a rebuilt fork (bot-core's determinizer) restores from the view and
    // otherwise answers `roll` into `err.roll_main_used` for the turn.
    assert!(st.main_moved, "the view reports the spent main move");
    assert!(!st.can_roll_here, "and the roll is no longer offered");
    assert_ne!(
        st.players[me as usize].pos, before,
        "the roll moved the token"
    );
    assert!(m
        .events_since(0)
        .iter()
        .any(|e| e.r#type == "diceRollBefore" && e.player_id == me));

    // Buy/build are settle-time offers only -- a net `act buy` is rejected.
    let pos = st.players[me as usize].pos as usize;
    let d = data();
    if d.tiles[pos].is_buyable() && st.owners[pos] < 0 && st.landed == pos as i32 {
        assert_eq!(
            m.act(1, &NetMessage::act("buy")).unwrap_err().key(),
            "err.buy_build_at_settle"
        );
    }
    if m.state().players[me as usize].hand as usize <= 5 {
        m.act(1, &NetMessage::act("end")).unwrap();
        release_holds(&mut m);
        m.pump_tick(3.0);
        release_holds(&mut m);
        m.pump_tick(3.0);
        assert_ne!(m.state().turn, me, "turn passed on");
    }
}

#[test]
fn mulligan_waits_for_every_seat_and_replays_without_duplicate_events() {
    let members = [member(1, false), member(2, false), member(3, true)];
    let mut m = new_match(&members, 11, MatchMode::Casual);
    m.quick_start();
    let st = m.state();
    assert_eq!(st.prompt.kind, "mulligan");
    assert_eq!(
        st.prompt.players.len(),
        3,
        "both humans and the bot are asked together"
    );
    let seen = st.events.last().unwrap().id;

    // Player 1 redraws. Player 2 is still deciding; nothing may move on --
    // 初始重抽 is a barrier, not a window.
    let redo = NetMessage {
        prompt: st.prompt.id,
        value: 1,
        ..NetMessage::act("answer")
    };
    m.act(1, &redo).unwrap();
    assert_eq!(m.act(1, &redo).unwrap_err().key(), "err.answered");
    // Well past the 15 s 恢复时间 pool the prompt used to drain from (and that
    // used to force it after the 1.5 s grace), still short of the barrier's
    // own 20 s window: player 2 is simply still deciding. The 10 s anim-hold
    // cap releases on its own (this harness sends no `anim_done`), so the
    // window is 10 s + 20 s here.
    for _ in 0..180 {
        m.pump_tick(0.1);
    }
    let st = m.state();
    assert!(
        st.busy && st.prompt.kind == "mulligan",
        "still waiting for player 2 -- the pool does not end the barrier"
    );
    assert!(st.turn < 0, "no turn and no 游戏开始时 effect may run yet");

    // The absent seat is taken over: the machine answers it (keep), which is
    // that seat's decision -- one way the barrier lifts without one. Tick past
    // the rest of the held window (the takeover spends no pool, so the
    // machine's answer lands when the window runs out).
    m.member_left(2, true);
    for _ in 0..160 {
        m.pump_tick(0.1);
    }
    let st = m.state();
    assert!(!st.busy && st.prompt.id == 0, "every seat has decided");
    let p1 = st.players.iter().find(|s| s.member == 1).unwrap();
    let p2 = st.players.iter().find(|s| s.member == 2).unwrap();
    assert!(
        p1.mulligan && !p2.mulligan,
        "answer applied; the taken-over seat used the fallback (keep)"
    );

    // The replay re-created the events before the prompt with the same ids: the
    // new ones simply continue the sequence.
    let after = m.events_since(seen);
    assert!(!after.is_empty());
    assert_eq!(after[0].id, seen + 1);
    assert!(after.windows(2).all(|w| w[1].id == w[0].id + 1));
}

/// A seat that never answers is forced to "keep" when the barrier's own window
/// runs out. Presence is not enough: an open tab keeps the seat connected, so
/// without this a player who walks away wedges the whole table in the opening.
#[test]
fn mulligan_forces_keep_when_the_window_runs_out() {
    let members = [member(1, false), member(2, true)];
    let mut m = new_match(&members, 13, MatchMode::Casual);
    m.quick_start();
    // The bot answers at once; the human never does. An unacking client is
    // released by the 10 s anim-hold cap, then the 20 s window runs: 34 s is
    // past both.
    for _ in 0..340 {
        m.pump_tick(0.1);
    }
    let st = m.state();
    assert!(
        !st.busy && st.prompt.id == 0,
        "the window decided for the seat"
    );
    let me = st.players.iter().find(|s| s.member == 1).unwrap();
    assert!(!me.mulligan, "the fallback is keep, so nothing was redrawn");
    assert_eq!(st.phase, "play");
}

#[test]
fn unanimous_vote_ends_the_match() {
    let members = [member(1, false), member(2, false), member(3, true)];
    let mut m = new_match(&members, 5, MatchMode::Casual);
    m.quick_start();
    while m.state().busy || m.state().turn < 0 {
        answer_first(&mut m, 1);
        answer_first(&mut m, 2);
        m.pump_tick(0.25);
    }
    assert_eq!(
        m.act(
            2,
            &NetMessage {
                value: 0,
                ..NetMessage::act("vote")
            }
        )
        .unwrap_err()
        .key(),
        "err.no_vote"
    );
    m.act(
        1,
        &NetMessage {
            value: 1,
            ..NetMessage::act("vote")
        },
    )
    .unwrap();
    assert_eq!(
        m.state().vote.players.len(),
        3,
        "every seat still in the match votes (bots by the engine)"
    );
    assert_eq!(
        m.act(
            1,
            &NetMessage {
                value: 1,
                ..NetMessage::act("vote")
            }
        )
        .unwrap_err()
        .key(),
        "err.voted"
    );

    // A "no" fails the vote and starts a cool-down.
    m.act(
        2,
        &NetMessage {
            value: 0,
            ..NetMessage::act("vote")
        },
    )
    .unwrap();
    release_holds(&mut m);
    assert_eq!(m.state().vote.id, 0);
    assert!(
        m.act(
            1,
            &NetMessage {
                value: 1,
                ..NetMessage::act("vote")
            }
        )
        .unwrap_err()
        .key()
            == "err.vote_cooldown"
    );

    for _ in 0..140 {
        m.pump_tick(0.25); // cool-down
        release_holds(&mut m);
        answer_first(&mut m, 1);
        answer_first(&mut m, 2);
        release_holds(&mut m);
    }
    m.act(
        1,
        &NetMessage {
            value: 1,
            ..NetMessage::act("vote")
        },
    )
    .unwrap();
    m.act(
        2,
        &NetMessage {
            value: 1,
            ..NetMessage::act("vote")
        },
    )
    .unwrap();
    // The bot seat's vote was cast by the engine with the proposal (user
    // ruling 2026-10-09) -- the drivers have no vote path. The tick here only
    // advances the clock.
    m.pump_tick(0.25);
    let st = m.state();
    assert_eq!(
        (st.phase.as_str(), st.end_reason.as_str()),
        ("ended", "vote")
    );
}

/// Drain `changed` and assert the frame-identity invariant: `changed` and
/// `seq` move together. `prev` is the `seq` at the previous sample.
fn sample_frame_id(m: &mut Match, step: &str, prev: i32) -> i32 {
    let seq = m.state().seq;
    let changed = m.take_changed();
    assert_eq!(
        changed,
        seq > prev,
        "{step}: changed={changed} with seq {prev} -> {seq}; the two must move together"
    );
    seq
}

/// `state.seq` is the identity of one public frame: the SSE `match` event
/// (`server/src/sse.rs`) only emits when it moves, and the clock hold treats a
/// lower one as a stale ack. So `changed` and `seq` must move together.
///
/// The vote used to set `changed` and leave `seq` alone. Where nothing is
/// pending that was masked -- `host_log` detours through `direct`, which bumps
/// as a side effect -- but `act("vote")` is dispatched before the busy gate and
/// `tick_vote` runs even with a routine pending, where `host_log` only defers.
/// A vote landing in that window never reached online clients: its log row
/// arrived on the `event` stream while the vote UI stayed on the old frame.
#[test]
fn changed_and_seq_move_together() {
    let members = [member(1, false), member(2, false), member(3, true)];
    let mut m = new_match(&members, 5, MatchMode::Casual);
    m.quick_start();
    let mut prev = m.state().seq;
    let _ = m.take_changed();

    // Play, with a routine still pending -- the window where `host_log`
    // defers and only the explicit pairing moves `seq`.
    for _ in 0..400 {
        if m.state().phase == "play" && m.state().busy {
            break;
        }
        answer_first(&mut m, 1);
        answer_first(&mut m, 2);
        m.pump_tick(0.25);
        prev = sample_frame_id(&mut m, "settle", prev);
    }
    assert!(
        m.state().phase == "play" && m.state().busy,
        "need a live prompt in the play phase so host_log defers"
    );

    // Open + cast a vote under that prompt.
    m.act(
        1,
        &NetMessage {
            value: 1,
            ..NetMessage::act("vote")
        },
    )
    .unwrap();
    prev = sample_frame_id(&mut m, "vote open + first answer", prev);

    // A refused re-cast is not a change.
    assert!(m
        .act(
            1,
            &NetMessage {
                value: 1,
                ..NetMessage::act("vote")
            }
        )
        .is_err());
    prev = sample_frame_id(&mut m, "refused vote", prev);

    // The engine fills the bot seat on the next tick (`tick_vote`'s auto-vote).
    m.pump_tick(0.25);
    prev = sample_frame_id(&mut m, "auto-vote", prev);

    // The last human answers and the tally ends the vote (`end_vote`).
    m.act(
        2,
        &NetMessage {
            value: 1,
            ..NetMessage::act("vote")
        },
    )
    .unwrap();
    prev = sample_frame_id(&mut m, "last vote + end_vote", prev);
    let _ = prev;
    assert_eq!(m.state().vote.id, 0, "the unanimous vote has resolved");
}

/// An 进阶 (Advanced) bot seat is held for its external driver (`ai` off), but
/// the drivers never answer a vote surface and a solo vote never expires. The
/// engine must cast the seat's vote (user ruling 2026-10-09: "have the engine
/// vote for advanced bot seats") so the vote resolves with no external answer.
#[test]
fn an_advanced_bot_seat_gets_its_vote_cast_by_the_engine() {
    let mut members = [member(1, false), member(2, false), member(3, true)];
    members[2].mentality = game_core::state::BotMentality::Advanced;
    let mut m = new_match(&members, 5, MatchMode::Solo);
    m.quick_start();
    while m.state().busy || m.state().turn < 0 {
        m.pump_tick(0.25);
        answer_first(&mut m, 1);
        answer_first(&mut m, 2);
        answer_first(&mut m, 3);
    }
    // The advanced seat is `ai = false` (held for the driver) but still a bot.
    let st = m.state();
    let advanced: Vec<_> = st
        .players
        .iter()
        .filter(|p| p.bot && p.mentality == game_core::state::BotMentality::Advanced)
        .collect();
    assert!(!advanced.is_empty(), "the advanced seat is present");
    assert!(
        advanced.iter().all(|p| !p.ai),
        "the advanced seat is held for its driver: {:?}",
        advanced.iter().map(|p| p.ai).collect::<Vec<_>>()
    );

    // The human starts the end-match vote. Solo: the vote never expires, so
    // without the engine's vote for the advanced seat this would hang.
    m.act(
        1,
        &NetMessage {
            value: 1,
            ..NetMessage::act("vote")
        },
    )
    .unwrap();
    let st = m.state();
    assert_eq!(st.vote.id, 1, "human 2 is still pending: {:?}", st.vote);
    assert_eq!(
        st.vote.players.len(),
        3,
        "every seat votes -- humans by hand, bots by the engine"
    );
    let bot = st.players.iter().position(|p| p.bot).unwrap();
    let k = st
        .vote
        .players
        .iter()
        .position(|&p| p == bot as i32)
        .unwrap();
    assert_eq!(
        st.vote.answers[k], 1,
        "the bot seat agreed with the proposal, no tick in between: {:?}",
        st.vote
    );

    // The last human agrees; the vote resolves with no tick either.
    m.act(
        2,
        &NetMessage {
            value: 1,
            ..NetMessage::act("vote")
        },
    )
    .unwrap();
    let st = m.state();
    assert_eq!(
        (st.phase.as_str(), st.end_reason.as_str()),
        ("ended", "vote"),
        "the vote resolved with no external answer: {:?}",
        st.vote
    );
}

/// Bots agree **when the vote opens**, not on a later tick: an online room
/// must not wait on a scheduler beat (or a stale ticker) for an answer nobody
/// is going to send by hand.
#[test]
fn bots_agree_the_moment_the_vote_opens() {
    let members = [
        member(1, false),
        member(2, false),
        member(3, true),
        member(4, true),
    ];
    let mut m = new_match(&members, 5, MatchMode::Casual);
    m.quick_start();
    while m.state().busy || m.state().turn < 0 {
        answer_first(&mut m, 1);
        answer_first(&mut m, 2);
        m.tick(0.25);
    }
    m.act(
        1,
        &NetMessage {
            value: 1,
            ..NetMessage::act("vote")
        },
    )
    .unwrap();
    let st = m.state();
    assert_eq!(st.vote.id, 1, "human 2 is still pending: {:?}", st.vote);
    for (k, &p) in st.vote.players.iter().enumerate() {
        if st.players[p as usize].bot {
            assert_eq!(
                st.vote.answers[k], 1,
                "bot seat {p} agreed on the proposal itself: {:?}",
                st.vote
            );
        }
    }
    m.act(
        2,
        &NetMessage {
            value: 1,
            ..NetMessage::act("vote")
        },
    )
    .unwrap();
    assert_eq!(m.state().end_reason, "vote");
}

#[test]
fn leaving_forfeits_and_the_last_human_leaving_ends_the_match() {
    let members = [
        member(1, false),
        member(2, false),
        member(3, true),
        member(4, true),
    ];
    let mut m = new_match(&members, 9, MatchMode::Casual);
    m.quick_start();
    while m.state().turn < 0 {
        answer_first(&mut m, 1);
        answer_first(&mut m, 2);
        m.pump_tick(0.25);
    }
    m.act(1, &NetMessage::act("leave")).unwrap();
    for _ in 0..20 {
        m.pump_tick(0.25);
        answer_first(&mut m, 2);
    }
    let st = m.state();
    let p1 = st.players.iter().find(|s| s.member == 1).unwrap();
    assert!(p1.left && p1.out() && p1.money == 0);
    assert_eq!(st.phase, "play", "one human is still in");
    assert!(st
        .owners
        .iter()
        .all(|&o| o < 0 || st.players[o as usize].member != 1));

    m.act(2, &NetMessage::act("leave")).unwrap();
    for _ in 0..20 {
        m.pump_tick(0.25);
    }
    let st = m.state();
    assert_eq!(
        (st.phase.as_str(), st.end_reason.as_str()),
        ("ended", "out")
    );
}

#[test]
fn disconnect_hands_the_player_to_the_ai_and_reconnect_takes_it_back() {
    let members = [member(1, false), member(2, true)];
    let mut m = new_match(&members, 2, MatchMode::Casual);
    m.quick_start();
    for _ in 0..400 {
        m.pump_tick(0.25);
        if !m.state().busy {
            break;
        }
        m.member_left(1, true); // during the mulligan prompt: deferred, auto-answered
    }
    assert!(
        m.player_of_member(1).unwrap().ai,
        "applied once the prompt finished"
    );
    m.member_back(1);
    assert!(!m.player_of_member(1).unwrap().ai);
    let log = m.events_since(0);
    assert!(log
        .iter()
        .any(|e| e.r#type == "ai" && e.msg.key().starts_with("log.dropped")));
    assert!(log
        .iter()
        .any(|e| e.r#type == "ai" && e.msg.key() == "log.reconnected"));
}

#[test]
fn save_and_restore_continue_identically() {
    let d = data();
    let members: Vec<RoomMember> = (1..=4).map(|i| member(i, true)).collect();
    let mut a = new_match(&members, 77, MatchMode::Casual);
    // Save at several points, including mid-prompt and mid-wait.
    for checkpoint in [10, 137, 401, 900] {
        while (a.state().seq as usize) < checkpoint && !a.ended() {
            a.pump_tick(0.25);
        }
        let json = a.save();
        let mut b = Match::restore(d.clone(), Arc::new(StubRules), &json).unwrap();
        assert_eq!(
            a.state(),
            b.state(),
            "restored state differs at {checkpoint}"
        );
        for _ in 0..200 {
            a.pump_tick(0.25);
            b.pump_tick(0.25);
        }
        assert_eq!(
            a.state(),
            b.state(),
            "diverged after restore at {checkpoint}"
        );
        assert_eq!(a.save(), b.save());
    }
    assert!(Match::restore(d, Arc::new(StubRules), "{\"version\":0}").is_err());
}

/// `FieldCard.effective_card` and `TurnCtx.plan.claimed` are `serde(default)`,
/// so a document written before them still reads (the version is exact, so the
/// doc is labelled current).
#[test]
fn a_save_without_the_offer_fields_restores() {
    let d = data();
    let members: Vec<RoomMember> = (1..=3).map(|i| member(i, true)).collect();
    let mut a = new_match(&members, 21, MatchMode::Casual);
    for _ in 0..40 {
        a.pump_tick(0.25);
    }
    let mut v: serde_json::Value = serde_json::from_str(&a.save()).unwrap();
    fn scrub(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(m) => {
                m.remove("effective_card");
                m.remove("claimed");
                for x in m.values_mut() {
                    scrub(x);
                }
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(scrub),
            _ => {}
        }
    }
    scrub(&mut v);
    v["version"] = serde_json::json!(SAVE_VERSION);
    let b = Match::restore(d, Arc::new(StubRules), &v.to_string()).unwrap();
    assert_eq!(b.state(), a.state());
    assert!(
        b.world().turn.plan_stack.iter().all(|f| !f.plan.claimed),
        "the claim defaults to false"
    );
}
