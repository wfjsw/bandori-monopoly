//! Real-rules multiplayer strength benchmark.
//!
//! Every seat is driven through the public `bot-service` interface: Standard
//! uses `act`, Advanced uses `decide`, and Model uses a local `LinearModel`
//! over the same legal candidates. Matches use the native rules loaded by
//! `Ctx::load`, `Match::new_seeded`, and `Seed256`; no network is needed.
//!
//! Model evaluation measures full-game outcomes under fixed seeds. It is not
//! training accuracy: agreeing with recorded teacher actions does not by itself
//! establish playing strength, and a full-game result does not measure action
//! agreement on the training set.
//!
//! Quick smoke test:
//!
//! ```
//! cargo run -p bot-service --release --example strength -- \
//!     --games 1 --players 2,3,4,5 --max-rounds 20 --budget-ms 10 --json
//! ```
//!
//! `mean_rank`, `win_rate`, and `mean_score` are averaged over all seats in
//! each game (and then over games in the summary). With one model, every seat
//! uses that model, so `win_rate` is the fraction of seats finishing first. With
//! `--models candidate,old1,old2`, model 0 is the candidate and occupies seat
//! `game % players`; the other seats rotate through the historical models.
//! `by_model` reports per-seat model outcomes and preserves each model's path.
//! `search_fallbacks` counts Advanced non-trivial decisions answered
//! heuristically; `heuristic_decisions` also includes the service's delegated
//! and trivial decisions. Model decisions leave both counters at zero.

use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use bot_core::{action, DeterminizerRng, LinearModel};
use bot_service::{
    act_request, bot_action, decide_request, handle, BotAnswer, BotSeatView, Ctx, SearchOpts,
};
use game_core::engine::Match;
use game_core::net::RoomMember;
use game_core::rng::Seed256;
use game_core::scoring::ScoreWeights;
use game_core::state::{stage, BotMentality};
use game_core::MatchMode;
use serde::Serialize;
use serde_json::{json, Value};

const MAX_STEPS: u64 = 200_000;

#[derive(Clone, Copy)]
enum Policy {
    Standard,
    Advanced,
    Model,
    ModelSearch,
}

impl Policy {
    fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Advanced => "advanced",
            Self::Model => "model",
            Self::ModelSearch => "model_search",
        }
    }
}

struct Opts {
    players: Vec<i32>,
    games: u64,
    max_rounds: i32,
    max_steps: u64,
    budget_ms: u64,
    timeout_ms: u64,
    seed: u64,
    threads: usize,
    policy: Policy,
    opponent_policy: Policy,
    model: Option<PathBuf>,
    models: Vec<PathBuf>,
    model_weight: f64,
    playbook: Option<PathBuf>,
    high_value_only: bool,
    sample: bool,
    json: bool,
    data: PathBuf,
    rules: PathBuf,
}

fn usage() -> &'static str {
    "usage: cargo run -p bot-service --release --example strength -- \
     [--players 2,3,4,5,6,7,8,9,10] [--games N] [--max-rounds N] [--max-steps N] \
     [--budget-ms N] [--timeout-ms N] [--seed N] [--threads N] [--policy standard|advanced|model] \
     [--opponent-policy standard|advanced|model] [--model PATH] [--models a,b] [--model-weight F] [--sample] \
     [--json] [--data PATH] [--rules PATH]"
}

fn parse_players(s: &str) -> Result<Vec<i32>, String> {
    let mut players = s
        .split(',')
        .map(|part| {
            let n = part
                .trim()
                .parse::<i32>()
                .map_err(|_| format!("invalid player count {part:?}"))?;
            if !(2..=10).contains(&n) {
                return Err(format!("players must be between 2 and 10, got {n}"));
            }
            Ok(n)
        })
        .collect::<Result<Vec<_>, String>>()?;
    if players.is_empty() {
        return Err("--players must contain at least one count".into());
    }
    players.sort_unstable();
    players.dedup();
    Ok(players)
}

