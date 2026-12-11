#!/usr/bin/env bash
# S8 timing runs. Run through the GPU lock:
#   /home/roman/simulate_the_world/tools/gpu-lock ./bench.sh [quick]   (exclusive)
# Samples GPU power state and clock every 100 ms into out/s8/pstate-<run>.csv;
# analyze.py keeps only frames rendered at full clock.
set -euo pipefail
cd "$(dirname "$0")"
OUT=../../out/s8b
mkdir -p "$OUT"
BIN=./target/release/s8b-blade-realism
Q=""
if [ "${1:-}" = "quick" ]; then Q="--quick"; fi
run() {
  local name=$1; shift
  nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu --format=csv,noheader -lms 100 > "$OUT/pstate-$name.csv" &
  local smi=$!
  echo "== $name: $*  load: $(cut -d' ' -f1-3 /proc/loadavg)"
  $BIN "$@" $Q --tag "$name" 2>&1 | grep -E "^(zoom|handoff at|closeup|determinism)" || true
  kill $smi
}
run base zoom --handoff-mm 40
run norelief zoom --no-relief
run micro zoom --handoff-mm 40 --microscope
run handoff handoff
