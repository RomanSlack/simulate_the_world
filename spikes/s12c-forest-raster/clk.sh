#!/usr/bin/env bash
# Run a command while sampling GPU power state and clock every 100 ms (AGENTS.md: trust only full-clock timings).
#   tools/gpu-lock spikes/s12c-forest-raster/clk.sh <tag> <command...>
# Writes $STW_DATA/spikes/s12c-l40s/pstate-<tag>.csv and prints load, then a clock summary.
set -euo pipefail
TAG=$1; shift
OUT=${STW_DATA:-/data/stw}/${S12B_DIR:-spikes/s12b}
mkdir -p "$OUT"
nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu --format=csv,noheader -lms 100 > "$OUT/pstate-$TAG.csv" &
SMI=$!
echo "== $TAG: $*  load: $(cut -d' ' -f1-3 /proc/loadavg)  sessions: $(who | wc -l)  start $(date -Is)"
"$@" || true
kill $SMI
python3 "$(dirname "$0")/clocks.py" "$OUT/pstate-$TAG.csv"
echo "== $TAG done $(date -Is)  load: $(cut -d' ' -f1-3 /proc/loadavg)"
