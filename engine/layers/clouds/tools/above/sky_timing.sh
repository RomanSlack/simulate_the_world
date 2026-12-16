#!/bin/bash
# clouds-0016: clouds.sky and clouds.march GPU time at the owner view (exclusive lock).
set -uo pipefail
nice -n 19 cargo build --release -q -p stw-app 2>&1 | tail -3
B=/workspace/target/wt-spvaudit/release/stw
rm -rf /workspace/stw/out/c16/skyt
WARM=150 STW=$B EYE=1.7 UTC=${UTC:-2012-06-25T21:00} bash layers/clouds/tools/above/timing.sh /workspace/stw/out/c16/skyt 40.701214,-111.858794,156,2 40 --per-pass 2>&1 | grep -E "clouds\.|clocks"
