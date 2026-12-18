use std::sync::Arc;

use bot_core::{TrainingEnv, TrainingStep};
use game_core::data::{GameData, Roster};
use game_core::engine::StubRules;
use game_core::net::RoomMember;
use game_core::rng::Seed256;
use game_core::scoring::ScoreWeights;
use game_core::MatchMode;

fn data() -> Arc<GameData> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let roster = Roster::from_fixture(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../game-core/tests/fixtures/roster.json"),
        )
        .expect("roster fixture"),
    )
    .expect("roster fixture parses");
    Arc::new(
        GameData::load(
            |f| std::fs::read_to_string(dir.join(f)).map_err(|e| e.to_string()),
            roster,
        )
        .unwrap(),
    )
}

fn seed(n: u64) -> Seed256 {
    let mut key = [0u8; 32];
    key[..8].copy_from_slice(&n.to_le_bytes());
    Seed256(key)
}

fn members(n: usize) -> Vec<RoomMember> {
    (0..n)
        .map(|i| RoomMember {
            id: i as i32 + 1,
            player: format!("Train{i}"),
            bot: false,
            ..Default::default()
        })
        .collect()
}

fn decision(step: TrainingStep) -> bot_core::TrainingDecision {
    match step {
        TrainingStep::Decision(d) => d,
        TrainingStep::Ended { .. } => panic!("expected a decision"),
    }
}

#[test]
fn same_seed_replays_the_first_decision() {
    let data = data();
    let rules = Arc::new(StubRules);
    let make = || {
        TrainingEnv::new_seeded(
            data.clone(),
            rules.clone(),
            &members(4),
            seed(42),
            MatchMode::Solo,
            ScoreWeights::default(),
        )
    };
    let mut a = make();
    let mut b = make();
    let da = decision(a.advance().unwrap());
    let db = decision(b.advance().unwrap());
    assert_eq!(da.seat, db.seat);
    assert_eq!(da.view.state, db.view.state);
    assert_eq!(da.view.hand, db.view.hand);
    assert_eq!(da.view.draw, db.view.draw);
    assert_eq!(da.actions, db.actions);
}

#[test]
fn full_candidates_are_applicable_for_all_supported_seat_counts() {
    let data = data();
    let rules = Arc::new(StubRules);
    for n in 2..=10 {
        let mut env = TrainingEnv::new_seeded(
            data.clone(),
            rules.clone(),
            &members(n),
            seed(100 + n as u64),
            MatchMode::Solo,
            ScoreWeights::default(),
        );
        let d = decision(env.advance().unwrap());
        assert_eq!(d.view.state.players.len(), n);
        assert_eq!(d.view.player_id, d.seat as i32);
        assert!(!d.actions.is_empty(), "no full actions for {n} players");
        env.act(&d, &d.actions[0]).unwrap();
    }
}

#[test]
fn critic_and_terminal_rewards_keep_seat_dimensions() {
    let data = data();
    let rules = Arc::new(StubRules);
    let mut env = TrainingEnv::new_seeded(
        data,
        rules,
        &members(3),
        seed(7),
        MatchMode::Solo,
        ScoreWeights::default(),
    );
    let d = decision(env.advance().unwrap());
    assert_eq!(env.critic_world().st.players.len(), 3);
    assert_eq!(d.view.state.players.len(), 3);
    env.finish();
    let rewards = env.terminal_rewards();
    assert_eq!(rewards.len(), 3);
    assert!(rewards.iter().all(|v| (-1.0..=1.0).contains(v)));
}

#[test]
fn queued_actions_do_not_repeat_the_same_surface() {
    let data = data();
    let rules = Arc::new(StubRules);
    let mut env = TrainingEnv::new_seeded(
        data,
        rules,
        &members(2),
        seed(99),
        MatchMode::Solo,
        ScoreWeights::default(),
    );
    let first = decision(env.advance().unwrap());
    let first_state = first.view.state.clone();
    env.act(&first, &first.actions[0]).unwrap();
    if let TrainingStep::Decision(next) = env.advance().unwrap() {
        assert_ne!(
            next.view.state, first_state,
            "the same surface was returned twice"
        );
    }
}