fn parse_opts() -> Result<Opts, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut opts = Opts {
        players: (2..=10).collect(),
        games: 8,
        max_rounds: 200,
        max_steps: MAX_STEPS,
        budget_ms: 200,
        timeout_ms: 3000,
        seed: 1,
        threads: 1,
        policy: Policy::Advanced,
        opponent_policy: Policy::Model,
        model: None,
        models: Vec::new(),
        model_weight: 0.5,
        playbook: None,
        high_value_only: false,
        sample: false,
        json: false,
        data: PathBuf::from("data"),
        rules: PathBuf::from("dist/cards"),
    };
    let mut i = 0;
    while i < args.len() {
        let name = args[i].as_str();
        if name == "--json" {
            opts.json = true;
            i += 1;
            continue;
        }
        if name == "--sample" {
            opts.sample = true;
            i += 1;
            continue;
        }
        if name == "--high-value-only" {
            opts.high_value_only = true;
            i += 1;
            continue;
        }
        if name == "--help" {
            println!("{}", usage());
            std::process::exit(0);
        }
        let value = args
            .get(i + 1)
            .ok_or_else(|| format!("missing value for {name}"))?;
        match name {
            "--players" => opts.players = parse_players(value)?,
            "--games" => {
                opts.games = value
                    .parse()
                    .map_err(|_| format!("invalid --games value {value:?}"))?;
                if opts.games == 0 {
                    return Err("--games must be positive".into());
                }
            }
            "--max-rounds" => {
                opts.max_rounds = value
                    .parse()
                    .map_err(|_| format!("invalid --max-rounds value {value:?}"))?;
                if opts.max_rounds <= 0 {
                    return Err("--max-rounds must be positive".into());
                }
            }
            "--max-steps" => {
                opts.max_steps = value
                    .parse()
                    .map_err(|_| format!("invalid --max-steps value {value:?}"))?;
                if opts.max_steps == 0 {
                    return Err("--max-steps must be positive".into());
                }
            }
            "--budget-ms" => {
                opts.budget_ms = value
                    .parse()
                    .map_err(|_| format!("invalid --budget-ms value {value:?}"))?;
                if opts.budget_ms == 0 {
                    return Err("--budget-ms must be positive".into());
                }
            }
            "--timeout-ms" => {
                opts.timeout_ms = value
                    .parse()
                    .map_err(|_| format!("invalid --timeout-ms value {value:?}"))?;
            }
            "--seed" => {
                opts.seed = value
                    .parse()
                    .map_err(|_| format!("invalid --seed value {value:?}"))?;
            }
            "--threads" => {
                opts.threads = value
                    .parse()
                    .map_err(|_| format!("invalid --threads value {value:?}"))?;
                if opts.threads == 0 {
                    return Err("--threads must be positive".into());
                }
            }
            "--policy" => {
                opts.policy = match value.as_str() {
                    "standard" => Policy::Standard,
                    "advanced" => Policy::Advanced,
                    "model" => Policy::Model,
                    "model_search" => Policy::ModelSearch,
                    _ => {
                        return Err(
                            "--policy must be standard, advanced, model, or model_search".into(),
                        );
                    }
                };
            }
            "--opponent-policy" => {
                opts.opponent_policy = match value.as_str() {
                    "standard" => Policy::Standard,
                    "advanced" => Policy::Advanced,
                    "model" => Policy::Model,
                    _ => {
                        return Err("--opponent-policy must be standard, advanced, or model".into());
                    }
                };
            }
            "--model" => opts.model = Some(PathBuf::from(value)),
            "--playbook" => opts.playbook = Some(PathBuf::from(value)),
            "--model-weight" => {
                opts.model_weight = value
                    .parse()
                    .map_err(|_| format!("invalid --model-weight value {value:?}"))?;
            }
            "--models" => {
                opts.models = value
                    .split(',')
                    .map(|s| PathBuf::from(s.trim()))
                    .filter(|p| !p.as_os_str().is_empty())
                    .collect();
            }
            "--data" => opts.data = PathBuf::from(value),
            "--rules" => opts.rules = PathBuf::from(value),
            _ => return Err(format!("unknown option {name:?}")),
        }
        i += 2;
    }
    Ok(opts)
}

/// The exact frame the server sends (`rules-worker`'s `view` op).
fn view_frame(m: &Match, member: i32) -> Value {
    let st = m.state();
    let player_id = st.player_of(member);
    let extra = m.view_extras(member);
    let (played, cards_played) = m.played_context();
    json!({
        "state": st,
        "hand": m.hand_of(member),
        "handNotes": m.hand_notes_of(member),
        "draw": m.draw_of(member),
        "you": member,
        "playerId": player_id,
        "played": played,
        "cardsPlayed": cards_played,
        "aiAnswer": extra.get("aiAnswer").cloned().unwrap_or(Value::Null),
        "playable": extra.get("playable").cloned().unwrap_or(Value::Null),
        "aiPlayable": extra.get("aiPlayable").cloned().unwrap_or(Value::Null),
        "estCost": extra.get("estCost").cloned().unwrap_or(Value::Null),
        "skills": extra.get("skills").cloned().unwrap_or(Value::Null),
    })
}

fn at_decision(m: &Match, member: i32) -> bool {
    let st = m.state();
    if st.phase != "play" {
        return false;
    }
    let me = st.player_of(member);
    if st.prompt.id > 0 {
        return st.prompt.waiting(me);
    }
    !st.busy && st.turn == me && (st.step == stage::OPS || st.step == stage::END)
}

