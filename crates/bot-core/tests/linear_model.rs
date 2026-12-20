use std::sync::atomic::{AtomicU64, Ordering};

use bot_core::model::{
    card_number, decision_features, LinearModel, BASE_FEATURE_WIDTH, FEATURE_WIDTH,
};
use bot_core::{Action, DeterminizerRng, SeatView};
use game_core::state::MatchPlayer;
use serde_json::json;

fn view(player_count: usize) -> SeatView {
    let mut view = SeatView::default();
    view.state.players = (0..player_count)
        .map(|index| MatchPlayer {
            money: (index as i32 + 1) * 1_000,
            hand: index as i32,
            ..Default::default()
        })
        .collect();
    view
}

fn actions() -> Vec<Action> {
    vec![
        Action::Decline,
        Action::Roll,
        Action::Play { card: "abc".into() },
    ]
}

#[test]
fn all_zero_model_is_uniform_and_empty_is_empty() {
    let model = LinearModel::default();
    let view = view(3);
    let actions = actions();
    let probabilities = model.probabilities(&view, 0, &actions);
    assert_eq!(probabilities.len(), actions.len());
    for probability in probabilities {
        assert!((probability - 1.0 / 3.0).abs() < 1e-15);
    }
    assert!(model.probabilities(&view, 0, &[]).is_empty());
    let mut rng = bot_core::DeterminizerRng::new(1);
    assert_eq!(model.sample(&view, 0, &[], &mut rng), None);
}

#[test]
fn extreme_logits_are_normalized() {
    let mut model = LinearModel::default();
    model.policy_weights[BASE_FEATURE_WIDTH] = 1e308;
    model.policy_weights[BASE_FEATURE_WIDTH + 1] = -1e308;
    let probabilities = model.probabilities(
        &view(2),
        0,
        &[Action::Play { card: "abc".into() }, Action::Decline],
    );
    assert_eq!(probabilities, vec![1.0, 0.0]);
}

#[test]
fn feature_width_is_independent_of_player_count() {
    for n in [2, 3, 4, 6, 10] {
        let view = view(n);
        let rows = decision_features(&view, n / 2, &actions());
        assert_eq!(rows.len(), actions().len());
        assert!(rows.iter().all(|row| row.len() == FEATURE_WIDTH));
        assert_eq!(FEATURE_WIDTH, 67);
    }
}

#[test]
fn card_number_matches_python_blake2b() {
    assert_eq!(card_number(""), 0.0);
    assert_eq!(
        card_number("abc"),
        0x63906248u32 as f64 / 0xffffffffu32 as f64
    );
    assert_eq!(
        card_number("ネットワーク"),
        0xd365c4fbu32 as f64 / 0xffffffffu32 as f64
    );
}

#[test]
fn sample_returns_a_legal_index_and_its_log_probability() {
    let model = LinearModel::default();
    let view = view(4);
    let actions = actions();
    let probabilities = model.probabilities(&view, 0, &actions);
    for seed in 0..32 {
        let mut rng = bot_core::DeterminizerRng::new(seed);
        let (index, log_probability) = model
            .sample(&view, 0, &actions, &mut rng)
            .expect("non-empty candidates");
        assert!(index < actions.len());
        assert_eq!(log_probability, probabilities[index].max(1e-12).ln());
    }
}

static NEXT_MODEL_FILE: AtomicU64 = AtomicU64::new(0);

fn load_json(value: serde_json::Value) -> Result<LinearModel, String> {
    let id = NEXT_MODEL_FILE.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "bot-core-linear-model-{}-{id}.json",
        std::process::id()
    ));
    std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    let result = LinearModel::load(&path);
    std::fs::remove_file(path).unwrap();
    result
}

#[test]
fn p3_and_p4_json_models_load() {
    let p3 = load_json(json!({ "weights": vec![0.0; FEATURE_WIDTH] })).unwrap();
    assert_eq!(p3.policy_weights.len(), FEATURE_WIDTH);
    assert!(p3.value_weights.is_none());

    let p4 = load_json(json!({
        "policyWeights": vec![0.0; FEATURE_WIDTH],
        "valueWeights": vec![0.0; 22],
    }))
    .unwrap();
    assert_eq!(p4.policy_weights.len(), FEATURE_WIDTH);
    assert_eq!(p4.value_weights.as_ref().unwrap().len(), 22);
}

#[test]
fn residual_prior_mlp_and_fallback_are_supported() {
    let view = view(4);
    let actions = vec![Action::Roll, Action::Decline];
    let residual = load_json(json!({
        "weights": vec![0.0; FEATURE_WIDTH],
        "residual": true,
    }))
    .unwrap();
    let probabilities = residual.probabilities_with_prior(&view, 0, &actions, Some(&[0.9, 0.1]));
    assert!(probabilities[0] > probabilities[1]);

    let fallback = load_json(json!({
        "weights": vec![0.0; FEATURE_WIDTH],
        "fallbackMargin": 0.6,
    }))
    .unwrap();
    let mut rng = DeterminizerRng::new(7);
    let choice = fallback
        .choose(&view, 0, &actions, Some(&[0.1, 0.9]), false, &mut rng)
        .unwrap();
    assert_eq!(choice.index, 1);
    assert!(choice.fallback);

    let mlp = load_json(json!({
        "mlp": {
            "hidden": 1,
            "w1": vec![0.0; FEATURE_WIDTH],
            "b1": [0.0],
            "w2": [0.0],
            "b2": 0.0,
        }
    }))
    .unwrap();
    assert_eq!(mlp.probabilities(&view, 0, &actions), vec![0.5, 0.5]);
}

#[test]
fn argmax_and_best_use_stable_first_tie_break() {
    let view = view(2);
    let actions = actions();
    let zero = LinearModel::default();
    assert_eq!(zero.argmax(&view, 0, &actions), Some(0));
    assert_eq!(zero.best(&view, 0, &actions), Some(0));
    assert_eq!(zero.argmax(&view, 0, &[]), None);

    let mut roll = LinearModel::default();
    roll.policy_weights[BASE_FEATURE_WIDTH + 7] = 1.0;
    assert_eq!(roll.argmax(&view, 0, &actions), Some(1));
}
