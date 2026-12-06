//! `Match::view_extras` -- the per-viewer fields the browser's 托管 autopilot
//! reads on top of the shared `MatchState`: the engine's own AI answer for the
//! viewer's own prompt, and which hand cards `cant_play` would allow.

#![allow(clippy::nonminimal_bool)]

use std::sync::Arc;

use game_core::engine::{Match, StubRules};
use game_core::net::RoomMember;
use game_core::scoring::ScoreWeights;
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

/// A solo match: member 1 is the human, the rest are bots. `quick_start` skips
/// ban/pick/deck so the match is in `play`.
fn solo(seed: u64) -> Match {
    let members: Vec<RoomMember> = (1..=3).map(|i| member(i, i != 1)).collect();
    let mut m = Match::new(
        data(),
        Arc::new(StubRules),
        &members,
        seed,
        MatchMode::Solo,
        ScoreWeights::default(),
    );
    m.quick_start();
    // Bots are clients (`docs/BOT-DRIVE.md`) and stay `ai = false`; these
    // fixtures only inspect views, so put the bot seats back on the engine
    // schedule. No tick here -- a caller may want the ban / pick phase.
    for i in 2..=3 {
        m.set_machine_seat(i, true);
    }
    m
}

#[test]
fn view_extra_is_empty_for_an_unknown_member() {
    let m = solo(1);
    let extra = m.view_extras(99);
    assert_eq!(extra["aiAnswer"], serde_json::Value::Null);
    assert_eq!(extra["playable"], serde_json::json!([]));
}

#[test]
fn view_extra_reports_the_viewers_own_hand_playability() {
    let m = solo(2);
    let hand = m.hand_of(1);
    let extra = m.view_extras(1);
    let playable = extra["playable"].as_array().expect("playable list");
    assert_eq!(playable.len(), hand.len(), "one flag per hand card");
    // The opening hand is dealt before the first turn, so no card is playable
    // yet -- the OPS / your-turn gate in `cant_play` refuses them all.
    assert!(playable.iter().all(|v| v == &serde_json::json!(false)));
}

#[test]
fn view_extra_carries_the_ai_answer_for_the_asked_player_only() {
    // Drive a solo match until the engine raises a live prompt (the opening
    // window or a later ask), then check the shape of the extra. `StubRules`
    // pays no built-in pass reward, so this no longer depends on a game-named
    // reward prompt.
    let mut m = solo(3);
    let mut saw_prompt = false;
    for _ in 0..4000 {
        m.pump_tick(0.25);
        let st = m.state();
        if st.prompt.id > 0 {
            saw_prompt = true;
            // `aiAnswer` is only for the asked player's own member; a seat that
            // is not asked must see `null` (the auction ceiling is hidden).
            for (seat, p) in st.players.iter().enumerate() {
                let extra = m.view_extras(p.member);
                let waiting = st.prompt.waiting(seat as i32);
                if waiting {
                    let ai = &extra["aiAnswer"];
                    assert!(ai.is_object(), "asked player gets an aiAnswer");
                    assert!(ai["answer"].is_number(), "answer is a number");
                    assert!(ai["picked"].is_array(), "picked is a list");
                    assert!(ai["worth"].is_number(), "worth is a number");
                } else {
                    assert_eq!(
                        extra["aiAnswer"],
                        serde_json::Value::Null,
                        "a player not waiting on the prompt sees no aiAnswer"
                    );
                }
            }
            break;
        }
        if m.ended() {
            break;
        }
    }
    assert!(saw_prompt, "the match should raise at least one prompt");
}
// ---- the viewer's skill list (`ViewExtra::skills`) ---------------------------

use game_core::engine::{CardRules, Dest, Flow, PlayCtx};
use game_core::msg::Msg;
use game_core::net::NetMessage;
use game_core::state::stage;

/// [`StubRules`] plus an `On::Play` list, so a test can mark which skills are
/// activatable (the real `WasmRules` answers from the card's Play entry) and
/// optionally refuse the press through the same `cant_play` gate.
struct TestRules {
    play: Vec<String>,
    refuse: Option<Msg>,
    /// Cards declaring the static bot-avoid prop (`aiNever`).
    ai_never: Vec<String>,
}

