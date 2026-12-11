#!/usr/bin/env bash
# S14 timing run. Run directly, NOT inside gpu-lock:
#   ./bench.sh [quick] [tag]
# Writes one chunk (one target, one sun, a few frames of the 10 km to 0.3 m approach) per line
# to out/s14/todo-bench-<tag>.txt and drains it through queue.sh in exclusive GPU-lock holds of
# about 3.5 minutes. Inside each hold nvidia-smi samples power state and clock every 100 ms
# into out/s14/pstate-<tag>.csv; analyze.py keeps only frames rendered at full clock.
set -uo pipefail
cd "$(dirname "$0")"
OUT=${S14_OUT:-../../out/s14}
mkdir -p "$OUT"
Q=""
NF=60
STEP=5
if [ "${1:-}" = "quick" ]; then Q="quick"; NF=20; shift; fi
TAG=${1:-base}
LIST=$OUT/todo-bench-$TAG.txt
rm -f "$OUT/bench-$TAG.jsonl" "$OUT/pstate-$TAG.csv"
: > "$LIST"
for t in sage oak; do
  for s in Side Hot; do
    for ((f = 0; f < NF; f += STEP)); do
      echo "bench $Q tag=$TAG target=$t sun=$s frames=$f..$((f + STEP))"
    done
  done
done >> "$LIST"
./queue.sh exclusive "$LIST" "$OUT/pstate-$TAG.csv"
