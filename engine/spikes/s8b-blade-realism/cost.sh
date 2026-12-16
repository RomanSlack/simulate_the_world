#!/usr/bin/env bash
# S8b cost run: 1920x1080 zoom (1 m to 10 um), N frames spread over the whole
# path, 3 reps per frame (min of reps 2-3), adaptive heater, nvidia-smi every
# 100 ms. Run under the exclusive lock:
#   /home/roman/simulate_the_world/tools/gpu-lock ./cost.sh <tag> [frames] [extra args]
# then: python3 score.py cost <tag>
set -euo pipefail
cd "$(dirname "$0")"
OUT=../../out/s8b
mkdir -p "$OUT"
TAG=$1
N=${2:-300}
shift
shift || true
nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu --format=csv,noheader -lms 100 > "$OUT/pstate-$TAG.csv" &
SMI=$!
echo "== cost $TAG  load: $(cut -d' ' -f1-3 /proc/loadavg)"
"${BIN:-./target/release/s8b-blade-realism}" zoom --frames "$N" --reps 3 --tag "$TAG" "$@" 2>&1 | grep -E "^zoom" || true
kill $SMI
