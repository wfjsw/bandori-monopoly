//! The [`Simulator`] trait and the [`MatchSim`] driver over the public
//! [`Match`] API (`docs/BOT.md` §3.4).
//!
//! A fork is a real [`Match`] restored from the determinizer's save JSON.
//! Decisions are applied through the public `act` commands; the engine's own
//! heuristic bot (`ai.rs` / `aiAnswer`) plays every seat during rollout. The
//! searching seat is never auto-played during tree descent: its `ai` flag is
//! dropped so the engine parks at its decisions, and restored for the rollout
//! so the heuristic drives it too.

use std::sync::Arc;
use std::time::Duration;

use crate::clock::Instant;

use game_core::data::GameData;
use game_core::engine::{CardRules, HeuristicProvider, Match};
use game_core::net::NetMessage;
use game_core::state::{MatchState, stage};

use crate::action::{self, Action, Surface};
use crate::determinize::{DeterminizerRng, determinize_value};
use crate::eval;
use crate::model::LinearModel;
use crate::playbook::PlaybookSet;
use crate::view::{AiAnswer, SeatView};

/// Why a simulation step failed.
#[derive(Debug, Clone)]
pub enum SimError {
    Act(String),
    Determinize(crate::determinize::DeterminizeError),
}

impl std::fmt::Display for SimError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SimError::Act(e) => write!(f, "act refused: {e}"),
            SimError::Determinize(e) => write!(f, "determinize: {e}"),
        }
    }
}

impl std::error::Error for SimError {}

/// How far a rollout runs.
#[derive(Debug, Clone, Copy)]
pub struct Horizon {
    /// Stop once `state.round >= start_round + rounds` (or the game ends).
    pub rounds: u32,
}

/// What [`Simulator::advance`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Advance {
    /// The searching seat has a decision.
    Decision,
    /// The horizon was reached.
    Horizon,
    /// The game ended.
    Ended,
}

/// Target-independent simulation surface. The ISMCTS core only ever sees
/// this.
pub trait Simulator {
    type Fork;

    /// Sample a determinization of the root information set.
    fn determinize(&mut self, rng: &mut DeterminizerRng) -> Result<Self::Fork, SimError>;

    /// Abstracted legal actions for `seat` at the fork's current decision.
    /// Empty = heuristic-delegated (not a tree decision).
    fn legal_actions(&mut self, fork: &Self::Fork, seat: usize) -> Vec<Action>;

    /// Apply one abstracted action at the current decision.
    fn apply(
        &mut self,
        fork: &mut Self::Fork,
        seat: usize,
        action: &Action,
    ) -> Result<(), SimError>;

    /// Advance to the searching seat's next decision, the horizon, or the end.
    ///
    /// `intercept_seat` = true during tree descent: the seat's `ai` flag is
    /// off so the engine parks at its decisions. False during rollout: the
    /// seat is a bot and the heuristic plays it.
    fn advance(
        &mut self,
        fork: &mut Self::Fork,
        seat: usize,
        horizon: Horizon,
        intercept_seat: bool,
    ) -> Advance;

    /// Static evaluation for `seat`, normalised.
    fn evaluate(&self, fork: &Self::Fork, seat: usize) -> f64;

    /// The *simulation outcome* -- a separate statistic from [`Self::evaluate`]
    /// (Lanctot et al. CIG 2014): the terminal win / score when the rollout
    /// ended in a finished game, otherwise the cutoff value. Default: same as
    /// [`Self::evaluate`].
    fn simulation_value(&self, fork: &Self::Fork, seat: usize) -> f64 {
        self.evaluate(fork, seat)
    }

    /// Heuristic prior per action at the current decision, in `[0, 1]`
    /// (progressive bias, Chaslot et al. 2008). One call per node so the
    /// implementation can share the view work. Neutral `0.5` by default.
    fn action_priors(&self, fork: &Self::Fork, seat: usize, actions: &[Action]) -> Vec<f64> {
        let _ = (fork, seat);
        vec![0.5; actions.len()]
    }

    /// Information-set identity of the current decision.
    fn decision_key(&self, fork: &Self::Fork, seat: usize) -> u64;
}

