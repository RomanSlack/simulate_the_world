#!/bin/bash
# clouds-0016: clouds.shadow GPU time per STW_SHADOW setting at the owner view (exclusive lock).
set -uo pipefail
nice -n 19 cargo build --release -q -p stw-app 2>&1 | tail -3
B=/workspace/target/wt-spvaudit/release/stw
U=${UTC:-2012-06-25T21:00}
for c in ${CONFIGS:-base}; do
  [ "$c" = base ] && cc="" || cc="$c"
  rm -rf /workspace/stw/out/c16/sw_$c
  STW_SHADOW="$cc" WARM=150 STW=$B EYE=1.7 UTC=$U bash layers/clouds/tools/above/timing.sh /workspace/stw/out/c16/sw_$c 40.701214,-111.858794,156,2 40 --per-pass 2>&1 | grep -E "clouds.shadow|clocks" | sed "s/^/$c /"
done
