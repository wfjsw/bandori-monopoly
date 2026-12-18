//! A small, engine-backed environment for offline policy training.
//!
//! The environment deliberately exposes two observation levels:
//!
//! * [`TrainingDecision::view`] is the information boundary of the acting seat.
//!   It is the only observation an online actor may read.
//! * [`TrainingEnv::critic_world`] is the complete engine world. It is available
//!   to a centralized training critic, never implicitly added to the actor view.
//!
//! `Match` remains authoritative. The environment only advances the game and
//! translates decisions through the public action/NetMessage interfaces.

use std::fmt;
use std::sync::Arc;

use game_core::data::GameData;
use game_core::engine::{CardRules, Match, World};
use game_core::net::RoomMember;
use game_core::rng::Seed256;
use game_core::scoring::ScoreWeights;
use game_core::MatchMode;

use crate::action::{self, Action};
use crate::eval;
use crate::view::SeatView;

/// One seat's decision and its complete legal candidates.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TrainingDecision {
    /// Seat index in the public state.
    pub seat: usize,
    /// The acting seat's information-limited view.
    pub view: SeatView,
    /// Full legal actions, not the ISMCTS search subset.
    pub actions: Vec<Action>,
}

/// One labelled decision in a behaviour-cloning game.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionRecord {
    pub game: u64,
    pub step: u64,
    pub seat: usize,
    pub action_index: usize,
    pub action: Action,
    pub view: SeatView,
    pub actions: Vec<Action>,
    /// Privileged training state, never required by the online actor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub critic: Option<serde_json::Value>,
    /// Behaviour policy log-prob for on-policy PPO, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behavior_log_prob: Option<f64>,
    /// Index into the game's model pool, for mixed-policy self-play.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_index: Option<usize>,
    /// Heuristic action preferences, used as residual-learning priors.
    #[serde(default)]
    pub priors: Vec<f64>,
    /// DAgger teacher's candidate index, when a teacher was configured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teacher_index: Option<usize>,
    /// DAgger teacher's action, when a teacher was configured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teacher_action: Option<Action>,
}

/// One complete game of behaviour-cloning decisions.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRecord {
    pub game: u64,
    pub players: usize,
    pub seed: String,
    pub policy: String,
    pub ruleset: String,
    #[serde(default)]
    pub models: Vec<String>,
    pub decisions: Vec<DecisionRecord>,
    pub rewards: Vec<f64>,
    pub end_reason: String,
    pub errors: Vec<String>,
}

/// The result of advancing the environment.
#[derive(Debug, Clone)]
pub enum TrainingStep {
    /// A policy must choose one of `decision.actions` and call [`TrainingEnv::act`].
    Decision(TrainingDecision),
    /// The game ended; values are indexed by seat and use the normalised rank utility.
    Ended { rewards: Vec<f64> },
}

/// Errors from advancing or applying a training action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrainingError {
    /// A surfaced decision had no legal candidate. This is an environment bug,
    /// not an instruction to interpret an empty list as a terminal state.
    EmptyActions { seat: usize },
    /// The authoritative engine refused the action.
    Act(String),
    /// The safety valve prevented an unbounded tick loop.
    TickLimit,
}

impl fmt::Display for TrainingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyActions { seat } => {
                write!(f, "seat {seat} has a decision but no legal actions")
            }
            Self::Act(e) => write!(f, "act refused: {e}"),
            Self::TickLimit => write!(f, "training tick limit reached"),
        }
    }
}

impl std::error::Error for TrainingError {}

/// A deterministic, headless environment over the real [`Match`] API.
pub struct TrainingEnv {
    m: Match,
    max_ticks: u32,
}

impl TrainingEnv {
    /// Construct a new match with the production ChaCha seed and quick-start it.
    /// Personas/decks are supplied by the existing engine setup rules.
    pub fn new_seeded(
        data: Arc<GameData>,
        rules: Arc<dyn CardRules>,
        members: &[RoomMember],
        seed: Seed256,
        mode: MatchMode,
        weights: ScoreWeights,
    ) -> Self {
        let mut m = Match::new_seeded(data, rules, members, seed, mode, weights);
        m.quick_start();
        Self {
            m,
            max_ticks: 4_000,
        }
    }

    /// Wrap an existing match. The caller controls whether setup has completed.
    pub fn from_match(m: Match) -> Self {
        Self {
            m,
            max_ticks: 4_000,
        }
    }

    /// Set the safety valve for one [`advance`](Self::advance) call.
    pub fn with_max_ticks(mut self, max_ticks: u32) -> Self {
        self.max_ticks = max_ticks.max(1);
        self
    }

    /// The authoritative match, useful for recording and checkpoints.
    pub fn match_ref(&self) -> &Match {
        &self.m
    }

    /// Mutable match access for clock and fixture acceptance. The environment
    /// still owns the engine; this does not expose hidden state to the actor.
    pub fn match_mut(&mut self) -> &mut Match {
        &mut self.m
    }

    /// The full world for a centralized critic. Do not pass this to an online actor.
    pub fn critic_world(&self) -> &World {
        self.m.world()
    }

    /// Is the underlying match finished?
    pub fn is_ended(&self) -> bool {
        self.m.ended()
    }

    /// Finish early, useful for capped training games.
    pub fn finish(&mut self) {
        self.m.finish();
    }

    /// Normalised terminal rank utility for every seat.
    pub fn terminal_rewards(&self) -> Vec<f64> {
        let st = self.m.state();
        (0..st.players.len())
            .map(|seat| eval::terminal_value(&st, seat))
            .collect()
    }

    /// Advance until the next seat decision, or the end of the game.
    pub fn advance(&mut self) -> Result<TrainingStep, TrainingError> {
        for _ in 0..self.max_ticks {
            if self.m.ended() {
                return Ok(TrainingStep::Ended {
                    rewards: self.terminal_rewards(),
                });
            }

            let st = self.m.state();
            for seat in 0..st.players.len() {
                if action::surface(&st, seat).is_none() {
                    continue;
                }
                let member = st.players[seat].member;
                let view = SeatView::from_match(&self.m, member);
                let actions = action::legal_actions_full(&view, seat);
                if actions.is_empty() {
                    return Err(TrainingError::EmptyActions { seat });
                }
                return Ok(TrainingStep::Decision(TrainingDecision {
                    seat,
                    view,
                    actions,
                }));
            }

            // Engine-driven seats continue through the same public policy as the
            // live host. A policy-controlled seat normally has bot/ai false and
            // is returned by the surface check above.
            if !crate::sim::pump_bots(&mut self.m) {
                self.m.tick(0.25);
            }
        }
        Err(TrainingError::TickLimit)
    }

    /// Apply one action from a previously returned decision.
    pub fn act(
        &mut self,
        decision: &TrainingDecision,
        action: &Action,
    ) -> Result<(), TrainingError> {
        let msg = action::to_net_message(action, &decision.view.state, decision.seat);
        self.m
            .act(decision.view.you, &msg)
            .map_err(|e| TrainingError::Act(format!("{e:?}")))?;
        // Some commands, notably END, are queued rather than immediately
        // changing the public surface. Advance the engine before the next
        // decision is observed so the same END cannot be returned forever.
        self.m.tick(0.25);
        Ok(())
    }
}
