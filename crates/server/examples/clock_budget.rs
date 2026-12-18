//! Production clock acceptance over a real Casual Match.
//!
//! Run from the repository worktree:
//!
//! ```text
//! cargo run -p server --release --example clock_budget
//! ```
//!
//! This is intentionally separate from `strength`: it measures the actual
//! service allowance and the engine's real pool transitions, not just rank.

use std::path::Path;
use std::time::Instant;

use bot_core::{TrainingDecision, TrainingEnv, TrainingStep};
use bot_service::{BotAnswer, BotSeatView, Ctx};
use game_core::engine::Match;
use game_core::net::RoomMember;
use game_core::rng::Seed256;
use game_core::scoring::ScoreWeights;
use game_core::state::BotMentality;
use game_core::MatchMode;
use serde_json::{json, Value};
use server::botsvc;

fn members() -> Vec<RoomMember> {
    (1..=4)
        .map(|id| RoomMember {
            id,
            player: format!("Clock{id}"),
            bot: true,
            mentality: BotMentality::Advanced,
            ..Default::default()
        })
        .collect()
}

fn pool(m: &Match, seat: usize) -> Value {
    let (bonus, base) = m.clock_pool(seat);
    json!({ "bonus_seconds": bonus, "base_seconds": base })
}

fn answer_json(result: Result<BotAnswer, botsvc::BotError>, elapsed_ms: u128) -> Value {
    match result {
        Ok(answer) => json!({
            "ok": true,
            "budget_ms": answer.budget_ms,
            "free_ms": answer.free_ms,
            "recovery_ms": answer.recovery_ms,
            "elapsed_ms": answer.elapsed_ms,
            "wall_ms": elapsed_ms,
            "heuristic": answer.heuristic,
            "reused": answer.reused,
        }),
        Err(error) => json!({
            "ok": false,
            "error": format!("{error:?}"),
            "wall_ms": elapsed_ms,
        }),
    }
}

fn turn_decision(env: &mut TrainingEnv) -> TrainingDecision {
    for _ in 0..64 {
        match env.advance().expect("advance to a real decision") {
            TrainingStep::Decision(decision)
                if decision.view.state.turn == decision.seat as i32
                    && decision.view.state.prompt.id == 0 =>
            {
                return decision;
            }
            TrainingStep::Decision(decision) => {
                env.act(&decision, &decision.actions[0])
                    .expect("apply a legal setup decision");
            }
            TrainingStep::Ended { .. } => panic!("match ended before a turn decision"),
        }
    }
    panic!("no current-turn decision after 64 decisions");
}