impl CardRules for TestRules {
    fn has_play(&self, card: &str) -> bool {
        self.play.iter().any(|c| c == card)
    }
    fn cant_play(&self, _cx: &PlayCtx, _player: usize, card: &str) -> Option<Msg> {
        if self.has_play(card) {
            self.refuse.clone()
        } else {
            None
        }
    }
    fn ai_play(&self, _cx: &PlayCtx, _player: usize, card: &str) -> bool {
        !self.ai_never.iter().any(|c| c == card)
    }
    fn play(&self, _cx: &mut PlayCtx, _player: usize, _card: &str) -> Flow<Dest> {
        Ok(Dest::Field)
    }
    fn event(&self, _cx: &mut PlayCtx, _player: usize, _id: &str) -> Flow<bool> {
        Ok(false)
    }
}

fn solo_with(rules: Arc<dyn CardRules>, seed: u64) -> Match {
    let members: Vec<RoomMember> = (1..=3).map(|i| member(i, i != 1)).collect();
    let mut m = Match::new(
        data(),
        rules,
        &members,
        seed,
        MatchMode::Solo,
        ScoreWeights::default(),
    );
    m.quick_start();
    // Bots are clients (`docs/BOT-DRIVE.md`) and stay `ai = false`; these
    // fixtures only inspect views, so put the bot seats back on the engine
    // schedule. No tick here -- a caller may want the ban / pick phase.
    for i in 2..=3 {
        m.set_machine_seat(i, true);
    }
    m
}

/// Tick until member `me`'s seat is in the OPS window (the only window a
/// skill press gets). Answers the seat's own prompts along the way (the
/// opening mulligan, mostly).
fn wait_ops(m: &mut Match, me: i32) {
    let seat = m
        .state()
        .players
        .iter()
        .position(|s| s.member == me)
        .expect("member has a seat") as i32;
    for _ in 0..10_000 {
        if m.ended() {
            break;
        }
        {
            // An answering routine restores its pre-prompt snapshot, whose
            // `ai` bits are off: keep the bots on the engine schedule.
            for i in 2..=3 {
                m.set_machine_seat(i, true);
            }
            let st = m.state();
            if st.turn == seat && st.step == stage::OPS && !st.busy {
                return;
            }
            if st.prompt.id != 0 && st.prompt.waiting(seat) {
                let msg = NetMessage {
                    prompt: st.prompt.id,
                    value: 0,
                    ..NetMessage::act("answer")
                };
                let _ = m.act(me, &msg);
            }
        }
        m.pump_tick(0.25);
    }
    panic!("never reached OPS for member {me}");
}

/// The `skill:*` rules `bind_skills` places for the seat's persona.
fn skill_ids(m: &Match, me: i32) -> Vec<String> {
    let st = m.state();
    let seat = st.player_of(me) as usize;
    let persona = &st.players[seat].persona;
    m.data().skill_rules_of(persona)
}

#[test]
fn skills_are_empty_before_the_play_phase() {
    // A brand-new match is still in ban / pick: no field skills, no list.
    let m = solo_with(Arc::new(StubRules), 4);
    let extra = m.view_extras(1);
    // `StubRules` never reports `has_play`, so even a placed skill is absent.
    assert_eq!(extra["skills"], serde_json::json!([]));
}

#[test]
fn skills_list_only_activatable_rules_during_ops() {
    // Place the persona + group skills, mark only the first as `On::Play`.
    let m = solo_with(
        Arc::new(TestRules {
            play: vec![],
            refuse: None,
            ai_never: vec![],
        }),
        5,
    );
    let ids = skill_ids(&m, 1);
    assert!(!ids.is_empty(), "the picked persona has at least one skill");
    let rules = Arc::new(TestRules {
        play: vec![ids[0].clone()],
        refuse: None,
        ai_never: vec![],
    });
    // Rebuild with the right `has_play` list (the match is cheap to restart).
    let mut m = solo_with(rules, 5);
    wait_ops(&mut m, 1);
    let extra = m.view_extras(1);
    let skills = extra["skills"].as_array().expect("skills list");
    assert_eq!(skills.len(), 1, "passive skills are absent: {skills:?}");
    assert_eq!(skills[0]["id"], serde_json::json!(ids[0]));
    assert_eq!(skills[0]["enabled"], serde_json::json!(true));
    assert!(skills[0]["reason"].get("k").is_some());
}

