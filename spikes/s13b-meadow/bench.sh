#!/usr/bin/env bash
# S13 timing runs. Run through the exclusive GPU lock:
#   /home/roman/simulate_the_world/tools/gpu-lock ./bench.sh [quick] [<tag> "<extra args>"]...
# With no tag arguments it runs the default configuration as "base" (camera observer, sun a).
# Samples GPU power state and clock every 100 ms into $S13_OUT/pstate-<tag>.csv;
# analyze.py keeps only frames rendered at full clock.
set -euo pipefail
cd "$(dirname "$0")"
OUT=${S13_OUT:-/data/stw/out/s13b}
mkdir -p "$OUT"
BIN=${BIN:-${CARGO_TARGET_DIR:-/data/stw/cargo-target/meadow2}/release/s13b-meadow}
Q=""
if [ "${1:-}" = "quick" ]; then Q="--quick"; shift; fi
run() {
  local name=$1; shift
  nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu --format=csv,noheader -lms 100 > "$OUT/pstate-$name.csv" &
  local smi=$!
  echo "== $name: $*  load: $(cut -d' ' -f1-3 /proc/loadavg)  desktop sessions: $(who | wc -l)"
  $BIN bench --tag "$name" $Q "$@" 2>&1 | grep -E "^($name |hero|structure)" || true
  kill $smi
}
if [ $# -eq 0 ]; then
  run base
else
  while [ $# -gt 0 ]; do
    tag=$1; args=${2:-}; shift 2 || shift 1
    # shellcheck disable=SC2086
    run "$tag" $args
  done
fi
