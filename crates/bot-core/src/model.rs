//! Linear candidate policy shared with `tools/bot-rl/train_bc.py`.
//!
//! The policy reads only the public [`SeatView`]. Features are the Python
//! model's 22 global/own/opponent features followed by 19 per-action features;
//! every candidate therefore has the same 41-feature row, regardless of the
//! number of seats or actions.

use std::path::Path;

use blake2::digest::{Update, VariableOutput};
use blake2::Blake2bVar;
use game_core::data::GameData;
use game_core::state::MatchPlayer;
use serde::Deserialize;

use crate::action::{self, Action};
use crate::determinize::DeterminizerRng;
use crate::hierarchy::{hierarchy_features, HIERARCHY_FEATURE_WIDTH};
use crate::view::SeatView;

pub const ACTION_KINDS: [&str; 13] = [
    "play",
    "decline",
    "answer",
    "bid",
    "counteract",
    "pick",
    "mortgage",
    "roll",
    "discard",
    "skill",
    "redeem",
    "vote",
    "money",
];
pub const BASE_FEATURE_WIDTH: usize = 44;
pub const ACTION_FEATURE_WIDTH: usize = ACTION_KINDS.len() + 6;
pub const FEATURE_WIDTH: usize =
    BASE_FEATURE_WIDTH + ACTION_FEATURE_WIDTH + HIERARCHY_FEATURE_WIDTH;
const PLAYER_FEATURE_WIDTH: usize = 7;
const LOG_PROBABILITY_FLOOR: f64 = 1e-12;

