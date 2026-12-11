#!/usr/bin/env bash
# S10 timing runs: the 10 m -> 1 mm descent for each site at 1920x1080.
# Takes the exclusive GPU lock once per site (each hold about 5 minutes):
#   ./bench.sh [quick] [tag] [extra descent args, e.g. --frames 600 --contact]
# Samples GPU power state and clock every 100 ms into out/s10/pstate-<site>-<tag>.csv;
# py/analyze.py keeps only frames rendered at P0 and >= 2,500 MHz.
set -euo pipefail
cd "$(dirname "$0")"
OUT=../../out/s10
LOCK=../../tools/gpu-lock
mkdir -p "$OUT"
BIN=${S10_BIN:-/data/stw/spikes/s10/target/release/s10-ground-surface}
Q=""
if [ "${1:-}" = "quick" ]; then Q="--quick"; shift; fi
TAG=${1:-base}
shift || true
for site in talus oak fan; do
  echo "== $site $TAG load: $(cut -d' ' -f1-3 /proc/loadavg)"
  $LOCK bash -c '
    nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu,power.draw,clocks_event_reasons.active --format=csv,noheader -lms 100 > "$1" &
    smi=$!
    "${@:2}" 2>&1 | grep -E "^descent" || true
    kill $smi' _ "$OUT/pstate-$site-$TAG.csv" "$BIN" descent --site "$site" $Q --tag "$TAG" "$@"
done
