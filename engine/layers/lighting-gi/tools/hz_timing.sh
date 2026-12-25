#!/bin/bash
# lighting.horizon / lighting.sun timing at the owner view (lighting-gi-0016), on the pod:
#   tools/remote layers/lighting-gi/tools/hz_timing.sh OUT "name|env assignments" ...
# Exclusive gpu-lock (a timing run), nvidia-smi clocks every 100 ms, apps/stw/scripts/spin.txt
# (two fast turns from a standstill) at 20:30 MDT, unpaced.
set -euo pipefail
OUT=${1:?out dir}; shift
export CARGO_TARGET_DIR=${STW_SHM_TARGET:-/root/target-shadow1}
nice -n 19 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8 || true
BIN=$CARGO_TARGET_DIR/release/stw
for v in "$@"; do
  IFS='|' read -r name envs <<< "$v"
  mkdir -p "$OUT/$name"
  nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu --format=csv,noheader -lms 100 > "$OUT/$name/clocks.csv" & SMI=$!
  env ${envs:-STW_NOOP=1} tools/gpu-lock timeout -k 10 300 "$BIN" --headless --no-hud --materials analytic --trees --grass \
    --stand 40.701214,-111.858794,156,2 --eye 2 --utc 2012-06-26T02:30 --size 1920x1080 --fov 40 \
    --input-script ${SCRIPT:-apps/stw/scripts/spin.txt} --stats "$OUT/$name/stats.jsonl" > "$OUT/$name/log.txt" 2>&1 || echo "$name failed"
  kill $SMI 2>/dev/null || true
done
