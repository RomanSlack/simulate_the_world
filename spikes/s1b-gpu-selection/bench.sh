#!/usr/bin/env bash
# Full S1b measurement set. Run through the GPU lock:
#   ../../tools/gpu-lock ./bench.sh [suffix]
# Samples GPU power state every 200 ms into out/s1b/pstate<suffix>.csv.
set -euo pipefail
cd "$(dirname "$0")"
S=${1:-}
OUT=../../out/s1b
mkdir -p "$OUT"
BIN=./target/release/s1b-gpu-selection
nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,utilization.gpu --format=csv -lms 200 > "$OUT/pstate$S.csv" &
SMI=$!
trap 'kill $SMI' EXIT
for run in \
  "--target-px 4 --tag px4$S" \
  "--target-px 2 --tag px2$S" \
  "--target-px 2 --sw-px 4 --tag px2-sw4$S" \
  "--target-px 4 --sw-px 4 --tag px4-sw4$S" \
  "--target-px 2 --sel v1 --tag px2-v1$S" \
  "--target-px 4 --sel v1 --tag px4-v1$S" \
  "--target-px 4 --reps 1 --tag px4-reps1$S" \
  "--target-px 2 --reps 1 --tag px2-reps1$S"; do
  echo "== $run  load: $(cut -d' ' -f1-3 /proc/loadavg)"
  $BIN $run 2>&1 | grep -E '^(f0[0-9]{3}|wrote)' | sed -n '1p;5p;$p'
done
# S1 baseline (CPU selection) on the same machine state, with its own power-state log.
if [ -x ../s1-live-geometry/target/release/s1-live-geometry ]; then
  kill $SMI
  nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,utilization.gpu --format=csv -lms 200 > "$OUT/pstate-s1$S.csv" &
  SMI=$!
  for px in 4 2; do
    echo "== S1 --target-px $px  load: $(cut -d' ' -f1-3 /proc/loadavg)"
    ../s1-live-geometry/target/release/s1-live-geometry --target-px $px --tag base-px$px$S 2>&1 | tail -1
  done
fi
