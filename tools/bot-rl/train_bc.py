#!/usr/bin/env python3
"""Train a small policy-only behaviour-cloning baseline from GameRecord JSONL.

No third-party packages are required. The model scores each legal candidate with
one shared linear function, so the number of players and actions can vary.
This is intentionally a baseline, not the final GRU/Set Transformer model.
"""

import argparse
import hashlib
import json
import math
import random
from pathlib import Path

ACTION_KINDS = [
    "play", "decline", "answer", "bid", "counteract", "pick", "mortgage",
    "roll", "discard", "skill", "redeem", "vote", "money",
]


def number(value, default=0.0):
    try:
        return float(value)
    except (TypeError, ValueError):
        return default


def action_parts(action):
    if isinstance(action, str):
        return action, {}
    if isinstance(action, dict) and action:
        return next(iter(action.items()))
    return "unknown", {}


def card_number(card):
    if not card:
        return 0.0
    digest = hashlib.blake2b(str(card).encode(), digest_size=4).digest()
    return int.from_bytes(digest, "big") / 0xFFFFFFFF


def action_features(action, action_count):
    kind, payload = action_parts(action)
    if not isinstance(payload, dict):
        payload = {}
    result = [1.0 if kind == name else 0.0 for name in ACTION_KINDS]
    amount = number(payload.get("amount", payload.get("index", 0)))
    tile = number(payload.get("tile", 0))
    card = payload.get("card")
    target = payload.get("tile", payload.get("index"))
    if target is None and payload.get("tiles"):
        target = payload["tiles"][0]
    object_type = 1.0 if card else (2.0 if target is not None else 0.0)
    object_id = card_number(card) if card else number(target) / 60.0
    result.extend([
        amount / 10000.0,
        tile / 60.0,
        card_number(card),
        math.log1p(len(payload.get("tiles", []))) / 5.0,
        1.0 if payload.get("yes") else 0.0,
        math.log1p(action_count) / 3.0,
        object_type,
        object_id,
        amount / 10000.0,
        number(target) / 60.0,
    ])
    return result


def player_features(player):
    return [
        number(player.get("money")) / 10000.0,
        number(player.get("assets")) / 10000.0,
        number(player.get("hand")) / 10.0,
        number(player.get("draw")) / 10.0,
        len(player.get("field", [])) / 10.0,
        1.0 if player.get("bankrupt") else 0.0,
        1.0 if player.get("left") else 0.0,
    ]


def decision_features(decision):
    view = decision["view"]
    state = view.get("state", {})
    players = state.get("players", [])
    seat = int(decision.get("seat", 0))
    own = players[seat] if seat < len(players) else {}
    others = [p for i, p in enumerate(players) if i != seat]
    current = players[state.get("turn", 0)] if 0 <= state.get("turn", 0) < len(players) else own
    n = len(players)
    own_features = player_features(own)
    own_money = number(own.get("money"))
    own_assets = number(own.get("assets"))
    max_other_money = max([number(p.get("money")) for p in others], default=own_money)
    max_other_assets = max([number(p.get("assets")) for p in others], default=own_assets)
    if others:
        opponent_features = [
            sum(number(p.get("money")) for p in others) / len(others) / 10000.0,
            max(number(p.get("money")) for p in others) / 10000.0,
            sum(number(p.get("hand")) for p in others) / len(others) / 10.0,
            sum(number(p.get("assets")) for p in others) / len(others) / 10000.0,
            max(len(p.get("field", [])) for p in others) / 10.0,
            sum(not p.get("bankrupt") and not p.get("left") for p in others) / len(others),
        ]
        opponent_field_mean = sum(len(p.get("field", [])) for p in others) / len(others) / 10.0
        opponent_discard_max = max(len(p.get("discard", [])) for p in others) / 10.0
    else:
        opponent_features = [0.0] * 6
        opponent_field_mean = opponent_discard_max = 0.0
    global_features = [
        n / 10.0,
        number(state.get("round")) / 200.0,
        number(state.get("turn")) / 10.0,
        number(state.get("step")) / 10.0,
        seat / max(n, 1),
        len(view.get("hand", [])) / 10.0,
        len(view.get("draw", [])) / 10.0,
        1.0 if state.get("prompt", {}).get("id", 0) else 0.0,
        1.0 if state.get("vote", {}).get("id", 0) else 0.0,
        number(own.get("pos")) / 60.0,
        number(state.get("landed")) / 60.0,
        1.0 if state.get("turn") == seat else 0.0,
        1.0 if state.get("canRollHere") else 0.0,
        1.0 if state.get("canEndHere") else 0.0,
        1.0 if state.get("mainMoved") else 0.0,
        1.0 if state.get("busy") else 0.0,
        number(state.get("playedCount")) / 10.0,
        sum(bool(x) for x in view.get("playable", [])) / 10.0,
        len(view.get("skills", [])) / 10.0,
        len(own.get("discard", [])) / 10.0,
        number(own.get("score")) / 10000.0,
        number(own.get("rank")) / 10.0,
        1.0 if own.get("pos") == state.get("landed") else 0.0,
        (own_money - max_other_money) / 10000.0,
        (own_assets - max_other_assets) / 10000.0,
        number(current.get("money")) / 10000.0,
        number(current.get("assets")) / 10000.0,
        number(current.get("pos")) / 60.0,
        opponent_field_mean,
        opponent_discard_max,
        1.0 if number(state.get("round")) > 20 else 0.0,
    ]
    base = global_features + own_features + opponent_features
    return [base + action_features(action, len(decision["actions"])) for action in decision["actions"]]


