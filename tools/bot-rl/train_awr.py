#!/usr/bin/env python3
"""Advantage-weighted regression for the residual linear candidate policy.

Uses terminal rewards already present in GameRecord, a central linear critic,
and weighted behaviour cloning. No third-party packages are required.
"""
import argparse
import json
import math
import random
from pathlib import Path

from train_bc import accuracy, decision_features, load_games, split_games, predict
from train_ppo import critic_features


def dot(weights, features):
    return sum(weight * value for weight, value in zip(weights, features))


def samples(games, values, gamma, lam, residual):
    result = []
    for game in games:
        for seat in range(game["players"]):
            trajectory = [decision for decision in game["decisions"] if decision["seat"] == seat]
            advantage = 0.0
            next_value = 0.0
            for index in range(len(trajectory) - 1, -1, -1):
                decision = trajectory[index]
                critic = critic_features(decision)
                value = dot(values, critic)
                reward = game["rewards"][seat] if index == len(trajectory) - 1 else 0.0
                delta = reward + gamma * next_value - value
                advantage = delta + gamma * lam * advantage
                target = decision.get("teacherIndex", decision["actionIndex"])
                prior = decision.get("priors") if residual else None
                if prior is not None and len(prior) != len(decision["actions"]):
                    prior = [1.0] * len(decision["actions"])
                result.append({
                    "actor": decision_features(decision),
                    "critic": critic,
                    "target": target,
                    "prior": prior,
                    "advantage": advantage,
                    "return": advantage + value,
                })
                next_value = value
    if result:
        mean = sum(sample["advantage"] for sample in result) / len(result)
        scale = math.sqrt(sum((sample["advantage"] - mean) ** 2 for sample in result) / len(result)) + 1e-8
        for sample in result:
            sample["advantage"] = (sample["advantage"] - mean) / scale
    return result


def train(games, values, args, residual):
    policy = [0.0] * len(decision_features(games[0]["decisions"][0])[0])
    rng = random.Random(args.seed)
    for _ in range(args.epochs):
        batch = samples(games, values, args.gamma, args.lam, residual)
        rng.shuffle(batch)
        for sample in batch:
            weight = min(20.0, math.exp(sample["advantage"] / args.temperature))
            probabilities = predict(policy, sample["actor"], sample["prior"])
            for index, row in enumerate(sample["actor"]):
                direction = (1.0 if index == sample["target"] else 0.0) - probabilities[index]
                for j, value in enumerate(row):
                    policy[j] += args.policy_lr * weight * direction * value
            error = sample["return"] - dot(values, sample["critic"])
            for j, value in enumerate(sample["critic"]):
                values[j] += args.value_lr * error * value
    return policy


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("input", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--epochs", type=int, default=5)
    parser.add_argument("--gamma", type=float, default=0.99)
    parser.add_argument("--lam", type=float, default=0.95)
    parser.add_argument("--temperature", type=float, default=0.5)
    parser.add_argument("--policy-lr", type=float, default=0.01)
    parser.add_argument("--value-lr", type=float, default=0.02)
    parser.add_argument("--residual", action="store_true")
    parser.add_argument("--fallback-margin", type=float)
    parser.add_argument("--seed", type=int, default=1)
    args = parser.parse_args()
    if args.temperature <= 0:
        raise SystemExit("temperature must be positive")
    games = list(load_games(args.input))
    if not games:
        raise SystemExit("no games")
    train_games, validation_games = split_games(games)
    values = [0.0] * len(critic_features(train_games[0]["decisions"][0]))
    policy = train(train_games, values, args, args.residual)
    model = {
        "version": 1,
        "algorithm": "awr-linear-central-critic-v1",
        "feature": "global-own-opponent-summary-v2",
        "weights": policy,
        "valueWeights": values,
        "residual": args.residual,
        "fallbackMargin": args.fallback_margin,
        "trainGames": len(train_games),
        "validationGames": len(validation_games),
        "trainAccuracy": accuracy(policy, train_games, args.residual),
        "validationAccuracy": accuracy(policy, validation_games or train_games, args.residual),
        "decisions": sum(len(game["decisions"]) for game in games),
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(model, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(model, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