/// A linear policy and, for PPO checkpoints, an optional linear value model.
#[derive(Debug, Clone, PartialEq)]
pub struct LinearModel {
    pub policy_weights: Vec<f64>,
    pub value_weights: Option<Vec<f64>>,
    pub mlp: Option<MlpModel>,
    pub trees: Option<Vec<DecisionStump>>,
    pub residual: bool,
    pub fallback_margin: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DecisionStump {
    pub feature: usize,
    pub threshold: f64,
    pub left: f64,
    pub right: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MlpModel {
    pub hidden: usize,
    pub input_width: usize,
    pub w1: Vec<f64>,
    pub b1: Vec<f64>,
    pub w2: Vec<f64>,
    pub b2: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelChoice {
    pub index: usize,
    pub log_probability: f64,
    pub fallback: bool,
}

impl LinearModel {
    pub fn new(policy_weights: Vec<f64>) -> Self {
        Self {
            policy_weights,
            value_weights: None,
            mlp: None,
            trees: None,
            residual: false,
            fallback_margin: None,
        }
    }

    /// Load a BC (`weights`) or PPO (`policyWeights`) checkpoint.
    pub fn load(path: &Path) -> Result<Self, String> {
        let json = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_json(&json).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        let encoded: ModelJson =
            serde_json::from_str(json).map_err(|e| format!("invalid model JSON: {e}"))?;
        let policy_weights = encoded
            .policy_weights
            .or(encoded.weights)
            .unwrap_or_default();
        let mlp = encoded.mlp.map(MlpModel::from_json).transpose()?;
        let trees = encoded
            .trees
            .map(|trees| trees.into_iter().map(DecisionStump::from_json).collect())
            .transpose()?;
        if mlp.is_none()
            && trees.is_none()
            && (policy_weights.is_empty() || policy_weights.len() > FEATURE_WIDTH)
        {
            return Err(format!(
                "policy has {} weights, expected at most {FEATURE_WIDTH}",
                policy_weights.len()
            ));
        }
        Ok(Self {
            policy_weights,
            value_weights: encoded.value_weights,
            mlp,
            trees,
            residual: encoded.residual.unwrap_or(false),
            fallback_margin: encoded.fallback_margin,
        })
    }

    /// Softmax probabilities in the same order as `actions`.
    pub fn probabilities(&self, view: &SeatView, seat: usize, actions: &[Action]) -> Vec<f64> {
        self.probabilities_with_prior(view, seat, actions, None)
    }

    /// Softmax probabilities, optionally adding the heuristic prior as a logit.
    pub fn probabilities_with_prior(
        &self,
        view: &SeatView,
        seat: usize,
        actions: &[Action],
        prior: Option<&[f64]>,
    ) -> Vec<f64> {
        if actions.is_empty() {
            return Vec::new();
        }
        let base = base_features(view, seat);
        let mut logits: Vec<f64> = actions
            .iter()
            .map(|action| self.score(&base, action, actions.len()))
            .collect();
        if self.residual {
            if let Some(prior) = prior {
                for (index, value) in prior.iter().enumerate().take(logits.len()) {
                    logits[index] += value.max(1e-6).ln();
                }
            }
        }
        softmax(&logits)
    }

    /// Choose one candidate, optionally using the heuristic prior for residual
    /// scoring and low-confidence fallback.
    pub fn choose(
        &self,
        view: &SeatView,
        seat: usize,
        actions: &[Action],
        prior: Option<&[f64]>,
        sample: bool,
        rng: &mut DeterminizerRng,
    ) -> Option<ModelChoice> {
        let probabilities = self.probabilities_with_prior(view, seat, actions, prior);
        if probabilities.is_empty() {
            return None;
        }
        let mut index = if sample {
            sample_probabilities(&probabilities, rng)
        } else {
            argmax_probabilities(&probabilities)
        };
        let mut fallback = false;
        if let (Some(margin), Some(prior)) = (self.fallback_margin, prior) {
            if prior.len() == probabilities.len() && probabilities.len() > 1 {
                let top_index = argmax_probabilities(&probabilities);
                let best = probabilities[top_index];
                let second = probabilities
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != top_index)
                    .map(|(_, value)| *value)
                    .fold(0.0, f64::max);
                if best - second <= margin {
                    index = argmax_probabilities(prior);
                    fallback = true;
                }
            }
        }
        Some(ModelChoice {
            index,
            log_probability: probabilities[index].max(LOG_PROBABILITY_FLOOR).ln(),
            fallback,
        })
    }

    /// Sample one candidate, returning its index and log-probability.
    /// Exactly one `next_u64` is consumed for a non-empty candidate list.
    pub fn sample(
        &self,
        view: &SeatView,
        seat: usize,
        actions: &[Action],
        rng: &mut DeterminizerRng,
    ) -> Option<(usize, f64)> {
        self.choose(view, seat, actions, None, true, rng)
            .map(|choice| (choice.index, choice.log_probability))
    }

    /// Highest-scoring candidate. Ties, including an all-zero model, use the
    /// first candidate rather than depending on an iterator's tie behaviour.
    pub fn argmax(&self, view: &SeatView, seat: usize, actions: &[Action]) -> Option<usize> {
        if actions.is_empty() {
            return None;
        }
        let base = base_features(view, seat);
        let mut best = 0;
        let mut best_score = self.score(&base, &actions[0], actions.len());
        for (index, action) in actions.iter().enumerate().skip(1) {
            let score = self.score(&base, action, actions.len());
            if score > best_score {
                best = index;
                best_score = score;
            }
        }
        Some(best)
    }

    pub fn best(&self, view: &SeatView, seat: usize, actions: &[Action]) -> Option<usize> {
        self.argmax(view, seat, actions)
    }

    fn score(&self, base: &[f64; BASE_FEATURE_WIDTH], action: &Action, action_count: usize) -> f64 {
        let features = action_features(action, action_count);
        let hierarchy = hierarchy_features(action);
        let mut row = [0.0; FEATURE_WIDTH];
        row[..BASE_FEATURE_WIDTH].copy_from_slice(base);
        row[BASE_FEATURE_WIDTH..BASE_FEATURE_WIDTH + ACTION_FEATURE_WIDTH]
            .copy_from_slice(&features);
        row[BASE_FEATURE_WIDTH + ACTION_FEATURE_WIDTH..].copy_from_slice(&hierarchy);
        if let Some(mlp) = &self.mlp {
            let mut result = mlp.b2;
            for hidden in 0..mlp.hidden {
                let mut value = mlp.b1[hidden];
                for feature in 0..mlp.input_width {
                    value += mlp.w1[hidden * mlp.input_width + feature] * row[feature];
                }
                result += mlp.w2[hidden] * value.max(0.0);
            }
            result
        } else if let Some(trees) = &self.trees {
            trees
                .iter()
                .map(|tree| {
                    if row[tree.feature] <= tree.threshold {
                        tree.left
                    } else {
                        tree.right
                    }
                })
                .sum()
        } else {
            row.iter()
                .zip(self.policy_weights.iter())
                .map(|(feature, weight)| feature * weight)
                .sum()
        }
    }
}

impl Default for LinearModel {
    fn default() -> Self {
        Self::new(vec![0.0; FEATURE_WIDTH])
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelJson {
    policy_weights: Option<Vec<f64>>,
    weights: Option<Vec<f64>>,
    value_weights: Option<Vec<f64>>,
    mlp: Option<MlpJson>,
    trees: Option<Vec<DecisionStumpJson>>,
    residual: Option<bool>,
    fallback_margin: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MlpJson {
    hidden: usize,
    input_width: Option<usize>,
    w1: Vec<f64>,
    b1: Vec<f64>,
    w2: Vec<f64>,
    b2: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DecisionStumpJson {
    feature: usize,
    threshold: f64,
    left: f64,
    right: f64,
}

impl DecisionStump {
    fn from_json(encoded: DecisionStumpJson) -> Result<Self, String> {
        if encoded.feature >= FEATURE_WIDTH
            || !encoded.threshold.is_finite()
            || !encoded.left.is_finite()
            || !encoded.right.is_finite()
        {
            return Err("invalid decision stump".to_string());
        }
        Ok(Self {
            feature: encoded.feature,
            threshold: encoded.threshold,
            left: encoded.left,
            right: encoded.right,
        })
    }
}

impl MlpModel {
    fn from_json(encoded: MlpJson) -> Result<Self, String> {
        let input_width = encoded
            .input_width
            .unwrap_or_else(|| encoded.w1.len() / encoded.hidden.max(1));
        if encoded.hidden == 0
            || input_width == 0
            || input_width > FEATURE_WIDTH
            || encoded.w1.len() != encoded.hidden * input_width
            || encoded.b1.len() != encoded.hidden
            || encoded.w2.len() != encoded.hidden
        {
            return Err("invalid MLP dimensions".to_string());
        }
        Ok(Self {
            hidden: encoded.hidden,
            input_width,
            w1: encoded.w1,
            b1: encoded.b1,
            w2: encoded.w2,
            b2: encoded.b2,
        })
    }
}

/// Python's `card_number`: big-endian Blake2b digest, exactly four bytes.
pub fn card_number(card: &str) -> f64 {
    if card.is_empty() {
        return 0.0;
    }
    let mut hasher = Blake2bVar::new(4).expect("four is a valid Blake2b output size");
    hasher.update(card.as_bytes());
    let mut digest = [0u8; 4];
    hasher
        .finalize_variable(&mut digest)
        .expect("four-byte output buffer");
    u32::from_be_bytes(digest) as f64 / u32::MAX as f64
}

/// The same heuristic prior used by the residual and fallback experiments.
pub fn heuristic_priors(
    data: &GameData,
    view: &SeatView,
    seat: usize,
    actions: &[Action],
) -> Vec<f64> {
    action::action_priors(
        data,
        &view.state,
        &view.hand,
        &view.estimated_cost,
        view.ai_answer.as_ref(),
        seat,
        actions,
    )
}

/// Feature rows for every candidate, matching Python `decision_features`.
pub fn decision_features(
    view: &SeatView,
    seat: usize,
    actions: &[Action],
) -> Vec<[f64; FEATURE_WIDTH]> {
    let base = base_features(view, seat);
    actions
        .iter()
        .map(|action| {
            let features = action_features(action, actions.len());
            let hierarchy = hierarchy_features(action);
            let mut row = [0.0; FEATURE_WIDTH];
            row[..BASE_FEATURE_WIDTH].copy_from_slice(&base);
            row[BASE_FEATURE_WIDTH..BASE_FEATURE_WIDTH + ACTION_FEATURE_WIDTH]
                .copy_from_slice(&features);
            row[BASE_FEATURE_WIDTH + ACTION_FEATURE_WIDTH..].copy_from_slice(&hierarchy);
            row
        })
        .collect()
}

fn player_features(player: &MatchPlayer) -> [f64; PLAYER_FEATURE_WIDTH] {
    [
        player.money as f64 / 10_000.0,
        player.assets as f64 / 10_000.0,
        player.hand as f64 / 10.0,
        player.draw as f64 / 10.0,
        player.field.len() as f64 / 10.0,
        bool_feature(player.bankrupt),
        bool_feature(player.left),
    ]
}

fn base_features(view: &SeatView, seat: usize) -> [f64; BASE_FEATURE_WIDTH] {
    let state = &view.state;
    let players = &state.players;
    let n = players.len();
    let own = players.get(seat);
    let current = players.get(state.turn.max(0) as usize);
    let mut result = [0.0; BASE_FEATURE_WIDTH];

    result[0] = n as f64 / 10.0;
    result[1] = state.round as f64 / 200.0;
    result[2] = state.turn as f64 / 10.0;
    result[3] = state.step as f64 / 10.0;
    result[4] = seat as f64 / n.max(1) as f64;
    result[5] = view.hand.len() as f64 / 10.0;
    result[6] = view.draw.len() as f64 / 10.0;
    result[7] = bool_feature(state.prompt.id != 0);
    result[8] = bool_feature(state.vote.id != 0);

    let own_money = own.map_or(0.0, |p| p.money as f64);
    let own_assets = own.map_or(0.0, |p| p.assets as f64);
    let mut max_other_money = own_money;
    let mut max_other_assets = own_assets;
    let mut field_sum: f64 = 0.0;
    let mut discard_max: f64 = 0.0;
    let mut opponent_count: f64 = 0.0;
    for (index, player) in players.iter().enumerate() {
        if index != seat {
            max_other_money = max_other_money.max(player.money as f64);
            max_other_assets = max_other_assets.max(player.assets as f64);
            field_sum += player.field.len() as f64;
            discard_max = discard_max.max(player.discard.len() as f64);
            opponent_count += 1.0;
        }
    }
    if let Some(own) = own {
        result[9] = own.pos as f64 / 60.0;
        result[19] = own.discard.len() as f64 / 10.0;
        result[20] = own.score as f64 / 10_000.0;
        result[21] = own.rank as f64 / 10.0;
        result[22] = bool_feature(own.pos == state.landed);
        result[31..38].copy_from_slice(&player_features(own));
    }
    result[10] = state.landed as f64 / 60.0;
    result[11] = bool_feature(state.turn == seat as i32);
    result[12] = bool_feature(state.can_roll_here);
    result[13] = bool_feature(state.can_end_here);
    result[14] = bool_feature(state.main_moved);
    result[15] = bool_feature(state.busy);
    result[16] = state.played_count as f64 / 10.0;
    result[17] = view.playable.iter().filter(|&&playable| playable).count() as f64 / 10.0;
    result[18] = view.skills.len() as f64 / 10.0;
    result[23] = (own_money - max_other_money) / 10_000.0;
    result[24] = (own_assets - max_other_assets) / 10_000.0;
    if let Some(current) = current {
        result[25] = current.money as f64 / 10_000.0;
        result[26] = current.assets as f64 / 10_000.0;
        result[27] = current.pos as f64 / 60.0;
    }
    result[28] = field_sum / opponent_count.max(1.0) / 10.0;
    result[29] = discard_max / 10.0;
    result[30] = bool_feature(state.round > 20);

    let opponents = players.iter().enumerate().filter(|(i, _)| *i != seat);
    let opponent_count = n - usize::from(seat < n);
    if opponent_count != 0 {
        let mut money_sum = 0.0;
        let mut max_money = f64::NEG_INFINITY;
        let mut hand_sum = 0.0;
        let mut assets_sum = 0.0;
        let mut max_field = 0;
        let mut active = 0;
        for (_, player) in opponents {
            money_sum += player.money as f64;
            max_money = max_money.max(player.money as f64);
            hand_sum += player.hand as f64;
            assets_sum += player.assets as f64;
            max_field = max_field.max(player.field.len());
            active += usize::from(!player.bankrupt && !player.left);
        }
        let count = opponent_count as f64;
        result[38] = money_sum / count / 10_000.0;
        result[39] = max_money / 10_000.0;
        result[40] = hand_sum / count / 10.0;
        result[41] = assets_sum / count / 10_000.0;
        result[42] = max_field as f64 / 10.0;
        result[43] = active as f64 / count;
    }
    result
}

fn action_features(action: &Action, action_count: usize) -> [f64; ACTION_FEATURE_WIDTH] {
    let mut result = [0.0; ACTION_FEATURE_WIDTH];
    let kind = match action {
        Action::Play { .. } => "play",
        Action::Decline => "decline",
        Action::Answer { .. } => "answer",
        Action::Bid { .. } => "bid",
        Action::Counteract { .. } => "counteract",
        Action::Pick { .. } => "pick",
        Action::Mortgage { .. } => "mortgage",
        Action::Roll => "roll",
        Action::Discard { .. } => "discard",
        Action::Skill { .. } => "skill",
        Action::Redeem { .. } => "redeem",
        Action::Vote { .. } => "vote",
        Action::Money { .. } => "money",
    };
    if let Some(index) = ACTION_KINDS.iter().position(|name| *name == kind) {
        result[index] = 1.0;
    }

    let amount = match action {
        Action::Answer { index } | Action::Pick { index } => *index,
        Action::Bid { amount } | Action::Money { amount } => *amount,
        _ => 0,
    };
    let tile = match action {
        Action::Redeem { tile } => *tile,
        _ => 0,
    };
    let card = match action {
        Action::Play { card } | Action::Discard { card } | Action::Skill { card } => card.as_str(),
        Action::Counteract { card } => card.as_deref().unwrap_or(""),
        _ => "",
    };
    let tiles = match action {
        Action::Mortgage { tiles } => tiles.len(),
        _ => 0,
    };
    let yes = match action {
        Action::Vote { yes } => *yes,
        _ => false,
    };

    result[ACTION_KINDS.len()] = amount as f64 / 10_000.0;
    result[ACTION_KINDS.len() + 1] = tile as f64 / 60.0;
    result[ACTION_KINDS.len() + 2] = card_number(card);
    result[ACTION_KINDS.len() + 3] = (tiles as f64).ln_1p() / 5.0;
    result[ACTION_KINDS.len() + 4] = bool_feature(yes);
    result[ACTION_KINDS.len() + 5] = (action_count as f64).ln_1p() / 3.0;
    result
}

fn bool_feature(value: bool) -> f64 {
    if value {
        1.0
    } else {
        0.0
    }
}

fn argmax_probabilities(probabilities: &[f64]) -> usize {
    let mut best = 0;
    for (index, probability) in probabilities.iter().enumerate().skip(1) {
        if *probability > probabilities[best] {
            best = index;
        }
    }
    best
}

fn sample_probabilities(probabilities: &[f64], rng: &mut DeterminizerRng) -> usize {
    // The high 53 bits map exactly to f64 values in [0, 1).
    let draw = (rng.next_u64() >> 11) as f64 * (1.0 / 9_007_199_254_740_992.0);
    let mut cumulative = 0.0;
    for (index, probability) in probabilities.iter().copied().enumerate() {
        cumulative += probability;
        if draw < cumulative {
            return index;
        }
    }
    probabilities.len() - 1
}

fn softmax(logits: &[f64]) -> Vec<f64> {
    if logits.is_empty() {
        return Vec::new();
    }
    let max = logits.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if max == f64::INFINITY {
        let count = logits
            .iter()
            .filter(|logit| **logit == f64::INFINITY)
            .count();
        return logits
            .iter()
            .map(|logit| {
                if *logit == f64::INFINITY {
                    1.0 / count as f64
                } else {
                    0.0
                }
            })
            .collect();
    }

    let mut probabilities: Vec<f64> = logits
        .iter()
        .map(|logit| {
            let delta = logit - max;
            if delta.is_nan() {
                0.0
            } else {
                delta.exp()
            }
        })
        .collect();
    let total: f64 = probabilities.iter().sum();
    if total > 0.0 && total.is_finite() {
        for probability in &mut probabilities {
            *probability /= total;
        }
    } else {
        // Covers all -infinity and all-NaN inputs without producing NaNs.
        let uniform = 1.0 / probabilities.len() as f64;
        probabilities.fill(uniform);
    }
    probabilities
}