#[test]
fn skills_carry_the_engine_gate_reason_when_blocked() {
    let m = solo_with(
        Arc::new(TestRules {
            play: vec![],
            refuse: None,
            ai_never: vec![],
        }),
        6,
    );
    let ids = skill_ids(&m, 1);
    let refuse = Msg::new("err.play_pre");
    let mut m = solo_with(
        Arc::new(TestRules {
            play: vec![ids[0].clone()],
            refuse: Some(refuse),
            ai_never: vec![],
        }),
        6,
    );
    wait_ops(&mut m, 1);
    let extra = m.view_extras(1);
    let skills = extra["skills"].as_array().expect("skills list");
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0]["enabled"], serde_json::json!(false));
    assert_eq!(skills[0]["reason"]["k"], serde_json::json!("err.play_pre"));
}

#[test]
fn skills_are_disabled_outside_the_ops_window() {
    // Same rules as the enabled case, but read the list *before* OPS (right
    // after `quick_start`, while the first turn is still starting).
    let m = solo_with(
        Arc::new(TestRules {
            play: vec![],
            refuse: None,
            ai_never: vec![],
        }),
        7,
    );
    let ids = skill_ids(&m, 1);
    let mut m = solo_with(
        Arc::new(TestRules {
            play: vec![ids[0].clone()],
            refuse: None,
            ai_never: vec![],
        }),
        7,
    );
    // Force a non-OPS step by ticking until we are anywhere but OPS+!busy.
    for _ in 0..4000 {
        let st = m.state();
        if st.phase == "play" && !(st.step == stage::OPS && !st.busy) {
            break;
        }
        m.pump_tick(0.25);
    }
    let extra = m.view_extras(1);
    let skills = extra["skills"].as_array().expect("skills list");
    assert_eq!(skills.len(), 1);
    assert_eq!(
        skills[0]["enabled"],
        serde_json::json!(false),
        "outside OPS the engine gate refuses the press"
    );
    assert_eq!(
        skills[0]["reason"]["k"],
        serde_json::json!("err.skill_not_now")
    );
}

#[test]
fn skills_press_through_cant_act_matches_the_list() {
    // The list's `enabled` flag must agree with a real `act: "skill"`: when the
    // list says enabled the engine accepts, and when it says disabled the
    // engine refuses with the same reason.
    let m = solo_with(
        Arc::new(TestRules {
            play: vec![],
            refuse: None,
            ai_never: vec![],
        }),
        8,
    );
    let ids = skill_ids(&m, 1);
    let mut m = solo_with(
        Arc::new(TestRules {
            play: vec![ids[0].clone()],
            refuse: None,
            ai_never: vec![],
        }),
        8,
    );
    wait_ops(&mut m, 1);
    let extra = m.view_extras(1);
    let skills = extra["skills"].as_array().expect("skills list");
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0]["enabled"], serde_json::json!(true));
    let press = NetMessage {
        act: "skill".into(),
        card: ids[0].clone(),
        ..Default::default()
    };
    assert!(
        m.act(1, &press).is_ok(),
        "the list said enabled, so the press is accepted"
    );
    // After the press the window may have moved on; a second press of a
    // now-refused skill must carry the list's reason.
    let extra = m.view_extras(1);
    let skills = extra["skills"].as_array().expect("skills list");
    if let Some(s) = skills.first() {
        if s["enabled"] == serde_json::json!(false) {
            let err = m.act(1, &press).unwrap_err();
            assert_eq!(err.key(), s["reason"]["k"].as_str().unwrap());
        }
    }
}

// ---- the static bot-avoid prop (`aiPlayable`) ------------------------------

/// `aiPlayable` is the bare static `ai_play` fact, parallel to the hand: false
/// for a card declaring `aiNever` while `playable` (human legality) stays
/// true. The client-side standard / advanced policies read it; `cant_play`
/// never does.
#[test]
fn view_extra_ai_playable_is_false_regardless_of_legality() {
    let mut m = solo_with(
        Arc::new(TestRules {
            play: vec!["TEST:G14A".into(), "TEST:G14B".into()],
            refuse: None,
            ai_never: vec!["TEST:G14A".into()],
        }),
        9,
    );
    wait_ops(&mut m, 1);
    let seat = m.state().player_of(1) as usize;
    m.world_mut().hidden[seat].hand = vec!["TEST:G14A".into(), "TEST:G14B".into()];
    let extra = m.view_extras(1);
    assert_eq!(
        extra["playable"],
        serde_json::json!([true, true]),
        "legality is untouched by the prop"
    );
    assert_eq!(
        extra["aiPlayable"],
        serde_json::json!([false, true]),
        "only the aiNever card is withheld from bots"
    );
}
