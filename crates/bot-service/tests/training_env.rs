use std::path::Path;

use bot_core::{TrainingEnv, TrainingStep};
use bot_service::Ctx;
use game_core::net::RoomMember;
use game_core::rng::Seed256;
use game_core::scoring::ScoreWeights;
use game_core::MatchMode;

#[test]
fn native_rules_training_env_applies_a_real_decision() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let rules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/cards");
    let base = Ctx::load(&data, &rules);
    let members: Vec<RoomMember> = (1..=2)
        .map(|id| RoomMember {
            id,
            player: format!("Train{id}"),
            bot: false,
            ..Default::default()
        })
        .collect();
    let mut key = [0u8; 32];
    key[..8].copy_from_slice(&17u64.to_le_bytes());
    let mut env = TrainingEnv::new_seeded(
        base.data.clone(),
        base.rules.clone(),
        &members,
        Seed256(key),
        MatchMode::Solo,
        ScoreWeights::default(),
    );
    let decision = match env.advance().expect("native decision") {
        TrainingStep::Decision(d) => d,
        TrainingStep::Ended { .. } => panic!("expected a native decision"),
    };
    assert!(!decision.actions.is_empty());
    env.act(&decision, &decision.actions[0])
        .expect("native action");
}