fn turn_pool_transition(m: Match, bot: bool) -> Value {
    let mut m = m;
    m.quick_start();
    let mut env = TrainingEnv::from_match(m);
    let decision = turn_decision(&mut env);
    let m = env.match_mut();
    let actor = decision.seat;
    m.world_mut().st.players[actor].bot = bot;
    m.world_mut().st.players[actor].ai = bot;
    m.set_clock_pool(actor, 2.0, 30.0);
    let before_pool = m.clock_pool(actor);
    let before = pool(&m, actor);
    m.tick(0.75);
    let after_bonus = pool(&m, actor);
    m.tick(1.5);
    let after_free = pool(&m, actor);
    m.tick(0.75);
    let after_three = pool(&m, actor);
    m.tick(0.75);
    let after_recovery = pool(&m, actor);
    let final_pool = m.clock_pool(actor);
    if bot {
        assert_eq!(before_pool, final_pool, "bot seat must not drain its pool");
    } else {
        assert_eq!(final_pool.0, 0.0, "free pool must be spent first");
        assert!(
            final_pool.1 < before_pool.1,
            "recovery pool must be spent after free time"
        );
    }
    json!({
        "seat": actor,
        "bot": bot,
        "before": before,
        "after_0_75_seconds": after_bonus,
        "after_2_25_seconds": after_free,
        "after_3_seconds": after_three,
        "after_3_75_seconds": after_recovery,
    })
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let ctx = Ctx::load(&root.join("data"), &root.join("dist/cards"));
    let options = botsvc::BotServiceOptions {
        model: Some(root.join("data/bot-models/hybrid-linear.json")),
        model_weight: 0.5,
        playbook: Some(root.join("data/playbooks.json")),
        high_value_only: true,
    };
    let service =
        botsvc::BotService::in_process_with_options(ctx.data.clone(), ctx.rules.clone(), options);
    let mut env = TrainingEnv::new_seeded(
        ctx.data.clone(),
        ctx.rules.clone(),
        &members(),
        Seed256([17; 32]),
        MatchMode::Casual,
        ScoreWeights::default(),
    );
    let decision = turn_decision(&mut env);
    let m = env.match_mut();
    let actor = decision.seat;
    let member = decision.view.you;
    m.set_clock_pool(actor, 2.0, 30.0);
    let seat_view = BotSeatView::from_match(&m, member);
    let allowance = bot_service::clock_allowance(&seat_view);
    let view = serde_json::to_value(&seat_view)?;
    let state = m.state();
    let player_id = state.player_of(member);
    let budget = botsvc::budget_ms(&state, player_id, 0);
    let timeout = botsvc::decision_timeout(&state, player_id, 0, botsvc::ask_timeout(budget));

    let ponder_started = Instant::now();
    let ponder = service
        .ponder(
            "clock-budget",
            member,
            &view,
            botsvc::PONDER_BUDGET_MS,
            17,
            botsvc::ask_timeout(botsvc::PONDER_BUDGET_MS),
        )
        .await;
    let ponder_wall_ms = ponder_started.elapsed().as_millis();
    let decide_started = Instant::now();
    let decide = service
        .decide("clock-budget", member, &view, 0, budget, 17, timeout)
        .await;
    if let Ok(answer) = &decide {
        assert_eq!(answer.free_ms, allowance.map(|a| a.free_ms));
        assert_eq!(answer.recovery_ms, allowance.map(|a| a.recovery_ms));
    }
    let production = json!({
        "seat": actor,
        "member": member,
        "view_turn": seat_view.state.turn,
        "view_player_id": seat_view.player_id,
        "expected_free_ms": allowance.map(|a| a.free_ms),
        "expected_recovery_ms": allowance.map(|a| a.recovery_ms),
        "request_budget_ms": budget,
        "request_timeout_ms": timeout.as_millis(),
        "answer": answer_json(decide, decide_started.elapsed().as_millis()),
        "ponder": {
            "ok": ponder.is_ok(),
            "reused": ponder.as_ref().ok().copied().unwrap_or(false),
            "wall_ms": ponder_wall_ms,
        },
    });

    m.set_clock_pool(actor, 0.0, 0.2);
    let low_seat_view = BotSeatView::from_match(&m, member);
    let low_allowance = bot_service::clock_allowance(&low_seat_view);
    let low_view = serde_json::to_value(&low_seat_view)?;
    let low_state = m.state();
    let low_player_id = low_state.player_of(member);
    let low_budget = botsvc::budget_ms(&low_state, low_player_id, 0);
    let low_timeout = botsvc::decision_timeout(
        &low_state,
        low_player_id,
        0,
        botsvc::ask_timeout(low_budget),
    );
    let low_started = Instant::now();
    let low = service
        .decide(
            "clock-low-recovery",
            member,
            &low_view,
            0,
            low_budget,
            17,
            low_timeout,
        )
        .await;
    if let Ok(answer) = &low {
        assert_eq!(answer.free_ms, low_allowance.map(|a| a.free_ms));
        assert_eq!(answer.recovery_ms, low_allowance.map(|a| a.recovery_ms));
    }
    let low_recovery = json!({
        "view_turn": low_seat_view.state.turn,
        "view_player_id": low_seat_view.player_id,
        "expected_free_ms": low_allowance.map(|a| a.free_ms),
        "expected_recovery_ms": low_allowance.map(|a| a.recovery_ms),
        "pools": pool(&m, actor),
        "request_budget_ms": low_budget,
        "request_timeout_ms": low_timeout.as_millis(),
        "answer": answer_json(low, low_started.elapsed().as_millis()),
    });

    let bot_turn = turn_pool_transition(
        Match::new_seeded(
            ctx.data.clone(),
            ctx.rules.clone(),
            &members(),
            Seed256([23; 32]),
            MatchMode::Casual,
            ScoreWeights::default(),
        ),
        true,
    );
    let human_turn = turn_pool_transition(
        Match::new_seeded(
            ctx.data.clone(),
            ctx.rules.clone(),
            &members(),
            Seed256([23; 32]),
            MatchMode::Casual,
            ScoreWeights::default(),
        ),
        false,
    );
    let report = json!({
        "production": production,
        "low_recovery": low_recovery,
        "engine": {
            "bot_turn": bot_turn,
            "human_turn": human_turn,
        },
        "stats": format!("{:?}", service.stats()),
    });
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
