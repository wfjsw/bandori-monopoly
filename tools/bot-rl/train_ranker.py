#!/usr/bin/env python3
"""Train a small nonlinear candidate ranker, with optional residual prior.

The MLP uses the same public 41-feature candidate rows as train_bc.py. It
supports arbitrary player counts and candidate counts without fixed action
slots. Only Python's standard library is required.
"""
import argparse
import json
import math
import random
from pathlib import Path

from train_bc import decision_features, load_games, split_games


def target_index(decision):
    return decision.get("teacherIndex", decision["actionIndex"])


def priors(decision, residual):
    if not residual:
        return None
    values = decision.get("priors")
    if values is None or len(values) != len(decision["actions"]):
        values = [1.0] * len(decision["actions"])
    return [max(float(value), 1e-6) for value in values]


def softmax(logits):
    top = max(logits)
    values = [math.exp(value - top) for value in logits]
    total = sum(values)
    return [value / total for value in values]


def forward(model, features, prior=None):
    hidden = model["mlp"]
    width = len(features[0])
    hidden_values = []
    for row in features:
        values = []
        for j in range(hidden["hidden"]):
            value = hidden["b1"][j]
            offset = j * width
            for i, feature in enumerate(row):
                value += hidden["w1"][offset + i] * feature
            values.append(max(0.0, value))
        hidden_values.append(values)
    logits = [
        hidden["b2"] + sum(hidden["w2"][j] * values[j] for j in range(hidden["hidden"]))
        for values in hidden_values
    ]
    if prior is not None:
        logits = [logit + math.log(value) for logit, value in zip(logits, prior)]
    return softmax(logits)


def train(games, hidden, epochs, learning_rate, l2, seed, residual):
    samples = []
    for game in games:
        for decision in game["decisions"]:
            target = target_index(decision)
            if 0 <= target < len(decision["actions"]):
                samples.append((decision_features(decision), target, priors(decision, residual)))
    if not samples:
        raise ValueError("no decisions")
    width = len(samples[0][0][0])
    rng = random.Random(seed)
    model = {
        "mlp": {
            "hidden": hidden,
            "inputWidth": width,
            "w1": [rng.uniform(-0.05, 0.05) for _ in range(hidden * width)],
            "b1": [0.0] * hidden,
            "w2": [rng.uniform(-0.05, 0.05) for _ in range(hidden)],
            "b2": 0.0,
        }
    }
    for _ in range(epochs):
        rng.shuffle(samples)
        for features, target, prior in samples:
            values = model["mlp"]
            hidden_values = []
            for row in features:
                row_values = []
                for j in range(hidden):
                    value = values["b1"][j]
                    offset = j * width
                    for i, feature in enumerate(row):
                        value += values["w1"][offset + i] * feature
                    row_values.append(max(0.0, value))
                hidden_values.append(row_values)
            logits = [
                values["b2"] + sum(values["w2"][j] * row[j] for j in range(hidden))
                for row in hidden_values
            ]
            if prior is not None:
                logits = [logit + math.log(value) for logit, value in zip(logits, prior)]
            probabilities = softmax(logits)
            for action_index, row in enumerate(features):
                gradient = probabilities[action_index] - (1.0 if action_index == target else 0.0)
                for j in range(hidden):
                    old_w2 = values["w2"][j]
                    hidden_gradient = gradient * old_w2
                    values["w2"][j] -= learning_rate * (gradient * hidden_values[action_index][j] + l2 * old_w2)
                    if hidden_values[action_index][j] > 0.0:
                        offset = j * width
                        for i, feature in enumerate(row):
                            values["w1"][offset + i] -= learning_rate * (
                                hidden_gradient * feature + l2 * values["w1"][offset + i]
                            )
                        values["b1"][j] -= learning_rate * hidden_gradient
                values["b2"] -= learning_rate * gradient
    return model


def accuracy(model, games, residual):
    correct = total = 0
    for game in games:
        for decision in game["decisions"]:
            target = target_index(decision)
            if not 0 <= target < len(decision["actions"]):
                continue
            probabilities = forward(model, decision_features(decision), priors(decision, residual))
            correct += max(range(len(probabilities)), key=probabilities.__getitem__) == target
            total += 1
    return correct / total if total else 0.0


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("input", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--hidden", type=int, default=16)
    parser.add_argument("--epochs", type=int, default=3)
    parser.add_argument("--learning-rate", type=float, default=0.01)
    parser.add_argument("--l2", type=float, default=1e-5)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--residual", action="store_true")
    parser.add_argument("--fallback-margin", type=float)
    args = parser.parse_args()
    if args.hidden <= 0:
        raise SystemExit("hidden must be positive")
    games = list(load_games(args.input))
    if not games:
        raise SystemExit("no games")
    train_games, validation_games = split_games(games)
    model = train(
        train_games,
        args.hidden,
        args.epochs,
        args.learning_rate,
        args.l2,
        args.seed,
        args.residual,
    )
    model.update({
        "version": 1,
        "feature": "global-own-opponent-summary-v2",
        "residual": args.residual,
        "fallbackMargin": args.fallback_margin,
        "trainGames": len(train_games),
        "validationGames": len(validation_games),
        "trainAccuracy": accuracy(model, train_games, args.residual),
        "validationAccuracy": accuracy(model, validation_games or train_games, args.residual),
        "decisions": sum(len(game["decisions"]) for game in games),
    })
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(model, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(model, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