def load_games(path):
    with path.open() as f:
        for line in f:
            if line.strip():
                yield json.loads(line)


def score(weights, features):
    return sum(w * x for w, x in zip(weights, features))


def predict(weights, features, prior=None):
    logits = [score(weights, row) for row in features]
    if prior is not None:
        logits = [logit + math.log(max(value, 1e-6)) for logit, value in zip(logits, prior)]
    top = max(logits)
    probs = [math.exp(x - top) for x in logits]
    total = sum(probs)
    return [x / total for x in probs]


def split_games(games):
    """Stratified deterministic holdout: every fifth game per player count."""
    groups = {}
    for game in games:
        groups.setdefault(game["players"], []).append(game)
    train_games = []
    validation_games = []
    for players in sorted(groups):
        for index, game in enumerate(groups[players]):
            if index % 5 == 4:
                validation_games.append(game)
            else:
                train_games.append(game)
    return train_games, validation_games


def train(games, epochs, learning_rate, l2, seed, residual=False):
    samples = []
    for game in games:
        for decision in game["decisions"]:
            target = decision.get("teacherIndex", decision["actionIndex"])
            if 0 <= target < len(decision["actions"]):
                prior = decision.get("priors") if residual else None
                if prior is not None and len(prior) != len(decision["actions"]):
                    prior = [1.0] * len(decision["actions"])
                samples.append((decision_features(decision), target, prior))
    if not samples:
        raise ValueError("no decisions")
    width = len(samples[0][0][0])
    weights = [0.0] * width
    rng = random.Random(seed)
    for _ in range(epochs):
        rng.shuffle(samples)
        for features, target, prior in samples:
            probs = predict(weights, features, prior)
            for row, probability in zip(features, probs):
                gradient = probability - (1.0 if row is features[target] else 0.0)
                for j, x in enumerate(row):
                    weights[j] -= learning_rate * (gradient * x + l2 * weights[j])
    return weights


def accuracy(weights, games, residual=False):
    correct = total = 0
    for game in games:
        for decision in game["decisions"]:
            target = decision.get("teacherIndex", decision["actionIndex"])
            if not 0 <= target < len(decision["actions"]):
                continue
            prior = decision.get("priors") if residual else None
            probs = predict(weights, decision_features(decision), prior)
            correct += max(range(len(probs)), key=probs.__getitem__) == target
            total += 1
    return correct / total if total else 0.0


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("input", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--epochs", type=int, default=5)
    parser.add_argument("--learning-rate", type=float, default=0.05)
    parser.add_argument("--l2", type=float, default=1e-5)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--residual", action="store_true")
    parser.add_argument("--fallback-margin", type=float)
    args = parser.parse_args()
    games = list(load_games(args.input))
    if not games:
        raise SystemExit("no games")
    train_games, validation_games = split_games(games)
    weights = train(train_games, args.epochs, args.learning_rate, args.l2, args.seed, args.residual)
    model = {
        "version": 1,
        "feature": "global-own-opponent-summary-v2",
        "weights": weights,
        "residual": args.residual,
        "fallbackMargin": args.fallback_margin,
        "trainGames": len(train_games),
        "validationGames": len(validation_games),
        "trainAccuracy": accuracy(weights, train_games, args.residual),
        "validationAccuracy": accuracy(weights, validation_games or train_games, args.residual),
        "decisions": sum(len(g["decisions"]) for g in games),
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(model, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(model, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
