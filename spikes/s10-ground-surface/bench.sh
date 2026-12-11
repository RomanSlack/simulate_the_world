#!/usr/bin/env bash
# S10 timing runs: the 10 m -> 1 mm descent for each site at 1920x1080.
# Run through the exclusive GPU lock:
#   /home/roman/simulate_the_world/tools/gpu-lock ./bench.sh [quick] [tag]
# Samples GPU power state and clock every 100 ms into out/s10/pstate-<site>-<tag>.csv;
# py/analyze.py keeps only frames rendered at P0 and >= 2,500 MHz.
set -euo pipefail
cd "$(dirname "$0")"
OUT=../../out/s10
mkdir -p "$OUT"
BIN=${S10_BIN:-/data/stw/spikes/s10/target/release/s10-ground-surface}
Q=""
if [ "${1:-}" = "quick" ]; then Q="--quick"; shift; fi
TAG=${1:-base}
shift || true
for site in talus oak fan; do
  nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu --format=csv,noheader -lms 100 > "$OUT/pstate-$site-$TAG.csv" &
  smi=$!
  echo "== $site $TAG load: $(cut -d' ' -f1-3 /proc/loadavg)"
  $BIN descent --site "$site" $Q --tag "$TAG" "$@" 2>&1 | grep -E "^descent" || true
  kill $smi
done