/// [`Simulator`] over the engine's public [`Match`] API.
pub struct MatchSim {
    pub data: Arc<GameData>,
    pub rules: Arc<dyn CardRules>,
    /// The root view -- the determinizer's only input.
    pub root: SeatView,
    /// The searching seat's player index.
    pub seat: usize,
    /// The searching seat's member id (`act` takes a member).
    pub member: i32,
    /// Safety valve on `tick` steps inside one `advance`.
    pub max_ticks: u32,
    /// Per-request wall-clock deadline for tree descent and rollout.
    pub deadline: Option<Instant>,
    /// Answer-provider mode (`docs/BOT.md` §3.2): during the rollout every
    /// prompt is answered inline by [`HeuristicProvider`] instead of halting
    /// the routine and replaying it, so a routine runs once rather than once
    /// per prompt. The tree descent keeps the halt/replay path for the prompts
    /// the tree branches on (they must surface as `Advance::Decision`); the
    /// old path is behind this flag for comparison. Default on.
    pub inline: bool,
    pub model: Option<LinearModel>,
    pub model_weight: f64,
    pub playbook: Option<PlaybookSet>,
}

impl MatchSim {
    pub fn new(
        data: Arc<GameData>,
        rules: Arc<dyn CardRules>,
        root: SeatView,
        seat: usize,
        member: i32,
    ) -> Self {
        Self {
            data,
            rules,
            root,
            seat,
            member,
            max_ticks: 4_000,
            deadline: None,
            inline: true,
            model: None,
            model_weight: 0.5,
            playbook: None,
        }
    }

    /// Set the wall-clock deadline shared by descent and rollout.
    pub fn with_deadline(mut self, deadline: Option<Instant>) -> Self {
        self.deadline = deadline;
        self
    }

    /// Use a learned policy as a second prior during search.
    pub fn with_model(mut self, model: LinearModel, weight: f64) -> Self {
        self.model = Some(model);
        self.model_weight = weight.clamp(0.0, 1.0);
        self
    }

    /// Apply persona/card-combo preferences to the search prior.
    pub fn with_playbook(mut self, playbook: PlaybookSet) -> Self {
        self.playbook = Some(playbook);
        self
    }

    /// Compare against the pre-B2 halt/replay path.
    pub fn with_inline(mut self, inline: bool) -> Self {
        self.inline = inline;
        self
    }
}

impl Simulator for MatchSim {
    type Fork = Match;

    fn determinize(&mut self, rng: &mut DeterminizerRng) -> Result<Match, SimError> {
        // Materialise the fork in memory, then take the searching seat over:
        // its `ai` flag is dropped **before** `Match::restore_value`, so the
        // engine never auto-plays the seat (tree descent and rollout both
        // drive it explicitly). The flag lives in the public state, so this is
        // a documented edit of the sampled fork -- not of the view, and not of
        // the live match. Mid-prompt forks cannot be edited through
        // `world_mut` (it asserts no pending routine), which is why the flag
        // is set on the document rather than after restore. `restore_value`
        // skips the string round trip (`docs/BOT.md` B4).
        let (mut saved, _) = determinize_value(&self.root, self.data.as_ref(), rng)
            .map_err(SimError::Determinize)?;
        if let Some(players) = saved
            .get_mut("world")
            .and_then(|w| w.get_mut("st"))
            .and_then(|s| s.get_mut("players"))
            .and_then(|p| p.as_array_mut())
        {
            if let Some(p) = players.get_mut(self.seat) {
                p["ai"] = serde_json::Value::Bool(false);
            }
        }
        let mut m = Match::restore_value(self.data.clone(), self.rules.clone(), saved)
            .map_err(|e| SimError::Act(format!("{:?}", e)))?;
        m.set_simulation_mode(true);
        Ok(m)
    }

    fn legal_actions(&mut self, fork: &Match, seat: usize) -> Vec<Action> {
        if seat != self.seat {
            return Vec::new();
        }
        let st = fork.state();
        let hand = fork.hand_of(self.member);
        let extra = fork.view_extras_typed(self.member);
        let offerable: Vec<bool> = extra
            .playable
            .iter()
            .zip(&extra.ai_playable)
            .map(|(&p, &a)| p && a)
            .collect();
        action::legal_actions_with_cost(
            &self.data,
            &st,
            &hand,
            &offerable,
            &extra.estimated_cost,
            seat,
        )
    }

