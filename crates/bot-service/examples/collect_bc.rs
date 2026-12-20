//! Collect behaviour-cloning games with the real native rules.
//!
//! Every seat is controlled by the collector: `TrainingEnv` returns the next
//! decision, and the bot service supplies the answer through its normal
//! request/response interface. The answer must map to one of the complete
//! legal candidates returned by the environment; no candidate is silently
//! substituted for an invalid service answer.
//!
//! Quick smoke test:
//!
//! ```text
//! cargo run -p bot-service --release --example collect_bc -- \
//!     --games 1 --players 2,3 --max-rounds 1 --policy standard \
//!     --out target/scratch/bot-bc/smoke.jsonl
//! ```
//!
//! The output is JSONL, with one `GameRecord` per line.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;

use bot_core::{
    action, DecisionRecord, DeterminizerRng, GameRecord, LinearModel, PlaybookSet, TrainingEnv,
    TrainingStep,
};
use bot_service::{act_request, decide_request, handle, BotAnswer, Ctx};
use game_core::net::RoomMember;
use game_core::rng::Seed256;
use game_core::scoring::ScoreWeights;
use game_core::MatchMode;
use serde_json::Value;

const MAX_STEPS: u64 = 200_000;
const MAX_NO_PROGRESS: u32 = 8;

#[derive(Clone, Copy)]
enum Policy {
    Standard,
    Advanced,
    Model,
}

impl Policy {
    fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Advanced => "advanced",
            Self::Model => "model",
        }
    }
}

struct Opts {
    players: Vec<i32>,
    games: u64,
    max_rounds: i32,
    max_steps: u64,
    budget_ms: u64,
    seed: u64,
    policy: Policy,
    opponent_policy: Policy,
    teacher_policy: Option<Policy>,
    teacher_optional: bool,
    argmax: bool,
    no_critic: bool,
    model: Option<PathBuf>,
    models: Vec<PathBuf>,
    playbook: Option<PathBuf>,
    out: PathBuf,
    data: PathBuf,
    rules: PathBuf,
}

