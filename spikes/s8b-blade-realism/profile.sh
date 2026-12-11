#!/usr/bin/env bash
# S8b cost breakdown at single zoom points (exclusive lock; clock logged):
#   /home/roman/simulate_the_world/tools/gpu-lock ./profile.sh <bin> <t> "<config 1 args>" "<config 2 args>" ...
# Each config is rendered 5 times (3 reps each, min of reps 2-3); prints the median.
set -euo pipefail
cd "$(dirname "$0")"
BIN=$1
T=$2
shift 2
for cfg in "$@"; do
  ms=()
  for k in 1 2 3 4 5; do
    # shellcheck disable=SC2086
    m=$($BIN at "$T" $cfg --tag prof 2>&1 | sed -n 's/.*main \([0-9.]*\) ms.*/\1/p')
    ms+=("$m")
  done
  clk=$(nvidia-smi --query-gpu=pstate,clocks.gr --format=csv,noheader)
  med=$(printf '%s\n' "${ms[@]}" | sort -n | sed -n 3p)
  echo "t $T [$cfg] main median $med ms (runs: ${ms[*]}; clock after: $clk)"
done