    fn apply(&mut self, fork: &mut Match, seat: usize, action: &Action) -> Result<(), SimError> {
        let st = fork.state();
        let msg = action::to_net_message(action, &st, seat);
        fork.act(self.member, &msg)
            .map_err(|e| SimError::Act(format!("{:?}", e)))
    }

    fn advance(
        &mut self,
        fork: &mut Match,
        seat: usize,
        horizon: Horizon,
        intercept_seat: bool,
    ) -> Advance {
        // Simulation mode (`docs/BOT.md` §3.2): during the rollout every
        // prompt is answered inline by the heuristic, so a routine runs once
        // instead of once per prompt. During tree descent the provider is off
        // -- a prompt the tree branches on must surface as `Advance::Decision`,
        // which is the halt/replay path. The old path is `inline = false`.
        let install = self.inline && !intercept_seat;
        if install {
            // Each seat's resolved `StrategyParams` (`docs/BOT.md` §3.8) so
            // the one-shot auction solver raises on the seat's step. Resolved
            // from public state only; an empty book is the default params,
            // which is the old behaviour exactly (`HeuristicProvider`'s doc).
            let st = fork.state();
            let params: Vec<game_core::strategy::StrategyParams> = (0..st.players.len())
                .map(|s| game_core::strategy::for_seat(&self.data, &st, s))
                .collect();
            fork.set_provider(Some(Box::new(HeuristicProvider::with_params(params))));
        }
        let r = self.advance_inner(fork, seat, horizon, intercept_seat);
        if install {
            fork.set_provider(None);
        }
        r
    }

    fn evaluate(&self, fork: &Match, seat: usize) -> f64 {
        eval::relative_worth(&self.data, &fork.state(), seat)
    }

    /// Terminal win / score when the rollout finished the game, else the
    /// cutoff value (`docs/BOT-RESEARCH` #3: keep the two statistics apart).
    fn simulation_value(&self, fork: &Match, seat: usize) -> f64 {
        if fork.ended() {
            return eval::terminal_value(&fork.state(), seat);
        }
        eval::relative_worth(&self.data, &fork.state(), seat)
    }

    fn action_priors(&self, fork: &Match, seat: usize, actions: &[Action]) -> Vec<f64> {
        if seat != self.seat {
            return vec![0.5; actions.len()];
        }
        let st = fork.state();
        let hand = fork.hand_of(self.member);
        let extra = fork.view_extras_typed(self.member);
        let ai_answer = extra.ai_answer.map(|a| AiAnswer {
            answer: a.answer,
            picked: a.picked,
            worth: a.worth,
        });
        let mut priors = action::action_priors(
            &self.data,
            &st,
            &hand,
            &extra.estimated_cost,
            ai_answer.as_ref(),
            seat,
            actions,
        );
        let view = (self.model.is_some() || self.playbook.is_some())
            .then(|| SeatView::from_match(fork, self.member));
        if let (Some(playbook), Some(view)) = (&self.playbook, view.as_ref()) {
            for (prior, weight) in priors.iter_mut().zip(playbook.priors(view, actions)) {
                *prior *= weight;
            }
            let total: f64 = priors.iter().sum();
            if total > 0.0 && total.is_finite() {
                for prior in &mut priors {
                    *prior /= total;
                }
            }
        }
        if let Some(model) = &self.model {
            let probabilities = model.probabilities_with_prior(
                view.as_ref().expect("model view"),
                seat,
                actions,
                Some(&priors),
            );
            return priors
                .iter()
                .zip(probabilities)
                .map(|(prior, probability)| {
                    (1.0 - self.model_weight) * prior + self.model_weight * probability
                })
                .collect();
        }
        priors
    }

    fn decision_key(&self, fork: &Match, seat: usize) -> u64 {
        let _ = seat;
        SeatView::from_match(fork, self.member).decision_key()
    }
}

