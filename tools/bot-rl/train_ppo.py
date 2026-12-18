#!/usr/bin/env python3
"""PPO-style updates for the linear candidate policy, with a central critic.

The first batch can come from collect_bc. Its behaviour policy is the supplied
BC model; the PPO ratio is computed against that fixed behaviour model. The
critic reads the optional privileged World snapshot, while the actor features
remain SeatView-only. No third-party packages are required.
"""

import argparse
import json
import math
import random
from pathlib import Path

from train_bc import accuracy, decision_features, load_games, predict


def dot(weights, features):
    return sum(w * x for w, x in zip(weights, features))


def critic_features(decision, seat=None):
    world = decision.get("critic") or {}
    state = world.get("st", decision["view"].get("state", {}))
    players = state.get("players", [])
    seat = decision.get("seat", 0) if seat is None else seat
    own = players[seat] if seat < len(players) else {}
    others = [p for i, p in enumerate(players) if i != seat]
    hidden = world.get("hidden", [])

    def hidden_features(i):
        zone = hidden[i] if i < len(hidden) else {}
        return [
            len(zone.get("hand", [])) / 10.0,
            len(zone.get("deck", [])) / 10.0,
            len(zone.get("graveyard", [])) / 10.0,
        ]

    def public(p):
        return [
            float(p.get("money", 0)) / 10000.0,
            float(p.get("assets", 0)) / 10000.0,
            float(p.get("hand", 0)) / 10.0,
            len(p.get("field", [])) / 10.0,
            1.0 if p.get("bankrupt") else 0.0,
            1.0 if p.get("left") else 0.0,
        ]

    opponent = [0.0] * 6
    if others:
        opponent = [
            sum(float(p.get("money", 0)) for p in others) / len(others) / 10000.0,
            max(float(p.get("money", 0)) for p in others) / 10000.0,
            sum(float(p.get("hand", 0)) for p in others) / len(others) / 10.0,
            sum(float(p.get("assets", 0)) for p in others) / len(others) / 10000.0,
            max(len(p.get("field", [])) for p in others) / 10.0,
            sum(not p.get("bankrupt") and not p.get("left") for p in others) / len(others),
        ]
    other_hidden = [0.0] * 3
    if others:
        other_hidden = [
            sum(hidden_features(i)[k] for i in range(len(players)) if i != seat) / len(others)
            for k in range(3)
        ]
    return [
        len(players) / 10.0,
        float(state.get("round", 0)) / 200.0,
        seat / max(len(players), 1),
        1.0 if decision.get("critic") else 0.0,
    ] + public(own) + opponent + hidden_features(seat) + other_hidden


def policy_logprob(weights, features, target):
    probs = predict(weights, features)
    return math.log(max(probs[target], 1e-12))


def make_samples(games, behaviour, values, gamma, lam):
    samples = []
    for game in games:
        for seat in range(game["players"]):
            trajectory = [d for d in game["decisions"] if d["seat"] == seat]
            advantage = 0.0
            next_value = 0.0
            for index in range(len(trajectory) - 1, -1, -1):
                decision = trajectory[index]
                actor = decision_features(decision)
                critic = critic_features(decision)
                value = dot(values, critic)
                reward = game["rewards"][seat] if index == len(trajectory) - 1 else 0.0
                delta = reward + gamma * next_value - value
                advantage = delta + gamma * lam * advantage
                samples.append({
                    "actor": actor,
                    "critic": critic,
                    "target": decision["actionIndex"],
                    "oldLogp": decision.get("behaviorLogProb", policy_logprob(behaviour, actor, decision["actionIndex"])),
                    "advantage": advantage,
                    "return": advantage + value,
                })
                next_value = value
    if samples:
        mean = sum(s["advantage"] for s in samples) / len(samples)
        variance = sum((s["advantage"] - mean) ** 2 for s in samples) / len(samples)
        scale = math.sqrt(variance) + 1e-8
        for sample in samples:
            sample["advantage"] = (sample["advantage"] - mean) / scale
    return samples


def ppo_epoch(samples, policy, values, args):
    for sample in samples:
        actor, critic = sample["actor"], sample["critic"]
        target, advantage = sample["target"], sample["advantage"]
        probs = predict(policy, actor)
        new_logp = math.log(max(probs[target], 1e-12))
        ratio = math.exp(max(-20.0, min(20.0, new_logp - sample["oldLogp"])))
        clipped = min(1.0 + args.clip, max(1.0 - args.clip, ratio))
        coefficient = ratio if ratio * advantage <= clipped * advantage else 0.0
        for action_index, row in enumerate(actor):
            direction = (1.0 if action_index == target else 0.0) - probs[action_index]
            factor = coefficient * advantage * direction
            for j, x in enumerate(row):
                policy[j] += args.policy_lr * factor * x
        error = sample["return"] - dot(values, critic)
        for j, x in enumerate(critic):
            values[j] += args.value_lr * error * x


def value_vector(weights, decision):
    return [dot(weights, critic_features(decision, seat)) for seat in range(len(decision["view"]["state"]["players"]))]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("input", type=Path)
    parser.add_argument("--behaviour", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--epochs", type=int, default=4)
    parser.add_argument("--gamma", type=float, default=0.99)
    parser.add_argument("--lam", type=float, default=0.95)
    parser.add_argument("--clip", type=float, default=0.2)
    parser.add_argument("--policy-lr", type=float, default=0.01)
    parser.add_argument("--value-lr", type=float, default=0.02)
    parser.add_argument("--seed", type=int, default=1)
    args = parser.parse_args()
    games = list(load_games(args.input))
    behaviour_model = json.loads(args.behaviour.read_text())
    behaviour = behaviour_model.get("policyWeights", behaviour_model.get("weights"))
    policy = behaviour[:]
    split = max(1, int(len(games) * 0.8))
    train_games, validation_games = games[:split], games[split:]
    width = len(critic_features(train_games[0]["decisions"][0]))
    values = [0.0] * width
    rng = random.Random(args.seed)
    for _ in range(args.epochs):
        samples = make_samples(train_games, behaviour, values, args.gamma, args.lam)
        rng.shuffle(samples)
        ppo_epoch(samples, policy, values, args)
    final_samples = make_samples(train_games, behaviour, values, args.gamma, args.lam)
    mse = sum((s["return"] - dot(values, s["critic"])) ** 2 for s in final_samples) / max(len(final_samples), 1)
    example = next((d for g in validation_games or train_games for d in g["decisions"]), train_games[0]["decisions"][0])
    result = {
        "version": 1,
        "algorithm": "ppo-linear-central-critic-v1",
        "policyWeights": policy,
        "valueWeights": values,
        "trainGames": len(train_games),
        "validationGames": len(validation_games),
        "decisions": sum(len(g["decisions"]) for g in games),
        "trainAccuracy": accuracy(policy, train_games),
        "validationAccuracy": accuracy(policy, validation_games or train_games),
        "valueMse": mse,
        "valueVectorExample": value_vector(values, example),
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