fn game_seed(seed: u64, game: u64) -> Seed256 {
    let mut key = [0u8; 32];
    key[..8].copy_from_slice(&seed.to_le_bytes());
    key[8..16].copy_from_slice(&game.to_le_bytes());
    Seed256(key)
}

#[derive(Serialize)]
struct ModelStats {
    model: usize,
    model_path: String,
    seats: usize,
    mean_rank: Option<f64>,
    win_rate: Option<f64>,
    mean_score: Option<f64>,
}

#[derive(Default)]
struct ClockTiming {
    budget_ms: Vec<u64>,
    free_ms: Vec<u64>,
    recovery_ms: Vec<u64>,
}

#[derive(Serialize)]
struct ClockStats {
    responses: u64,
    budget_ms: Option<f64>,
    free_ms: Option<f64>,
    recovery_ms: Option<f64>,
    min_budget_ms: Option<u64>,
    max_budget_ms: Option<u64>,
    min_free_ms: Option<u64>,
    max_free_ms: Option<u64>,
    min_recovery_ms: Option<u64>,
    max_recovery_ms: Option<u64>,
}

fn clock_stats(t: &ClockTiming) -> ClockStats {
    let mean = |values: &[u64]| {
        (!values.is_empty()).then(|| values.iter().sum::<u64>() as f64 / values.len() as f64)
    };
    let min = |values: &[u64]| values.iter().copied().min();
    let max = |values: &[u64]| values.iter().copied().max();
    ClockStats {
        responses: t.budget_ms.len() as u64,
        budget_ms: mean(&t.budget_ms),
        free_ms: mean(&t.free_ms),
        recovery_ms: mean(&t.recovery_ms),
        min_budget_ms: min(&t.budget_ms),
        max_budget_ms: max(&t.budget_ms),
        min_free_ms: min(&t.free_ms),
        max_free_ms: max(&t.free_ms),
        min_recovery_ms: min(&t.recovery_ms),
        max_recovery_ms: max(&t.recovery_ms),
    }
}

#[derive(Default)]
struct PolicyTiming {
    decisions: u64,
    timeouts: u64,
    over_3s_decisions: u64,
    latencies: Vec<f64>,
    clock: ClockTiming,
}

#[derive(Serialize)]
struct PolicyStats {
    policy: String,
    decisions: u64,
    timeouts: u64,
    mean_decision_latency_ms: f64,
    p95_decision_latency_ms: f64,
    max_decision_latency_ms: f64,
    over_3s_decisions: u64,
    clock: ClockStats,
    #[serde(skip)]
    clock_samples: ClockTiming,
    #[serde(skip)]
    latency_samples: Vec<f64>,
}

fn policy_stats(timing: BTreeMap<String, PolicyTiming>) -> Vec<PolicyStats> {
    timing
        .into_iter()
        .map(|(policy, t)| {
            let n = t.latencies.len() as f64;
            PolicyStats {
                policy,
                decisions: t.decisions,
                timeouts: t.timeouts,
                mean_decision_latency_ms: if n == 0.0 {
                    0.0
                } else {
                    t.latencies.iter().sum::<f64>() / n
                },
                p95_decision_latency_ms: percentile95(&t.latencies).unwrap_or(0.0),
                max_decision_latency_ms: t.latencies.iter().copied().fold(0.0, f64::max),
                over_3s_decisions: t.over_3s_decisions,
                clock: clock_stats(&t.clock),
                clock_samples: t.clock,
                latency_samples: t.latencies,
            }
        })
        .collect()
}

#[derive(Serialize)]
struct SlowDecision {
    seed: String,
    step: u64,
    seat: usize,
    action_count: usize,
    elapsed_ms: f64,
}

#[derive(Serialize)]
struct GameResult {
    players: usize,
    seed: String,
    policy: String,
    rounds: i32,
    end_reason: String,
    engine_end_reason: String,
    mean_rank: f64,
    win_rate: f64,
    mean_score: f64,
    by_model: Vec<ModelStats>,
    by_policy: Vec<PolicyStats>,
    decisions: u64,
    search_iterations: u64,
    heuristic_decisions: u64,
    search_fallbacks: u64,
    illegal_actions: u64,
    service_errors: u64,
    service_timeouts: u64,
    fallback_refusals: u64,
    mean_decision_latency_ms: f64,
    p95_decision_latency_ms: f64,
    max_decision_latency_ms: f64,
    over_3s_decisions: u64,
    slow_decisions: Vec<SlowDecision>,
    #[serde(skip)]
    latency_samples: Vec<f64>,
    errors: Vec<String>,
}

