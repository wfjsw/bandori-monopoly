#!/usr/bin/env python3
"""Pair playbook variants against one model on identical seeds."""
import argparse
import json
import subprocess
from pathlib import Path


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--model", type=Path, required=True)
    parser.add_argument("--candidates", required=True)
    parser.add_argument("--players", default="4")
    parser.add_argument("--games", type=int, default=10)
    parser.add_argument("--seed", type=int, default=8001)
    parser.add_argument("--threads", type=int, default=2)
    parser.add_argument("--budget-ms", type=int, default=1)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    candidates = [p.strip() for p in args.candidates.split(",") if p.strip()]
    args.out.parent.mkdir(parents=True, exist_ok=True)
    rows = []
    for index, candidate in enumerate(candidates):
        result = args.out.with_name(f"{args.out.stem}-{index}.json")
        ci = args.out.with_name(f"{args.out.stem}-{index}-ci.json")
        command = [
            "python3", "tools/bot-rl/league.py",
            "--binary", str(args.binary),
            "--models", str(args.model),
            "--policy", "model_search",
            "--opponent-policy", "standard",
            "--players", args.players,
            "--games", str(args.games),
            "--max-rounds", "200",
            "--max-steps", "100",
            "--seed", str(args.seed),
            "--threads", str(args.threads),
            "--budget-ms", str(args.budget_ms),
            "--sample", "--high-value-only",
            "--out", str(result),
        ]
        if candidate != "-":
            command.extend(["--playbook", candidate])
        subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
        subprocess.run([
            "python3", "tools/bot-rl/paired_ci.py", str(result), "--out", str(ci)
        ], check=True, stdout=subprocess.DEVNULL)
        metrics = json.loads(ci.read_text())["results"][0]
        rows.append({
            "playbook": candidate,
            "rank_delta": metrics["rank_delta"],
            "score_delta": metrics["score_delta"],
            "result": str(result),
            "ci": str(ci),
        })
    best = min(rows, key=lambda row: (row["rank_delta"]["mean"], -row["score_delta"]["mean"]))
    output = {"players": args.players, "games": args.games, "seed": args.seed, "best": best, "candidates": rows}
    args.out.write_text(json.dumps(output, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(output, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
