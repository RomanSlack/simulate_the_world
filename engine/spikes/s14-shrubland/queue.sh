#!/usr/bin/env bash
# Drain a list of s14-shrubland invocations (one argument list per line) through the GPU lock in
# holds of at most about BUDGET seconds (AGENTS.md: keep each hold to about 5 minutes):
#   ./queue.sh shared|exclusive LIST [PSTATE_CSV]
# Each hold runs lines until the budget is spent, removing each line when it finishes, so the
# queue survives interruption and a rerun resumes. Exclusive holds also sample the GPU power
# state and clock every 100 ms into PSTATE_CSV (stopped before the hold ends).
set -uo pipefail
cd "$(dirname "$0")"
BIN=${CARGO_TARGET_DIR:-/data/stw/cargo-target/s14}/release/s14-shrubland
BUDGET=${BUDGET:-210}
if [ "${1:-}" = "--drain" ]; then
  LIST=$2
  PS=${3:-}
  SMI=""
  if [ -n "$PS" ]; then
    nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu --format=csv,noheader -lms 100 >> "$PS" &
    SMI=$!
    echo "load: $(cut -d' ' -f1-3 /proc/loadavg)  sessions: $(who | wc -l)"
  fi
  start=$SECONDS
  while [ -s "$LIST" ] && (( SECONDS - start < BUDGET )); do
    line=$(head -n 1 "$LIST")
    echo "== $(date +%T) $line"
    # shellcheck disable=SC2086
    timeout 150 "$BIN" $line || echo "!! failed ($?): $line"
    sed -i 1d "$LIST"
  done
  [ -n "$SMI" ] && kill "$SMI"
  exit 0
fi
MODE=$1
LIST=$2
PS=${3:-}
while [ -s "$LIST" ]; do
  if [ "$MODE" = "shared" ]; then
    ../../tools/gpu-lock --shared ./queue.sh --drain "$LIST"
  else
    ../../tools/gpu-lock ./queue.sh --drain "$LIST" "$PS"
  fi
done
echo "== $(date +%T) queue empty: $LIST"