#[derive(Serialize)]
struct Summary {
    games: usize,
    mean_rank: Option<f64>,
    win_rate: Option<f64>,
    mean_score: Option<f64>,
    mean_rounds: Option<f64>,
    by_policy: Vec<PolicyStats>,
    decisions: u64,
    search_iterations: u64,
    heuristic_decisions: u64,
    search_fallbacks: u64,
    illegal_actions: u64,
    service_errors: u64,
    service_timeouts: u64,
    fallback_refusals: u64,
    mean_decision_latency_ms: Option<f64>,
    p95_decision_latency_ms: Option<f64>,
    over_3s_decisions: u64,
}

#[derive(Serialize)]
struct PlayerResult {
    players: usize,
    policy: String,
    games: Vec<GameResult>,
    errors: Vec<String>,
    by_model: Vec<ModelStats>,
    summary: Summary,
}

#[derive(Serialize)]
struct Report {
    backend: &'static str,
    ruleset: String,
    policy: String,
    opponent_policy: String,
    budget_ms: u64,
    timeout_ms: u64,
    seed: u64,
    threads: usize,
    max_rounds: i32,
    results: Vec<PlayerResult>,
}

fn request_with_timeout(ctx: &Arc<Ctx>, request: Value, timeout_ms: u64) -> Result<Value, String> {
    if timeout_ms == 0 {
        return Ok(handle(ctx, request));
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = ctx.clone();
    thread::spawn(move || {
        let _ = tx.send(handle(&worker, request));
    });
    rx.recv_timeout(Duration::from_millis(timeout_ms))
        .map_err(|_| "service timeout".to_string())
}

fn push_error(errors: &mut Vec<String>, error: String) {
    // Keep JSON usable even when a malformed surface is retried many times.
    if errors.len() < 8 {
        errors.push(error);
    }
}

fn model_paths(opts: &Opts) -> Vec<PathBuf> {
    if opts.models.is_empty() {
        opts.model.iter().cloned().collect()
    } else {
        opts.models.clone()
    }
}

fn assign_models(model_count: usize, players: usize, game: u64) -> Vec<usize> {
    debug_assert!(model_count > 0);
    if model_count == 1 {
        return vec![0; players];
    }

    let candidate_seat = (game % players as u64) as usize;
    let opponent_count = model_count - 1;
    let rotation = (game % opponent_count as u64) as usize;
    let mut opponent_seat = 0;
    (0..players)
        .map(|seat| {
            if seat == candidate_seat {
                0
            } else {
                let model = 1 + (opponent_seat + rotation) % opponent_count;
                opponent_seat += 1;
                model
            }
        })
        .collect()
}

fn seat_policy(opts: &Opts, seat_models: &[usize], seat: usize) -> Policy {
    if !matches!(opts.policy, Policy::Model | Policy::ModelSearch) {
        return opts.policy;
    }
    if matches!(opts.opponent_policy, Policy::Model) || seat_models[seat] == 0 {
        opts.policy
    } else {
        opts.opponent_policy
    }
}

fn make_model_stats(
    model: usize,
    model_path: &PathBuf,
    seats: usize,
    rank_sum: f64,
    wins: f64,
    score_sum: f64,
) -> ModelStats {
    let n = seats as f64;
    ModelStats {
        model,
        model_path: model_path.display().to_string(),
        seats,
        mean_rank: (seats > 0).then(|| rank_sum / n),
        win_rate: (seats > 0).then(|| wins / n),
        mean_score: (seats > 0).then(|| score_sum / n),
    }
}

fn summarize_by_model(games: &[GameResult], model_paths: &[PathBuf]) -> Vec<ModelStats> {
    model_paths
        .iter()
        .enumerate()
        .map(|(model, path)| {
            let mut seats = 0;
            let mut rank_sum = 0.0;
            let mut wins = 0.0;
            let mut score_sum = 0.0;
            for game in games {
                let stats = &game.by_model[model];
                let n = stats.seats as f64;
                seats += stats.seats;
                rank_sum += stats.mean_rank.unwrap_or(0.0) * n;
                wins += stats.win_rate.unwrap_or(0.0) * n;
                score_sum += stats.mean_score.unwrap_or(0.0) * n;
            }
            make_model_stats(model, path, seats, rank_sum, wins, score_sum)
        })
        .collect()
}

fn percentile95(samples: &[f64]) -> Option<f64> {
    if samples.is_empty() {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let index = ((sorted.len() as f64 * 0.95).ceil() as usize).saturating_sub(1);
    Some(sorted[index.min(sorted.len() - 1)])
}

fn aggregate_policy_stats(games: &[GameResult]) -> Vec<PolicyStats> {
    let mut timing = BTreeMap::<String, PolicyTiming>::new();
    for game in games {
        for stats in &game.by_policy {
            let t = timing.entry(stats.policy.clone()).or_default();
            t.decisions += stats.decisions;
            t.timeouts += stats.timeouts;
            t.over_3s_decisions += stats.over_3s_decisions;
            t.latencies.extend_from_slice(&stats.latency_samples);
            t.clock
                .budget_ms
                .extend_from_slice(&stats.clock_samples.budget_ms);
            t.clock
                .free_ms
                .extend_from_slice(&stats.clock_samples.free_ms);
            t.clock
                .recovery_ms
                .extend_from_slice(&stats.clock_samples.recovery_ms);
        }
    }
    policy_stats(timing)
}

fn summarize(games: &[GameResult]) -> Summary {
    let n = games.len() as f64;
    let sum = |f: fn(&GameResult) -> f64| games.iter().map(f).sum::<f64>();
    let decisions = games.iter().map(|g| g.decisions).sum();
    let latencies = games
        .iter()
        .map(|g| g.mean_decision_latency_ms * g.decisions as f64)
        .sum::<f64>();
    let latency_samples: Vec<f64> = games
        .iter()
        .flat_map(|g| g.latency_samples.iter().copied())
        .collect();
    let p95_decision_latency_ms = percentile95(&latency_samples);
    Summary {
        games: games.len(),
        mean_rank: (!games.is_empty()).then(|| sum(|g| g.mean_rank) / n),
        win_rate: (!games.is_empty()).then(|| sum(|g| g.win_rate) / n),
        mean_score: (!games.is_empty()).then(|| sum(|g| g.mean_score) / n),
        mean_rounds: (!games.is_empty()).then(|| sum(|g| g.rounds as f64) / n),
        by_policy: aggregate_policy_stats(games),
        decisions,
        search_iterations: games.iter().map(|g| g.search_iterations).sum(),
        heuristic_decisions: games.iter().map(|g| g.heuristic_decisions).sum(),
        search_fallbacks: games.iter().map(|g| g.search_fallbacks).sum(),
        illegal_actions: games.iter().map(|g| g.illegal_actions).sum(),
        service_errors: games.iter().map(|g| g.service_errors).sum(),
        service_timeouts: games.iter().map(|g| g.service_timeouts).sum(),
        fallback_refusals: games.iter().map(|g| g.fallback_refusals).sum(),
        mean_decision_latency_ms: (decisions > 0).then(|| latencies / decisions as f64),
        p95_decision_latency_ms,
        over_3s_decisions: games.iter().map(|g| g.over_3s_decisions).sum(),
    }
}

fn run_game(
    base: &Ctx,
    opts: &Opts,
    model_paths: &[PathBuf],
    models: &[LinearModel],
    players: usize,
    game: u64,
) -> Result<GameResult, String> {
    let seed = game_seed(opts.seed, game);
    let seat_models = if matches!(opts.policy, Policy::Model | Policy::ModelSearch) {
        let model_count = if matches!(opts.opponent_policy, Policy::Model) {
            models.len()
        } else {
            2
        };
        assign_models(model_count, players, game)
    } else {
        Vec::new()
    };
    let members: Vec<RoomMember> = (1..=players)
        .map(|i| RoomMember {
            id: i as i32,
            player: format!("Bot{i}"),
            bot: true,
            mentality: match seat_policy(opts, &seat_models, i - 1) {
                Policy::Standard => BotMentality::Standard,
                Policy::Advanced | Policy::Model | Policy::ModelSearch => BotMentality::Advanced,
            },
            ..Default::default()
        })
        .collect();
    MatchMode::Solo.check_seats(players)?;
    let mut m = Match::new_seeded(
        base.data.clone(),
        base.rules.clone(),
        &members,
        seed,
        MatchMode::Solo,
        ScoreWeights::default(),
    );
    m.quick_start();

    let mut search_opts = SearchOpts::default();
    search_opts.search_threads = opts.threads;
    let ctx = Arc::new(Ctx::new(base.data.clone(), base.rules.clone()).with_opts(search_opts));
    let room = format!("strength-{players}-{game}");
    let mut errors = Vec::new();
    let mut latencies = Vec::new();
    let mut slow_decisions = Vec::new();
    let mut decisions = 0;
    let mut search_iterations = 0;
    let mut heuristic_decisions = 0;
    let mut search_fallbacks = 0;
    let mut illegal_actions = 0;
    let mut service_errors = 0;
    let mut service_timeouts = 0;
    let mut fallback_refusals = 0;
    let mut steps = 0;
    let mut failed_attempts = 0;
    let mut driver_end_reason = "engine";
    let mut model_rng = DeterminizerRng::new(opts.seed ^ game.wrapping_mul(0x9E37_79B9));
    let mut policy_timing: BTreeMap<String, PolicyTiming> = BTreeMap::new();

    while !m.ended() && steps < opts.max_steps {
        steps += 1;
        if m.state().round > opts.max_rounds {
            driver_end_reason = "max_rounds";
            m.finish();
            break;
        }

        let Some(member) = (1..=players as i32).find(|&member| at_decision(&m, member)) else {
            m.tick(0.25);
            continue;
        };
        let st = m.state();
        let seat_view = BotSeatView::from_match(&m, member);
        let seat = st.player_of(member).max(0) as usize;
        let decision_policy = seat_policy(opts, &seat_models, seat);
        let answer = match decision_policy {
            Policy::Model => {
                let started = Instant::now();
                let legal = bot_action::legal_actions_full(&seat_view, seat);
                let mut priors =
                    bot_core::model::heuristic_priors(&ctx.data, &seat_view, seat, &legal);
                if let Some(playbook) = &opts.playbook {
                    let playbook = bot_core::PlaybookSet::from_json(
                        &std::fs::read_to_string(playbook).map_err(|e| e.to_string())?,
                    )
                    .map_err(|e| e.to_string())?;
                    for (prior, weight) in
                        priors.iter_mut().zip(playbook.priors(&seat_view, &legal))
                    {
                        *prior *= weight;
                    }
                }
                let selected = models[seat_models[seat]]
                    .choose(
                        &seat_view,
                        seat,
                        &legal,
                        Some(&priors),
                        opts.sample,
                        &mut model_rng,
                    )
                    .map(|choice| choice.index);
                let answer = match selected {
                    Some(index) => Some(action::to_net_message(&legal[index], &st, seat)),
                    None => {
                        push_error(
                            &mut errors,
                            format!("decision {steps}: model returned no candidate"),
                        );
                        None
                    }
                };
                let elapsed_ms = started.elapsed().as_secs_f64() * 1_000.0;
                let timing = policy_timing
                    .entry(decision_policy.as_str().to_string())
                    .or_default();
                timing.decisions += 1;
                timing.latencies.push(elapsed_ms);
                if elapsed_ms > 3_000.0 {
                    timing.over_3s_decisions += 1;
                }
                latencies.push(elapsed_ms);
                if elapsed_ms > 3_000.0 {
                    slow_decisions.push(SlowDecision {
                        seed: seed.to_hex(),
                        step: steps,
                        seat,
                        action_count: legal.len(),
                        elapsed_ms,
                    });
                }
                answer
            }
            Policy::Standard | Policy::Advanced | Policy::ModelSearch => {
                let prompt_id = if st.prompt.id > 0 && st.prompt.waiting(st.player_of(member)) {
                    st.prompt.id
                } else {
                    0
                };
                let view = view_frame(&m, member);
                let decision_seed = opts
                    .seed
                    .wrapping_mul(1_000_003)
                    .wrapping_add(game.wrapping_mul(1_000_003))
                    .wrapping_add(steps);
                let request = match decision_policy {
                    Policy::Standard => act_request(steps, &room, member, &view, decision_seed),
                    Policy::Advanced => decide_request(
                        steps,
                        &room,
                        member,
                        &view,
                        prompt_id,
                        opts.budget_ms,
                        decision_seed,
                    ),
                    Policy::ModelSearch => {
                        let mut request = decide_request(
                            steps,
                            &room,
                            member,
                            &view,
                            prompt_id,
                            opts.budget_ms,
                            decision_seed,
                        );
                        request["model"] =
                            json!(model_paths[seat_models[seat]].display().to_string());
                        request["modelWeight"] = json!(opts.model_weight);
                        if let Some(playbook) = &opts.playbook {
                            request["playbook"] = json!(playbook.display().to_string());
                        }
                        if opts.high_value_only {
                            request["highValueOnly"] = json!(true);
                        }
                        request
                    }
                    Policy::Model => unreachable!(),
                };
                let mut request = request;
                let mut timeout_ms = opts.timeout_ms;
                if let Some(allowance) = bot_service::clock_allowance(&seat_view) {
                    let clock = allowance.total_ms().max(1);
                    timeout_ms = if timeout_ms == 0 {
                        clock
                    } else {
                        timeout_ms.min(clock)
                    };
                }
                if prompt_id > 0 && st.prompt.time_left > 0.0 {
                    let clock = ((st.prompt.time_left * 1_000.0) as u64).max(1);
                    timeout_ms = if timeout_ms == 0 {
                        clock
                    } else {
                        timeout_ms.min(clock)
                    };
                }
                if timeout_ms > 0 {
                    request["deadline_ms"] = json!(timeout_ms);
                }
                let started = Instant::now();
                let response = request_with_timeout(&ctx, request, timeout_ms);
                let elapsed_ms = started.elapsed().as_secs_f64() * 1_000.0;
                let timing = policy_timing
                    .entry(decision_policy.as_str().to_string())
                    .or_default();
                timing.decisions += 1;
                timing.latencies.push(elapsed_ms);
                if elapsed_ms > 3_000.0 {
                    timing.over_3s_decisions += 1;
                }
                latencies.push(elapsed_ms);
                if elapsed_ms > 3_000.0 {
                    slow_decisions.push(SlowDecision {
                        seed: seed.to_hex(),
                        step: steps,
                        seat,
                        action_count: bot_action::legal_actions_full(&seat_view, seat).len(),
                        elapsed_ms,
                    });
                }
                let response = match response {
                    Ok(response) => response,
                    Err(error) => {
                        if error == "service timeout" {
                            service_timeouts += 1;
                            policy_timing
                                .entry(decision_policy.as_str().to_string())
                                .or_default()
                                .timeouts += 1;
                        }
                        json!({"ok": false, "error": error})
                    }
                };
                match BotAnswer::from_response(&response) {
                    Ok(answer) => {
                        let timing = policy_timing
                            .entry(decision_policy.as_str().to_string())
                            .or_default();
                        if let Some(budget) = answer.budget_ms {
                            timing.clock.budget_ms.push(budget);
                        }
                        if let Some(free) = answer.free_ms {
                            timing.clock.free_ms.push(free);
                        }
                        if let Some(recovery) = answer.recovery_ms {
                            timing.clock.recovery_ms.push(recovery);
                        }
                        search_iterations += answer.iterations;
                        if answer.heuristic {
                            heuristic_decisions += 1;
                            if matches!(decision_policy, Policy::Advanced | Policy::ModelSearch) {
                                let legal = bot_action::legal_actions_with_cost(
                                    &ctx.data,
                                    &seat_view.state,
                                    &seat_view.hand,
                                    &seat_view.offerable(),
                                    &seat_view.estimated_cost,
                                    seat,
                                );
                                if !legal.is_empty()
                                    && bot_action::trivial_decision(&legal).is_none()
                                {
                                    search_fallbacks += 1;
                                }
                            }
                        }
                        Some(answer.answer)
                    }
                    Err(error) => {
                        service_errors += 1;
                        push_error(&mut errors, format!("decision {steps}: {error}"));
                        None
                    }
                }
            }
        };
        decisions += 1;

        let mut accepted = false;
        if let Some(answer) = answer {
            match m.act(member, &answer) {
                Ok(()) => accepted = true,
                Err(error) => {
                    illegal_actions += 1;
                    push_error(&mut errors, format!("decision {steps}: {error:?}"));
                }
            }
        }
        if !accepted {
            let fallback = bot_service::heuristic_message_view(&ctx.data, &seat_view);
            match m.act(member, &fallback) {
                Ok(()) => accepted = true,
                Err(error) => {
                    fallback_refusals += 1;
                    push_error(&mut errors, format!("fallback {steps}: {error:?}"));
                }
            }
        }
        if accepted {
            failed_attempts = 0;
        } else {
            failed_attempts += 1;
            if failed_attempts >= 3 {
                driver_end_reason = "stuck";
                m.finish();
                break;
            }
        }
        m.tick(0.25);
    }
    if !m.ended() {
        if driver_end_reason == "engine" {
            driver_end_reason = "step_limit";
        }
        m.finish();
    }
    for _ in 0..8 {
        if m.ended() {
            break;
        }
        m.tick(0.25);
    }

    let st = m.state();
    let n = st.players.len() as f64;
    let mean_rank = st.players.iter().map(|p| p.rank as f64).sum::<f64>() / n;
    let win_rate = st.players.iter().filter(|p| p.rank == 1).count() as f64 / n;
    let mean_score = st.players.iter().map(|p| p.score as f64).sum::<f64>() / n;
    let by_model = model_paths
        .iter()
        .enumerate()
        .map(|(model, path)| {
            let mut seats = 0;
            let mut rank_sum = 0.0;
            let mut wins = 0.0;
            let mut score_sum = 0.0;
            for (seat, player) in st.players.iter().enumerate() {
                if seat_models[seat] == model {
                    seats += 1;
                    rank_sum += player.rank as f64;
                    wins += (player.rank == 1) as usize as f64;
                    score_sum += player.score as f64;
                }
            }
            make_model_stats(model, path, seats, rank_sum, wins, score_sum)
        })
        .collect();
    let engine_end_reason = st.end_reason.clone();
    let end_reason = if driver_end_reason == "engine" {
        if engine_end_reason.is_empty() {
            driver_end_reason.to_string()
        } else {
            engine_end_reason.clone()
        }
    } else {
        driver_end_reason.to_string()
    };
    Ok(GameResult {
        players,
        seed: seed.to_hex(),
        policy: opts.policy.as_str().to_string(),
        rounds: st.round,
        end_reason,
        engine_end_reason,
        mean_rank,
        win_rate,
        mean_score,
        by_model,
        by_policy: policy_stats(policy_timing),
        decisions,
        search_iterations,
        heuristic_decisions,
        search_fallbacks,
        illegal_actions,
        service_errors,
        service_timeouts,
        fallback_refusals,
        mean_decision_latency_ms: if latencies.is_empty() {
            0.0
        } else {
            latencies.iter().sum::<f64>() / latencies.len() as f64
        },
        p95_decision_latency_ms: percentile95(&latencies).unwrap_or(0.0),
        max_decision_latency_ms: latencies.iter().copied().fold(0.0, f64::max),
        over_3s_decisions: slow_decisions.len() as u64,
        slow_decisions,
        latency_samples: latencies,
        errors,
    })
}

fn panic_text(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "engine panicked".to_string()
    }
}

fn run_players(base: &Ctx, opts: &Opts, players: usize) -> PlayerResult {
    let linear_model_paths = if matches!(opts.policy, Policy::Model | Policy::ModelSearch) {
        let mut paths = model_paths(opts);
        if !matches!(opts.opponent_policy, Policy::Model) {
            paths.truncate(1);
        }
        paths
    } else {
        Vec::new()
    };
    let mut model_paths = linear_model_paths.clone();
    if matches!(opts.policy, Policy::Model | Policy::ModelSearch)
        && !matches!(opts.opponent_policy, Policy::Model)
        && !model_paths.is_empty()
    {
        model_paths.push(PathBuf::from(opts.opponent_policy.as_str()));
    }
    let loaded_models = match opts.policy {
        Policy::Model | Policy::ModelSearch => {
            if linear_model_paths.is_empty() {
                Err("--model or --models is required with --policy model".to_string())
            } else {
                linear_model_paths
                    .iter()
                    .map(|path| LinearModel::load(path))
                    .collect::<Result<Vec<_>, _>>()
            }
        }
        _ => Ok(Vec::new()),
    };
    let mut games = Vec::new();
    let mut errors = Vec::new();
    for game in 0..opts.games {
        let result = catch_unwind(AssertUnwindSafe(|| match &loaded_models {
            Ok(models) => run_game(base, opts, &model_paths, models, players, game),
            Err(error) => Err(error.clone()),
        }));
        match result {
            Ok(Ok(game)) => games.push(game),
            Ok(Err(error)) => errors.push(format!("game {game}: {error}")),
            Err(payload) => errors.push(format!("game {game}: {}", panic_text(payload))),
        }
    }
    let by_model = summarize_by_model(&games, &model_paths);
    let summary = summarize(&games);
    PlayerResult {
        players,
        policy: opts.policy.as_str().to_string(),
        games,
        errors,
        by_model,
        summary,
    }
}

fn main() {
    let opts = match parse_opts() {
        Ok(opts) => opts,
        Err(error) => {
            eprintln!("{error}\n{}", usage());
            std::process::exit(2);
        }
    };
    let base = Ctx::load(&opts.data, &opts.rules);
    let results = opts
        .players
        .iter()
        .map(|&players| run_players(&base, &opts, players as usize))
        .collect();
    let report = Report {
        backend: if cfg!(feature = "native-rules") {
            "native"
        } else {
            "sandbox"
        },
        ruleset: base.rules.ruleset_sha256().unwrap_or("stub").to_string(),
        policy: opts.policy.as_str().to_string(),
        opponent_policy: opts.opponent_policy.as_str().to_string(),
        budget_ms: opts.budget_ms,
        timeout_ms: opts.timeout_ms,
        seed: opts.seed,
        threads: opts.threads,
        max_rounds: opts.max_rounds,
        results,
    };
    if opts.json {
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
    } else {
        println!(
            "rules {} ({}), policy {}, opponent {}, budget {} ms, threads {}, seed {}",
            report.ruleset,
            report.backend,
            report.policy,
            report.opponent_policy,
            report.budget_ms,
            report.threads,
            report.seed
        );
        for result in &report.results {
            let s = &result.summary;
            println!(
                "players {}: games {} mean_rank {} win_rate {} mean_score {} rounds {} decisions {} heuristic {} fallbacks {} illegal {} service_errors {} timeouts {} latency {} ms errors {}",
                result.players,
                s.games,
                s.mean_rank
                    .map_or_else(|| "n/a".into(), |v| format!("{v:.2}")),
                s.win_rate
                    .map_or_else(|| "n/a".into(), |v| format!("{v:.3}")),
                s.mean_score
                    .map_or_else(|| "n/a".into(), |v| format!("{v:.1}")),
                s.mean_rounds
                    .map_or_else(|| "n/a".into(), |v| format!("{v:.1}")),
                s.decisions,
                s.heuristic_decisions,
                s.search_fallbacks,
                s.illegal_actions,
                s.service_errors,
                s.service_timeouts,
                s.mean_decision_latency_ms
                    .map_or_else(|| "n/a".into(), |v| format!("{v:.2}")),
                result.errors.len(),
            );
            for error in &result.errors {
                eprintln!("players {}: {error}", result.players);
            }
        }
    }
}
