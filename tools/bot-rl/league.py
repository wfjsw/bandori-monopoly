#!/usr/bin/env python3
"""Evaluate full-game model strength with the ``strength`` example.

This is game evaluation, not training accuracy: accuracy measures agreement with
recorded teacher actions, while this tool measures wins, ranks, and scores. With
no opponents, each model plays every seat; with --opponents, model 0 is the
candidate and the remaining seats use the historical pool. With a standard or
advanced --opponent-policy, model 0 is the candidate and model 1 represents the
service baseline. All candidates see the same seeds and player counts.
"""

import argparse
import json
import subprocess
from pathlib import Path


def parse_args():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True, help="strength executable")
    parser.add_argument(
        "--models",
        required=True,
        help="comma-separated LinearModel JSON paths",
    )
    parser.add_argument(
        "--opponents",
        default="",
        help="comma-separated historical model paths used after each candidate",
    )
    parser.add_argument(
        "--opponent-policy",
        choices=("standard", "advanced", "model"),
        default="model",
    )
    parser.add_argument("--policy", choices=("model", "model_search"), default="model")
    parser.add_argument("--model-weight", type=float, default=0.5)
    parser.add_argument("--playbook", type=Path)
    parser.add_argument("--high-value-only", action="store_true")
    parser.add_argument("--threads", type=int, default=1)
    parser.add_argument("--budget-ms", type=int, default=200)
    parser.add_argument("--timeout-ms", type=int, default=3000)
    parser.add_argument("--players", default="2,3,4,5,6,7,8,9,10")
    parser.add_argument("--games", type=int, default=8)
    parser.add_argument("--max-rounds", type=int, default=200)
    parser.add_argument("--max-steps", type=int, default=200000)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--sample", action="store_true", help="sample instead of argmax for LinearModel")
    parser.add_argument("--out", type=Path, required=True)
    return parser.parse_args()


def run_model(
    binary,
    model,
    players,
    games,
    max_rounds,
    seed,
    opponents=(),
    opponent_policy="model",
    budget_ms=200,
    max_steps=200000,
    sample=False,
    policy="model",
    model_weight=0.5,
    threads=1,
    playbook=None,
    high_value_only=False,
    timeout_ms=3000,
):
    model_args = (
        ["--models", ",".join(map(str, [model, *opponents]))]
        if opponents and opponent_policy == "model"
        else ["--model", str(model)]
    )
    command = [
        str(binary),
        "--policy",
        policy,
        "--opponent-policy",
        opponent_policy,
        "--budget-ms",
        str(budget_ms),
        *model_args,
        "--model-weight",
        str(model_weight),
        "--threads",
        str(threads),
        "--players",
        players,
        "--games",
        str(games),
        "--max-rounds",
        str(max_rounds),
        "--max-steps",
        str(max_steps),
        "--seed",
        str(seed),
        "--timeout-ms",
        str(timeout_ms),
        "--json",
    ]
    if sample:
        command.append("--sample")
    if playbook:
        command.extend(["--playbook", str(playbook)])
    if high_value_only:
        command.append("--high-value-only")
    completed = subprocess.run(command, check=True, capture_output=True, text=True)
    return json.loads(completed.stdout)


def summarize(model, report):
    rows = []
    for result in report["results"]:
        summary = result["summary"]
        games = result["games"]
        errors = list(result["errors"])
        errors.extend(error for game in games for error in game["errors"])
        rows.append({
            "model": model.stem,
            "model_path": str(model),
            "by_model": result["by_model"],
            "by_policy": summary["by_policy"],
            "players": result["players"],
            "games": summary["games"],
            "win_rate": summary["win_rate"],
            "mean_rank": summary["mean_rank"],
            "mean_score": summary["mean_score"],
            "mean_rounds": summary["mean_rounds"],
            "decisions": summary["decisions"],
            "search_iterations": summary["search_iterations"],
            "heuristic_decisions": summary["heuristic_decisions"],
            "search_fallbacks": summary["search_fallbacks"],
            "illegal_actions": summary["illegal_actions"],
            "service_errors": summary["service_errors"],
            "service_timeouts": summary.get("service_timeouts", 0),
            "fallback_refusals": summary["fallback_refusals"],
            "mean_decision_latency_ms": summary["mean_decision_latency_ms"],
            "p95_decision_latency_ms": summary.get("p95_decision_latency_ms"),
            "over_3s_decisions": summary.get("over_3s_decisions", 0),
            "max_decision_latency_ms": max(
                (game["max_decision_latency_ms"] for game in games),
                default=None,
            ),
            "end_reasons": [game["end_reason"] for game in games],
            "games_detail": [
                {
                    "seed": game["seed"],
                    "by_model": game["by_model"],
                    "by_policy": game.get("by_policy", []),
                    "end_reason": game["end_reason"],
                    "service_timeouts": game.get("service_timeouts", 0),
                    "p95_decision_latency_ms": game.get("p95_decision_latency_ms"),
                    "over_3s_decisions": game.get("over_3s_decisions", 0),
                    "slow_decisions": game.get("slow_decisions", []),
                }
                for game in games
            ],
            "errors": errors,
        })
    return rows


def main():
    args = parse_args()
    models = [Path(part.strip()) for part in args.models.split(",") if part.strip()]
    if not models:
        raise SystemExit("--models must contain at least one path")
    opponents = [Path(part.strip()) for part in args.opponents.split(",") if part.strip()]

    output = {
        "version": 1,
        "binary": str(args.binary),
        "players": args.players,
        "games": args.games,
        "max_rounds": args.max_rounds,
        "max_steps": args.max_steps,
        "budget_ms": args.budget_ms,
        "timeout_ms": args.timeout_ms,
        "seed": args.seed,
        "opponent_policy": args.opponent_policy,
        "sample": args.sample,
        "policy": args.policy,
        "model_weight": args.model_weight,
        "threads": args.threads,
        "playbook": str(args.playbook) if args.playbook else None,
        "high_value_only": args.high_value_only,
        "results": [],
    }
    for model in models:
        report = run_model(
            args.binary,
            model,
            args.players,
            args.games,
            args.max_rounds,
            args.seed,
            opponents,
            args.opponent_policy,
            args.budget_ms,
            args.max_steps,
            args.sample,
            args.policy,
            args.model_weight,
            args.threads,
            args.playbook,
            args.high_value_only,
            args.timeout_ms,
        )
        output["results"].extend(summarize(model, report))

    args.out.parent.mkdir(parents=True, exist_ok=True)
    encoded = json.dumps(output, ensure_ascii=False, indent=2) + "\n"
    args.out.write_text(encoded)
    print(encoded, end="")


if __name__ == "__main__":
    main()
