#!/usr/bin/env bash
# S12 timing run along the 16 km -> 0.3 m approach. Run through the exclusive GPU lock:
#   /home/roman/simulate_the_world/tools/gpu-lock spikes/s12c-forest-raster/bench.sh <tag> [quick] [s12 options...]
# Samples GPU power state and clock every 100 ms into $STW_DATA/spikes/s12c-l40s/pstate-<tag>.csv;
# clocks.py keeps only frames whose wall-clock window had every sample at P0 and >= 2,500 MHz.
set -euo pipefail
TAG=$1; shift
Q=""
if [ "${1:-}" = "quick" ]; then Q="--quick"; shift; fi
OUT=${STW_DATA:-/data/stw}/${S12B_DIR:-spikes/s12b}
mkdir -p "$OUT"
BIN=${BIN:-${CARGO_TARGET_DIR:-/data/stw/cargo-target/forest2}/release/s12c-forest}
nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu --format=csv,noheader -lms 100 > "$OUT/pstate-$TAG.csv" &
SMI=$!
echo "== $TAG: $*  load: $(cut -d' ' -f1-3 /proc/loadavg)  sessions: $(who | wc -l)  start $(date -Is)"
"$BIN" bench "$TAG" $Q "$@"
kill $SMI
echo "== $TAG done $(date -Is)  load: $(cut -d' ' -f1-3 /proc/loadavg)"