impl MatchSim {
    /// [`Simulator::advance`] without the provider install -- see that method.
    fn advance_inner(
        &mut self,
        fork: &mut Match,
        seat: usize,
        horizon: Horizon,
        intercept_seat: bool,
    ) -> Advance {
        let start_round = fork.state().round.max(0) as u32;
        // After the heuristic answers `end`, the engine leaves `step == 结束`
        // and `turn == seat` until `NextTurn` runs -- the surface looks live
        // but the turn is over. Suppress it until the state moves on.
        let mut turn_ended = false;
        let mut ticks = 0u32;
        // Consecutive prompts where neither the heuristic nor the fallback
        // answer was accepted. A stale surface (an auction whose live minimum
        // moved under us, say) used to spin here up to `max_ticks` -- and each
        // tick lets the other seats' bots bid, making the surface staler
        // (the 58 ms/rollout regression in `docs/BOT.md` B4/B5).
        let mut refused_prompts = 0u32;
        loop {
            if fork.ended() {
                return Advance::Ended;
            }
            if self
                .deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
            {
                return Advance::Horizon;
            }
            // Cheap probe: no `MatchState` clone on the non-surface ticks.
            let probe = fork.surface_probe(self.member);
            if probe.round.max(0) as u32 >= start_round + horizon.rounds {
                return Advance::Horizon;
            }
            // The searching seat is never auto-played (`ai = false` in the
            // fork), so every decision of its is handled here: returned to
            // the tree in descent, answered by the heuristic in rollout.
            if probe.prompt_waiting {
                let st = fork.state();
                let searchable = matches!(
                    action::surface(&st, seat),
                    Some(Surface::Prompt(ref p)) if action::searchable_prompt(p)
                );
                if searchable && intercept_seat {
                    return Advance::Decision;
                }
                let msg = heuristic_message_with(&self.data, fork, self.member, &st);
                let ok = fork.act(self.member, &msg).is_ok();
                let ok = ok
                    || fork
                        .act(
                            self.member,
                            &NetMessage {
                                act: "answer".into(),
                                prompt: st.prompt.id,
                                value: st.prompt.fallback,
                                ..Default::default()
                            },
                        )
                        .is_ok();
                if ok {
                    refused_prompts = 0;
                    continue;
                }
                // Both answers refused. One more tick is fair (the clock has
                // to move); two refusals on the bounce mean the surface is
                // not answerable and the rollout ends here.
                refused_prompts += 1;
                if refused_prompts >= 2 {
                    return Advance::Horizon;
                }
            }
            if !turn_ended && probe.turn_surface {
                let st = fork.state();
                let acts = self.legal_actions(fork, seat);
                if !acts.is_empty() && intercept_seat {
                    return Advance::Decision;
                }
                // Rollout (or heuristic-delegated surface): the engine's
                // own turn policy -- buy / build / discard / end, or roll.
                let msg = heuristic_message_with(&self.data, fork, self.member, &st);
                let is_end = msg.act == "end";
                if fork.act(self.member, &msg).is_err() {
                    // A refused roll (main move already spent) falls
                    // through to `end`.
                    let _ = fork.act(self.member, &NetMessage::act("end"));
                    turn_ended = true;
                } else if is_end {
                    turn_ended = true;
                }
                continue;
            }
            if turn_ended {
                // Clear the latch once the state has moved on.
                if probe.turn != seat as i32
                    || (probe.step != stage::END && probe.step != stage::NONE)
                    || probe.prompt_id > 0
                {
                    turn_ended = false;
                }
            }
            ticks += 1;
            if ticks > self.max_ticks {
                return Advance::Horizon;
            }
            fork.tick(0.25);
        }
    }
}

