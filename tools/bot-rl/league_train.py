#!/usr/bin/env python3
"""Small resumable policy-pool training loop for the linear bot models."""

import argparse
import json
import subprocess
import sys
from pathlib import Path


def run(command):
    print("+", " ".join(map(str, command)), flush=True)
    subprocess.run(list(map(str, command)), check=True)


def load_state(path, initial):
    if path.exists():
        return json.loads(path.read_text())
    return {"iteration": 0, "models": [str(initial.resolve())], "current": str(initial.resolve())}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--collect", type=Path, required=True)
    parser.add_argument("--strength", type=Path, required=True)
    parser.add_argument("--initial-model", type=Path, required=True)
    parser.add_argument("--out-dir", type=Path, required=True)
    parser.add_argument("--iterations", type=int, default=1)
    parser.add_argument("--games", type=int, default=1)
    parser.add_argument("--players", default="2,3")
    parser.add_argument("--max-rounds", type=int, default=1)
    parser.add_argument("--max-steps", type=int, default=10)
    parser.add_argument("--budget-ms", type=int, default=1)
    parser.add_argument("--opponent-policy", choices=("standard", "advanced", "model"), default="model")
    parser.add_argument("--pool-size", type=int, default=4)
    parser.add_argument("--epochs", type=int, default=4)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--sample", action="store_true")
    parser.add_argument("--resume", action="store_true")
    parser.add_argument("--skip-eval", action="store_true")
    parser.add_argument("--opponents", default="", help="comma-separated opponents, or 'pool' for the current pool")
    args = parser.parse_args()
    if args.iterations < 1 or args.games < 1 or args.pool_size < 1:
        raise SystemExit("iterations, games, and pool-size must be positive")
    args.out_dir.mkdir(parents=True, exist_ok=True)
    state_path = args.out_dir / "state.json"
    state = load_state(state_path, args.initial_model) if args.resume else {
        "iteration": 0,
        "models": [str(args.initial_model.resolve())],
        "current": str(args.initial_model.resolve()),
    }
    trainer = Path(__file__).with_name("train_ppo.py")
    league = Path(__file__).with_name("league.py")

    for _ in range(args.iterations):
        iteration = state["iteration"] + 1
        directory = args.out_dir / f"iter-{iteration:03d}"
        directory.mkdir(exist_ok=True)
        data = directory / "data.jsonl"
        current = state["current"]
        pool = state["models"]
        seed = args.seed + iteration - 1
        run([
            args.collect,
            "--policy", "model",
            "--opponent-policy", args.opponent_policy,
            "--models", ",".join(pool),
            "--players", args.players,
            "--games", args.games,
            "--max-rounds", args.max_rounds,
            "--max-steps", args.max_steps,
            "--seed", seed,
            "--out", data,
        ])
        model = directory / "model.json"
        run([
            sys.executable, trainer, data,
            "--behaviour", current,
            "--out", model,
            "--epochs", args.epochs,
            "--seed", seed,
        ])
        pool = (pool + [str(model.resolve())])[-args.pool_size:]
        state["models"] = pool
        state["current"] = str(model.resolve())
        state["iteration"] = iteration
        state_path.write_text(json.dumps(state, ensure_ascii=False, indent=2) + "\n")
        if not args.skip_eval:
            opponents = pool if args.opponents == "pool" else args.opponents.split(",")
            run([
                sys.executable, league,
                "--binary", args.strength,
                "--models", ",".join(pool),
                "--opponents", ",".join(opponents),
                "--opponent-policy", args.opponent_policy,
                "--budget-ms", args.budget_ms,
                "--players", args.players,
                "--games", args.games,
                "--max-rounds", args.max_rounds,
                "--max-steps", args.max_steps,
                *(["--sample"] if args.sample else []),
                "--seed", seed,
                "--out", directory / "evaluation.json",
            ])
        state_path.write_text(json.dumps(state, ensure_ascii=False, indent=2) + "\n")
        print(json.dumps(state, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
