use std::path::Path;

use bot_core::{TrainingEnv, TrainingStep};
use bot_service::{Ctx, clock_allowance, decide_request, handle, ponder_request};
use game_core::MatchMode;
use game_core::net::RoomMember;
use game_core::rng::Seed256;
use game_core::scoring::ScoreWeights;
use serde_json::Value;

#[test]
fn production_model_playbook_request_is_valid() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = root.join("data");
    let rules = root.join("dist/cards");
    let ctx = Ctx::load(&data, &rules);
    let members: Vec<RoomMember> = (1..=4)
        .map(|id| RoomMember {
            id,
            player: format!("Prod{id}"),
            bot: false,
            ..Default::default()
        })
        .collect();
    let mut key = [0u8; 32];
    key[..8].copy_from_slice(&17u64.to_le_bytes());
    let mut env = TrainingEnv::new_seeded(
        ctx.data.clone(),
        ctx.rules.clone(),
        &members,
        Seed256(key),
        MatchMode::Solo,
        ScoreWeights::default(),
    );
    let decision = match env.advance().expect("decision") {
        TrainingStep::Decision(d) => d,
        TrainingStep::Ended { .. } => panic!("expected decision"),
    };
    let view = serde_json::to_value(&decision.view).expect("view");
    let mut request = decide_request(1, "production", decision.seat as i32, &view, 0, 30, 17);
    request["model"] = Value::String(
        root.join("data/bot-models/hybrid-linear.json")
            .to_string_lossy()
            .into_owned(),
    );
    request["modelWeight"] = Value::from(0.5);
    request["playbook"] = Value::String(
        root.join("data/playbooks.json")
            .to_string_lossy()
            .into_owned(),
    );
    request["highValueOnly"] = Value::Bool(true);
    let mut ponder = ponder_request(2, "production", decision.seat as i32, &view, 30, 17);
    ponder["model"] = request["model"].clone();
    ponder["modelWeight"] = request["modelWeight"].clone();
    ponder["playbook"] = request["playbook"].clone();
    ponder["highValueOnly"] = request["highValueOnly"].clone();
    let ponder_response = handle(&ctx, ponder);
    assert_eq!(
        ponder_response["ok"],
        Value::Bool(true),
        "ponder: {ponder_response}"
    );
    let response = handle(&ctx, request);
    assert_eq!(response["ok"], Value::Bool(true), "response: {response}");
    assert!(response["answer"].is_object(), "response: {response}");
    assert!(response["iterations"].as_u64().is_some());
    let allowance = clock_allowance(&decision.view);
    assert_eq!(response["free_ms"].as_u64(), allowance.map(|a| a.free_ms));
    assert_eq!(
        response["recovery_ms"].as_u64(),
        allowance.map(|a| a.recovery_ms)
    );
}