/// Map the engine's `aiAnswer` at a prompt onto an abstracted action. `seat`
/// is the answering player index (the auction rules need it).
pub fn ai_answer_to_action(st: &MatchState, a: &AiAnswer, seat: usize) -> Option<Action> {
    let p = &st.prompt;
    match p.kind.as_str() {
        "auction" => {
            // The engine refuses any positive bid from the current top
            // bidder (`err.already_top_bid`) and anything under `bid + 100`
            // (`err.bid_min`). A stale `aiAnswer.worth` that re-bids our own
            // bid or underbids the live minimum is a guaranteed refusal -- and
            // a refused answer lets the other seats' bots raise on the next
            // tick, so the state goes stale and the loop spins (B4 regression
            // triage 2026-10-07). Pass unless the heuristic's ceiling is a
            // *legal raise* from a seat that is not already on top.
            if p.bidder == seat as i32 {
                return Some(Action::Bid { amount: -1 });
            }
            if a.worth > p.bid && a.worth > 0 {
                let min = if p.bid <= 0 { 100 } else { p.bid + 100 };
                let amount = (a.worth.max(min) / 100 * 100).max(min);
                Some(Action::Bid { amount })
            } else {
                Some(Action::Bid { amount: -1 })
            }
        }
        "mortgage" => Some(Action::Mortgage {
            tiles: a.picked.iter().filter_map(|s| s.parse().ok()).collect(),
        }),
        "pick" => Some(Action::Pick {
            index: a.answer.max(0),
        }),
        "tile" => Some(Action::Pick {
            index: a.answer.max(0),
        }),
        "choice" => {
            if p.title.key.as_ref() == "ask.counteract.title" {
                // Counteract surface (`action.rs`): the offered card lives on
                // the option label, not on `MatchPrompt::card` (the answered link).
                Some(crate::action::counteract_action(p, a.answer))
            } else {
                Some(Action::Answer {
                    index: a.answer.max(0),
                })
            }
        }
        "multi" => {
            // The answer is the bitmask itself; `Action::Answer` carries it as
            // `value`. Clamp negatives to the valid fallback mask so the
            // mapped action is never an invalid answer.
            let bits = if a.answer < 0 { p.fallback } else { a.answer };
            Some(Action::Answer { index: bits })
        }
        _ => None,
    }
}

/// The heuristic command at the current decision, as a public `act` message.
/// Prompts use the engine's `aiAnswer`; the turn surface uses the `ai_step`
/// order (end at 结束; roll at 运营). Buy / build ride settle `aiAnswer`.
///
/// View-only: the bot service's fallback path works from the frame it was
/// sent, with no [`Match`] to re-ask (`docs/BOT.md` §1).
pub fn heuristic_message_view(_data: &GameData, view: &SeatView) -> NetMessage {
    let st = &view.state;
    let player_id = view.player_id;
    if st.prompt.id > 0 && st.prompt.waiting(player_id) {
        if let Some(ans) = &view.ai_answer {
            if let Some(action) = ai_answer_to_action(st, ans, player_id.max(0) as usize) {
                return action::to_net_message(&action, st, player_id.max(0) as usize);
            }
        }
        return NetMessage {
            act: "answer".into(),
            prompt: st.prompt.id,
            value: st.prompt.fallback,
            ..Default::default()
        };
    }
    // Turn surface, ported from `ai_step` / autopilot.ts `turn` (standard).
    let me = player_id.max(0) as usize;
    // Blocking over the hand limit: `end` is refused (`err.over_hand`) until
    // the hand is down to the limit -- `ai_step`'s discard branch. A
    // 「可超过上限」 excess is not blocking, so the seat ends and keeps it.
    let hand = &view.hand;
    if st
        .players
        .get(me)
        .is_some_and(|p| p.over_hand_blocking(hand.len()))
    {
        if let Some(c) = hand.first() {
            return NetMessage {
                act: "discard".into(),
                card: c.clone(),
                ..Default::default()
            };
        }
    }
    if st.step == stage::OPS {
        // `end` only where the engine accepts it (`cant_act`'s end branch).
        // The public `skip_move` re-derives from the layer counters and can disagree
        // with the gate (uncancellable / mid-turn timed layer / off-board layer) -- trusting it
        // sent `end` into `err.roll_first` and stalled the seat (bot_cpu §6).
        // A/B: `BOT_STRENGTH_AB_NO_GATES` restores the old skip_move test.
        if action::ab_on("BOT_STRENGTH_AB_NO_GATES") {
            if st.skip_move {
                return NetMessage::act("end");
            }
            return NetMessage::act("roll");
        }
        if st.can_end_here && !st.can_roll_here {
            return NetMessage::act("end");
        }
        return NetMessage::act("roll");
    }
    if st.step == stage::END {
        // Buy / build happen only at a settle Ask (prompt path above). The END
        // turn surface is end; over-hand discard is handled above.
        return NetMessage::act("end");
    }
    NetMessage::act("end")
}

