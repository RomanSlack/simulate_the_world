#!/usr/bin/env bash
# S14 timing run. Run through the exclusive GPU lock:
#   ../../tools/gpu-lock ./bench.sh [quick] [tag]
# Samples GPU power state and clock every 100 ms into out/s14/pstate-<tag>.csv;
# analyze.py keeps only frames rendered at full clock.
set -euo pipefail
cd "$(dirname "$0")"
OUT=../../out/s14
mkdir -p "$OUT"
BIN=${CARGO_TARGET_DIR:-/data/stw/cargo-target/s14}/release/s14-shrubland
Q=""
if [ "${1:-}" = "quick" ]; then Q="quick"; shift; fi
TAG=${1:-base}
nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu --format=csv,noheader -lms 100 > "$OUT/pstate-$TAG.csv" &
SMI=$!
echo "== $TAG load: $(cut -d' ' -f1-3 /proc/loadavg)  desktop sessions: $(who | wc -l)"
nvidia-smi --query-compute-apps=pid,process_name,used_memory --format=csv,noheader || true
$BIN bench $Q "tag=$TAG"
kill $SMI
echo "== done load: $(cut -d' ' -f1-3 /proc/loadavg)"
