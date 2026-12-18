#!/usr/bin/env bash
# Deterministic N=4 candidate-vs-Standard paired benchmark.
# Override BOT_MODEL to evaluate another checkpoint; all other knobs are fixed.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"
export PYTHONHASHSEED=0

MODEL="${BOT_MODEL:-target/scratch/autoresearch/current-model.json}"
POLICY="${BOT_POLICY:-model}"
THREADS="${BOT_THREADS:-1}"
MODEL_WEIGHT="${BOT_MODEL_WEIGHT:-0.5}"
PLAYBOOK="${BOT_PLAYBOOK:-}"
HIGH_VALUE_ONLY="${BOT_HIGH_VALUE_ONLY:-0}"
GAMES="${BOT_GAMES:-20}"
BUDGET_MS="${BOT_BUDGET_MS:-1}"
MAX_STEPS="${BOT_MAX_STEPS:-100}"
TRAIN_SEED="${BOT_TRAIN_SEED:-1}"
HELDOUT_SEED="${BOT_HELDOUT_SEED:-1001}"
OUT="${AUTORESEARCH_OUT:-target/scratch/autoresearch/evaluation.json}"
CI_OUT="${AUTORESEARCH_CI_OUT:-target/scratch/autoresearch/paired-ci.json}"
TRAIN_OUT="${OUT%.json}-train.json"
HELDOUT_OUT="${OUT%.json}-heldout.json"
TRAIN_CI="${CI_OUT%.json}-train.json"
HELDOUT_CI="${CI_OUT%.json}-heldout.json"
mkdir -p "$(dirname "$OUT")" "$(dirname "$CI_OUT")"

if [[ ! -f "$MODEL" ]]; then
    echo "missing model: $MODEL" >&2
    exit 2
fi

CARGO_TARGET_DIR=target/coord cargo build --offline -p bot-service --release --example strength
EXTRA_ARGS=()
if [[ -n "$PLAYBOOK" ]]; then
    EXTRA_ARGS+=(--playbook "$PLAYBOOK")
fi
if [[ "$HIGH_VALUE_ONLY" == "1" || "$HIGH_VALUE_ONLY" == "true" ]]; then
    EXTRA_ARGS+=(--high-value-only)
fi
for split in train heldout; do
    if [[ "$split" == train ]]; then
        seed="$TRAIN_SEED"
        out="$TRAIN_OUT"
        ci="$TRAIN_CI"
    else
        seed="$HELDOUT_SEED"
        out="$HELDOUT_OUT"
        ci="$HELDOUT_CI"
    fi
    python3 tools/bot-rl/league.py \
        --binary target/coord/release/examples/strength \
        --models "$MODEL" \
        --policy "$POLICY" \
        --threads "$THREADS" \
        --model-weight "$MODEL_WEIGHT" \
        --opponent-policy standard \
        --budget-ms "$BUDGET_MS" \
        --players 4 \
        --games "$GAMES" \
        --max-rounds 200 \
        --max-steps "$MAX_STEPS" \
        --sample \
        --seed "$seed" \
        --out "$out" \
        "${EXTRA_ARGS[@]}" \
        > "${out%.json}.log"
    python3 tools/bot-rl/paired_ci.py "$out" --out "$ci" > "${ci%.json}.log"
done

python3 - "$TRAIN_CI" "$HELDOUT_CI" <<'PY'
import json
import math
import sys
from pathlib import Path

def row(path):
    rows = json.loads(Path(path).read_text())["results"]
    if len(rows) != 1:
        raise SystemExit(f"expected one paired result, got {len(rows)}")
    return rows[0]

train = row(sys.argv[1])
heldout = row(sys.argv[2])
rank = heldout["rank_delta"]["mean"]
score = heldout["score_delta"]["mean"]
if not math.isfinite(rank) or not math.isfinite(score):
    raise SystemExit("non-finite paired metric")
print(f"METRIC rank_delta={rank:.12f}")
print(f"METRIC score_delta={score:.12f}")
print(f"METRIC paired_games={train['n'] + heldout['n']}")
print(f"METRIC heldout_games={heldout['n']}")
print(f"METRIC rank_ci95={heldout['rank_delta']['ci95']:.12f}")
print(f"METRIC score_ci95={heldout['score_delta']['ci95']:.12f}")
print(f"METRIC train_rank_delta={train['rank_delta']['mean']:.12f}")
print(f"METRIC train_score_delta={train['score_delta']['mean']:.12f}")
print(f"METRIC train_rank_ci95={train['rank_delta']['ci95']:.12f}")
PY