/// The policy over a forked [`Match`] ([`crate::policy::act_for`]) -- the
/// single implementation the server, the client 托管 and the rollouts share.
/// A prompt for the seat is answered from the same `ai_*` choice functions the
/// prompt-open fill runs; the turn surface is the policy itself (redeem / play
/// / skill / roll / end / discard).
///
/// Rollout hot path: no `SeatView`, no `view_extras` JSON. `BOT_STRENGTH_AB_NO_GATES`
/// keeps its old bare roll/end turn surface for A/B runs.
pub fn heuristic_message_with(
    _data: &GameData,
    fork: &mut Match,
    member: i32,
    st: &MatchState,
) -> NetMessage {
    let player_id = st.player_of(member);
    if st.prompt.id > 0 && st.prompt.waiting(player_id) {
        if let Some(msg) = crate::policy::act_for(fork, member) {
            return msg;
        }
        return NetMessage {
            act: "answer".into(),
            prompt: st.prompt.id,
            value: st.prompt.fallback,
            ..Default::default()
        };
    }
    if action::ab_on("BOT_STRENGTH_AB_NO_GATES") {
        if st.skip_move {
            return NetMessage::act("end");
        }
        return NetMessage::act("roll");
    }
    crate::policy::act_for(fork, member).unwrap_or_else(|| NetMessage::act("end"))
}

/// Drive a live (or forked) [`Match`] to the searching seat's next decision.
/// The seat is left for the caller (the search itself); **every other seat is
/// a bot** and is pumped here with [`crate::policy::act_for`], since the engine
/// decides for nobody (`docs/BOT-DRIVE.md`). Returns false when the game ended
/// first.
pub fn next_decision(m: &mut Match, member: i32, max_ticks: u32) -> bool {
    let player_id = m.state().player_of(member);
    for _ in 0..max_ticks {
        if m.ended() {
            return false;
        }
        let st = m.state();
        if st.prompt.id > 0 && st.prompt.waiting(player_id) {
            return true;
        }
        if st.phase == "play" && !st.busy {
            let my_turn = st.turn == player_id;
            if my_turn && matches!(st.step, s if s == stage::OPS || s == stage::END) {
                return true;
            }
        }
        if !pump_bots_except(m, Some(member)) {
            m.tick(0.25);
        }
    }
    false
}

/// Give every machine-driven seat that has a decision its policy command --
/// what a host does between ticks, since the engine decides for nobody
/// (`docs/BOT-DRIVE.md`). A harness that only ticks is not a host. Returns
/// whether any command applied.
///
/// Covers a bot seat and a machine-held human (`ai`: 托管 takeover, disconnect,
/// or a legacy replay re-arming an engine-driven seat).
pub fn pump_bots(m: &mut Match) -> bool {
    pump_bots_except(m, None)
}

/// [`pump_bots`] skipping one member (the seat its caller drives itself).
pub fn pump_bots_except(m: &mut Match, skip: Option<i32>) -> bool {
    let seats: Vec<i32> = m
        .state()
        .players
        .iter()
        .filter(|p| (p.bot || p.ai) && !p.bankrupt && !p.left && Some(p.member) != skip)
        .map(|p| p.member)
        .collect();
    let mut acted = false;
    for seat in seats {
        let st = m.state();
        let me = st.player_of(seat);
        let asked = st.prompt.id > 0 && st.prompt.waiting(me);
        // Off its turn and unasked, the seat has nothing to do.
        if !asked && (st.phase != "play" || st.busy || st.vote.id > 0 || st.turn != me) {
            continue;
        }
        if let Some(cmd) = crate::policy::act_for(m, seat) {
            match m.act(seat, &cmd) {
                Ok(()) => acted = true,
                Err(e) => {
                    let st = m.state();
                    eprintln!(
                        "PUMPREFUSED seat={seat} act={} msg={:?} turn={} roller={} step={} skip={} roll={} end={}",
                        cmd.act,
                        e.key(),
                        st.turn,
                        st.roller,
                        st.step,
                        st.skip_move,
                        st.can_roll_here,
                        st.can_end_here
                    );
                }
            }
        }
    }
    acted
}

/// Wall-clock budget for one decision.
pub fn budget_ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// A cheap deadline for the anytime search.
pub struct Deadline(Instant);

impl Deadline {
    pub fn after(d: Duration) -> Self {
        Self(Instant::now() + d)
    }
    pub fn passed(&self) -> bool {
        Instant::now() >= self.0
    }
}
