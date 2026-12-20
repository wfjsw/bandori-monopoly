#!/usr/bin/env python3
"""Compute paired candidate-minus-baseline confidence intervals from league JSON.

Rank deltas are lower-is-better; score and win-rate deltas are higher-is-better.
Each metric's ``ci95`` is the half-width 1.96 * sample_std / sqrt(n), or null
when fewer than two paired games are available.
"""

import argparse
import json
import math
import statistics
from pathlib import Path


def summarize(values):
    n = len(values)
    mean = sum(values) / n
    ci95 = (
        1.96 * statistics.stdev(values) / math.sqrt(n)
        if n >= 2
        else None
    )
    return {"mean": mean, "ci95": ci95}


def paired_results(report):
    groups = {}
    for result in report.get("results", []):
        model_path = result.get("model_path", result.get("model"))
        if model_path is None:
            continue
        model = result.get("model", model_path)
        players = result["players"]
        for game in result.get("games_detail", []):
            by_model = {stats["model"]: stats for stats in game["by_model"]}
            candidate = by_model.get(0)
            baseline = by_model.get(1)
            if candidate is None or baseline is None:
                continue
            if candidate.get("seats", 0) == 0 or baseline.get("seats", 0) == 0:
                continue
            if any(
                stats.get(metric) is None
                for stats in (candidate, baseline)
                for metric in ("mean_rank", "mean_score", "win_rate")
            ):
                continue
            key = (model_path, model, players)
            group = groups.setdefault(key, {
                "model": model,
                "model_path": model_path,
                "players": players,
                "rank": [],
                "score": [],
                "win_rate": [],
                "seeds": [],
            })
            group["rank"].append(candidate["mean_rank"] - baseline["mean_rank"])
            group["score"].append(candidate["mean_score"] - baseline["mean_score"])
            group["win_rate"].append(candidate["win_rate"] - baseline["win_rate"])
            group["seeds"].append(game["seed"])

    if not groups:
        raise ValueError(
            "no paired games found; expected results[].games_detail with model 0 and model 1"
        )

    rows = []
    for key in sorted(groups, key=lambda item: (str(item[0]), item[1], item[2])):
        group = groups[key]
        rows.append({
            "model": group["model"],
            "model_path": group["model_path"],
            "players": group["players"],
            "n": len(group["rank"]),
            "seeds": group["seeds"],
            "rank_delta": summarize(group["rank"]),
            "score_delta": summarize(group["score"]),
            "win_rate_delta": summarize(group["win_rate"]),
        })
    return rows


def parse_args():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("league", type=Path, help="league.py JSON output")
    parser.add_argument("--out", type=Path, help="also write the paired report to this path")
    return parser.parse_args()


def main():
    args = parse_args()
    report = json.loads(args.league.read_text())
    try:
        results = paired_results(report)
    except ValueError as error:
        raise SystemExit(f"paired_ci: {error}") from error
    output = {"version": 1, "results": results}
    encoded = json.dumps(output, ensure_ascii=False, indent=2) + "\n"
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(encoded)
    print(encoded, end="")


if __name__ == "__main__":
    main()
