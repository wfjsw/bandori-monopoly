#!/usr/bin/env python3
"""Small NumPy GBDT softmax ranker for dynamic candidate actions.

This is a boosted-stump ranker, not an exact LambdaMART implementation. Each
iteration fits a regression stump to the current per-decision softmax residual.
The exported model is evaluated by bot-core's Rust implementation.
"""
import argparse
import json
import math
from pathlib import Path

import numpy as np

from train_bc import decision_features, load_games, split_games


def target_index(decision):
    return decision.get("teacherIndex", decision["actionIndex"])


def decision_prior(decision, residual):
    if not residual:
        return None
    values = decision.get("priors")
    if values is None or len(values) != len(decision["actions"]):
        values = [1.0] * len(decision["actions"])
    return np.log(np.maximum(np.asarray(values, dtype=float), 1e-6))


def make_samples(games, residual):
    samples = []
    for game in games:
        for decision in game["decisions"]:
            target = target_index(decision)
            if 0 <= target < len(decision["actions"]):
                samples.append((
                    np.asarray(decision_features(decision), dtype=float),
                    target,
                    decision_prior(decision, residual),
                ))
    if not samples:
        raise ValueError("no decisions")
    return samples


def stump_values(tree, features):
    return np.where(features[:, tree["feature"]] <= tree["threshold"], tree["left"], tree["right"])


def scores_for(trees, features):
    if not trees:
        return np.zeros(len(features), dtype=float)
    return sum((stump_values(tree, features) for tree in trees), np.zeros(len(features), dtype=float))


def probabilities(scores):
    shifted = scores - np.max(scores)
    values = np.exp(shifted)
    return values / np.sum(values)


def fit_stump(features, residuals, rng):
    best = None
    best_error = math.inf
    for feature in rng.permutation(features.shape[1]):
        values = features[:, feature]
        thresholds = np.unique(np.quantile(values, [0.1, 0.25, 0.5, 0.75, 0.9]))
        for threshold in thresholds:
            mask = values <= threshold
            if not np.any(mask) or np.all(mask):
                continue
            left = float(np.mean(residuals[mask]))
            right = float(np.mean(residuals[~mask]))
            prediction = np.where(mask, left, right)
            error = float(np.sum((residuals - prediction) ** 2))
            if error < best_error:
                best_error = error
                best = {"feature": int(feature), "threshold": float(threshold), "left": left, "right": right}
    return best


def train(games, tree_count, learning_rate, residual, seed):
    samples = make_samples(games, residual)
    trees = []
    scores = []
    for features, _, prior in samples:
        scores.append(np.zeros(len(features), dtype=float) if prior is None else prior.copy())
    rng = np.random.default_rng(seed)
    for _ in range(tree_count):
        all_features = []
        all_residuals = []
        for (features, target, _), score in zip(samples, scores):
            expected = np.zeros(len(features), dtype=float)
            expected[target] = 1.0
            all_features.append(features)
            all_residuals.append(expected - probabilities(score))
        features = np.concatenate(all_features)
        residuals = np.concatenate(all_residuals)
        stump = fit_stump(features, residuals, rng)
        if stump is None:
            break
        stump = dict(stump)
        stump["left"] *= learning_rate
        stump["right"] *= learning_rate
        trees.append(stump)
        for index, (sample_features, _, _) in enumerate(samples):
            scores[index] += stump_values(stump, sample_features)
    return trees


def accuracy(trees, games, residual):
    correct = total = 0
    for features, target, prior in make_samples(games, residual):
        score = scores_for(trees, features)
        if prior is not None:
            score = score + prior
        correct += int(np.argmax(score) == target)
        total += 1
    return correct / total if total else 0.0


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("input", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--trees", type=int, default=40)
    parser.add_argument("--learning-rate", type=float, default=0.1)
    parser.add_argument("--residual", action="store_true")
    parser.add_argument("--fallback-margin", type=float)
    parser.add_argument("--seed", type=int, default=1)
    args = parser.parse_args()
    games = list(load_games(args.input))
    if not games:
        raise SystemExit("no games")
    train_games, validation_games = split_games(games)
    trees = train(train_games, args.trees, args.learning_rate, args.residual, args.seed)
    model = {
        "version": 1,
        "feature": "global-own-opponent-summary-v2",
        "trees": trees,
        "residual": args.residual,
        "fallbackMargin": args.fallback_margin,
        "trainGames": len(train_games),
        "validationGames": len(validation_games),
        "trainAccuracy": accuracy(trees, train_games, args.residual),
        "validationAccuracy": accuracy(trees, validation_games or train_games, args.residual),
        "decisions": sum(len(game["decisions"]) for game in games),
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(model, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(model, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