fn usage() -> &'static str {
    "usage: cargo run -p bot-service --release --example collect_bc -- \
     [--players 2,3,4,5,6,7,8,9,10] [--games N] [--max-rounds N] [--max-steps N] \
     [--seed N] [--budget-ms N] [--policy standard|advanced|model] \
     [--opponent-policy standard|advanced|model] [--teacher-policy standard|advanced] [--teacher-optional] [--argmax] [--no-critic] [--model PATH] [--models a,b] \
     [--out PATH] [--data PATH] [--rules PATH]"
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
        seed: 1,
        policy: Policy::Advanced,
        opponent_policy: Policy::Model,
        teacher_policy: None,
        teacher_optional: false,
        argmax: false,
        no_critic: false,
        model: None,
        models: Vec::new(),
        playbook: None,
        out: PathBuf::from("target/scratch/bot-bc/bc.jsonl"),
        data: PathBuf::from("data"),
        rules: PathBuf::from("dist/cards"),
    };
    let mut i = 0;
    while i < args.len() {
        let name = args[i].as_str();
        if name == "--argmax" {
            opts.argmax = true;
            i += 1;
            continue;
        }
        if name == "--teacher-optional" {
            opts.teacher_optional = true;
            i += 1;
            continue;
        }
        if name == "--no-critic" {
            opts.no_critic = true;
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
            "--seed" => {
                opts.seed = value
                    .parse()
                    .map_err(|_| format!("invalid --seed value {value:?}"))?;
            }
            "--budget-ms" => {
                opts.budget_ms = value
                    .parse()
                    .map_err(|_| format!("invalid --budget-ms value {value:?}"))?;
                if opts.budget_ms == 0 {
                    return Err("--budget-ms must be positive".into());
                }
            }
            "--policy" => {
                opts.policy = match value.as_str() {
                    "standard" => Policy::Standard,
                    "advanced" => Policy::Advanced,
                    "model" => Policy::Model,
                    _ => return Err("--policy must be standard, advanced, or model".into()),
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
            "--teacher-policy" => {
                opts.teacher_policy = Some(match value.as_str() {
                    "standard" => Policy::Standard,
                    "advanced" => Policy::Advanced,
                    _ => return Err("--teacher-policy must be standard or advanced".into()),
                });
            }
            "--model" => opts.model = Some(PathBuf::from(value)),
            "--playbook" => opts.playbook = Some(PathBuf::from(value)),
            "--models" => {
                opts.models = value
                    .split(',')
                    .map(|s| PathBuf::from(s.trim()))
                    .filter(|p| !p.as_os_str().is_empty())
                    .collect();
            }
            "--out" => opts.out = PathBuf::from(value),
            "--data" => opts.data = PathBuf::from(value),
            "--rules" => opts.rules = PathBuf::from(value),
            _ => return Err(format!("unknown option {name:?}")),
        }
        i += 2;
    }
    Ok(opts)
}

fn game_seed(seed: u64, game: u64) -> Seed256 {
    let mut key = [0u8; 32];
    key[..8].copy_from_slice(&seed.to_le_bytes());
    key[8..16].copy_from_slice(&game.to_le_bytes());
    Seed256(key)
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
    if !matches!(opts.policy, Policy::Model) {
        return opts.policy;
    }
    if matches!(opts.opponent_policy, Policy::Model) || seat_models[seat] == 0 {
        Policy::Model
    } else {
        opts.opponent_policy
    }
}

fn run_game(base: &Ctx, opts: &Opts, players: usize, game: u64) -> Result<GameRecord, String> {
    MatchMode::Solo.check_seats(players)?;
    let seed = game_seed(opts.seed, game);
    let members: Vec<RoomMember> = (1..=players)
        .map(|i| RoomMember {
            id: i as i32,
            player: format!("Train{i}"),
            bot: false,
            ..Default::default()
        })
        .collect();
    let mut env = TrainingEnv::new_seeded(
        base.data.clone(),
        base.rules.clone(),
        &members,
        seed,
        MatchMode::Solo,
        ScoreWeights::default(),
    );
    let room = format!("bc-{players}-{game}");
    let ruleset = base.rules.ruleset_sha256().unwrap_or("stub").to_string();
    let mut linear_model_paths = if opts.models.is_empty() {
        opts.model.iter().cloned().collect::<Vec<_>>()
    } else {
        opts.models.clone()
    };
    let mixed_baseline =
        matches!(opts.policy, Policy::Model) && !matches!(opts.opponent_policy, Policy::Model);
    if mixed_baseline {
        linear_model_paths.truncate(1);
    }
    let mut model_paths = linear_model_paths.clone();
    if mixed_baseline && !model_paths.is_empty() {
        model_paths.push(PathBuf::from(opts.opponent_policy.as_str()));
    }
    let mut record = GameRecord {
        game,
        players,
        seed: seed.to_hex(),
        policy: opts.policy.as_str().to_string(),
        ruleset,
        models: model_paths
            .iter()
            .map(|p| p.display().to_string())
            .collect(),
        decisions: Vec::new(),
        rewards: Vec::new(),
        end_reason: "engine".into(),
        errors: Vec::new(),
    };
    let mut step = 0;
    let models = match opts.policy {
        Policy::Model => {
            if linear_model_paths.is_empty() {
                return Err("--model or --models is required with --policy model".into());
            }
            linear_model_paths
                .iter()
                .map(|path| LinearModel::load(path))
                .collect::<Result<Vec<_>, _>>()?
        }
        _ => Vec::new(),
    };
    let seat_models = if matches!(opts.policy, Policy::Model) {
        let model_count = if matches!(opts.opponent_policy, Policy::Model) {
            models.len()
        } else {
            2
        };
        assign_models(model_count, players, game)
    } else {
        Vec::new()
    };
    let playbook = opts
        .playbook
        .as_ref()
        .map(|path| {
            std::fs::read_to_string(path)
                .map_err(|e| format!("{}: {e}", path.display()))
                .and_then(|json| PlaybookSet::from_json(&json))
        })
        .transpose()?;
    let mut model_rng = DeterminizerRng::new(opts.seed ^ game.wrapping_mul(0x9E37_79B9));
    let mut last_seq = None;
    let mut no_progress = 0;

    loop {
        if !env.is_ended() && env.match_ref().state().round > opts.max_rounds {
            record.end_reason = "max_rounds".into();
            env.finish();
        }
        if !env.is_ended() && step >= opts.max_steps {
            record.end_reason = "step_limit".into();
            record
                .errors
                .push(format!("decision limit {} reached", opts.max_steps));
            env.finish();
        }

        match env.advance() {
            Ok(TrainingStep::Ended { rewards }) => {
                record.rewards = rewards;
                break;
            }
            Ok(TrainingStep::Decision(decision)) => {
                step += 1;
                let seq = decision.view.state.seq;
                if last_seq == Some(seq) {
                    no_progress += 1;
                } else {
                    last_seq = Some(seq);
                    no_progress = 0;
                }
                if no_progress >= MAX_NO_PROGRESS {
                    record.errors.push(format!(
                        "step {step}: no state progress for {MAX_NO_PROGRESS} decisions"
                    ));
                    record.end_reason = "stuck".into();
                    env.finish();
                    continue;
                }
                let view: Value = match serde_json::to_value(&decision.view) {
                    Ok(view) => view,
                    Err(error) => {
                        record.errors.push(format!("step {step}: view: {error}"));
                        record.end_reason = "view_error".into();
                        env.finish();
                        continue;
                    }
                };
                let prompt_id = if decision.view.prompt_waiting() {
                    decision.view.state.prompt.id
                } else {
                    0
                };
                let decision_seed = opts
                    .seed
                    .wrapping_mul(1_000_003)
                    .wrapping_add(game.wrapping_mul(1_000_003))
                    .wrapping_add(step);
                let decision_policy = seat_policy(opts, &seat_models, decision.seat);
                let teacher_label = |policy: Policy| -> Result<(usize, action::Action), String> {
                    let request = match policy {
                        Policy::Standard => {
                            act_request(step, &room, decision.view.you, &view, decision_seed)
                        }
                        Policy::Advanced => decide_request(
                            step,
                            &room,
                            decision.view.you,
                            &view,
                            prompt_id,
                            opts.budget_ms,
                            decision_seed,
                        ),
                        Policy::Model => unreachable!("teacher policy is not model"),
                    };
                    let response = handle(base, request);
                    let answer = BotAnswer::from_response(&response)
                        .map_err(|error| format!("teacher service: {error}"))?;
                    let teacher_action = action::from_net_message(
                        &answer.answer,
                        &decision.view.state,
                        decision.seat,
                    )
                    .ok_or_else(|| {
                        format!(
                            "teacher answer did not map to an action: {:?}",
                            answer.answer
                        )
                    })?;
                    let teacher_index = decision
                        .actions
                        .iter()
                        .position(|candidate| candidate == &teacher_action)
                        .ok_or_else(|| {
                            format!("teacher answer is not in legal candidates: {teacher_action:?}")
                        })?;
                    Ok((teacher_index, teacher_action))
                };
                let (teacher_index, teacher_action) = match opts.teacher_policy {
                    Some(policy) => match teacher_label(policy) {
                        Ok((index, action)) => (Some(index), Some(action)),
                        Err(error) => {
                            record.errors.push(format!("step {step}: {error}"));
                            if opts.teacher_optional {
                                (None, None)
                            } else {
                                record.end_reason = "teacher_error".into();
                                env.finish();
                                continue;
                            }
                        }
                    },
                    None => (None, None),
                };
                let mut priors = action::action_priors(
                    &base.data,
                    &decision.view.state,
                    &decision.view.hand,
                    &decision.view.estimated_cost,
                    decision.view.ai_answer.as_ref(),
                    decision.seat,
                    &decision.actions,
                );
                if let Some(playbook) = &playbook {
                    for (prior, weight) in priors
                        .iter_mut()
                        .zip(playbook.priors(&decision.view, &decision.actions))
                    {
                        *prior *= weight;
                    }
                }
                let (selected, action_index, behavior_log_prob, model_index) = match decision_policy
                {
                    Policy::Model => {
                        let model_index = seat_models[decision.seat];
                        let selection = models[model_index].choose(
                            &decision.view,
                            decision.seat,
                            &decision.actions,
                            Some(&priors),
                            !opts.argmax,
                            &mut model_rng,
                        );
                        let Some(choice) = selection else {
                            record
                                .errors
                                .push(format!("step {step}: model returned no candidate"));
                            record.end_reason = "invalid_action".into();
                            env.finish();
                            continue;
                        };
                        let index = choice.index;
                        let logp = choice.log_probability;
                        (
                            decision.actions[index].clone(),
                            index,
                            Some(logp),
                            Some(model_index),
                        )
                    }
                    Policy::Standard | Policy::Advanced => {
                        let request = match decision_policy {
                            Policy::Standard => {
                                act_request(step, &room, decision.view.you, &view, decision_seed)
                            }
                            Policy::Advanced => decide_request(
                                step,
                                &room,
                                decision.view.you,
                                &view,
                                prompt_id,
                                opts.budget_ms,
                                decision_seed,
                            ),
                            Policy::Model => unreachable!(),
                        };
                        let response = handle(base, request);
                        let answer = match BotAnswer::from_response(&response) {
                            Ok(answer) => answer,
                            Err(error) => {
                                record.errors.push(format!("step {step}: service: {error}"));
                                record.end_reason = "service_error".into();
                                env.finish();
                                continue;
                            }
                        };
                        let selected = match action::from_net_message(
                            &answer.answer,
                            &decision.view.state,
                            decision.seat,
                        ) {
                            Some(action) => action,
                            None => {
                                record.errors.push(format!(
                                    "step {step}: answer did not map to an action: {:?}",
                                    answer.answer
                                ));
                                record.end_reason = "unmapped_answer".into();
                                env.finish();
                                continue;
                            }
                        };
                        let Some(action_index) = decision
                            .actions
                            .iter()
                            .position(|candidate| candidate == &selected)
                        else {
                            record.errors.push(format!(
                                "step {step}: answer is not in legal candidates: {:?}",
                                selected
                            ));
                            record.end_reason = "invalid_action".into();
                            env.finish();
                            continue;
                        };
                        (
                            selected,
                            action_index,
                            None,
                            seat_models.get(decision.seat).copied(),
                        )
                    }
                };
                let critic = if opts.no_critic {
                    None
                } else {
                    Some(serde_json::to_value(env.critic_world()).map_err(|e| e.to_string())?)
                };
                if let Err(error) = env.act(&decision, &selected) {
                    record.errors.push(format!("step {step}: {error}"));
                    record.end_reason = "training_error".into();
                    env.finish();
                    continue;
                }
                record.decisions.push(DecisionRecord {
                    game,
                    step,
                    seat: decision.seat,
                    action_index,
                    action: selected,
                    view: decision.view,
                    actions: decision.actions,
                    critic,
                    behavior_log_prob,
                    model_index,
                    priors,
                    teacher_index,
                    teacher_action,
                });
            }
            Err(error) => {
                record.errors.push(format!("advance: {error}"));
                record.end_reason = "training_error".into();
                env.finish();
            }
        }
    }

    Ok(record)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let opts = match parse_opts() {
        Ok(opts) => opts,
        Err(error) => {
            eprintln!("{error}\n{}", usage());
            std::process::exit(2);
        }
    };
    let base = Ctx::load(&opts.data, &opts.rules);
    if let Some(parent) = opts.out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let mut output = BufWriter::new(File::create(&opts.out)?);

    for &players in &opts.players {
        for game in 0..opts.games {
            let record = run_game(&base, &opts, players as usize, game)?;
            serde_json::to_writer(&mut output, &record)?;
            output.write_all(b"\n")?;
        }
    }
    output.flush()?;
    eprintln!(
        "wrote {} to {}",
        opts.games * opts.players.len() as u64,
        opts.out.display()
    );
    Ok(())
}
