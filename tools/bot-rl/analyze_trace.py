#!/usr/bin/env python3
"""Summarize mixed-seat GameRecord decisions by model and action type."""

import argparse
import json
from collections import Counter
from pathlib import Path

from train_bc import action_parts


def mean(values):
    return sum(values) / len(values) if values else None


def summarize(records, model_index):
    decisions = [d for g in records for d in g["decisions"] if d.get("modelIndex") == model_index]
    kinds = Counter()
    prompts = Counter()
    answers = Counter()
    cards = Counter()
    money = []
    assets = []
    hand = []
    rounds = Counter()
    logps = []
    phase_kinds = {name: Counter() for name in ("opening", "midgame", "late")}
    phase_counts = Counter()
    end_reasons = Counter(g.get("end_reason", "engine") for g in records)
    for d in decisions:
        action = d["action"]
        kind, payload = action_parts(action)
        kinds[kind] += 1
        view = d["view"]
        state = view["state"]
        seat = d["seat"]
        player = state["players"][seat]
        money.append(player.get("money", 0))
        assets.append(player.get("assets", 0))
        hand.append(player.get("hand", 0))
        rounds[state.get("round", 0)] += 1
        round_number = state.get("round", 0)
        phase = "opening" if round_number <= 5 else "midgame" if round_number <= 20 else "late"
        phase_kinds[phase][kind] += 1
        phase_counts[phase] += 1
        if d.get("behaviorLogProb") is not None:
            logps.append(d["behaviorLogProb"])
        if kind == "answer":
            prompt = state.get("prompt", {})
            title = prompt.get("title", {})
            if isinstance(title, dict):
                title = title.get("key", "")
            prompts[title] += 1
            answers[payload.get("index")] += 1
        elif kind == "bid":
            answers[payload.get("amount")] += 1
        elif kind in ("play", "skill", "discard"):
            cards[payload.get("card", "")] += 1
    return {
        "modelIndex": model_index,
        "decisions": len(decisions),
        "kinds": dict(kinds),
        "promptTitles": dict(prompts),
        "answerValues": dict(answers),
        "cards": dict(cards),
        "rounds": dict(rounds),
        "phases": {
            phase: {"decisions": phase_counts[phase], "kinds": dict(phase_kinds[phase])}
            for phase in phase_kinds
        },
        "endReasons": dict(end_reasons),
        "meanMoney": mean(money),
        "meanAssets": mean(assets),
        "meanHand": mean(hand),
        "meanBehaviorLogProb": mean(logps),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path)
    parser.add_argument("--model-index", type=int, default=0)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    records = [json.loads(line) for line in args.input.read_text().splitlines() if line.strip()]
    result = summarize(records, args.model_index)
    encoded = json.dumps(result, ensure_ascii=False, indent=2) + "\n"
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(encoded)
    print(encoded, end="")


if __name__ == "__main__":
    main()
