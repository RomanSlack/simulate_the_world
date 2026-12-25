#!/bin/bash
# vv014 lighting stills (lighting-gi-0010), live engine, on the pod:
#   tools/remote layers/lighting-gi/tools/vv014_light.sh OUT "name|flags" ...
# Each argument is one variant: a name and extra apps/stw flags. All share the vv014 pose
# (POSE, default the guessed pose of trees-conifer-0015 until terrain-0018 solves it), the
# photo's sun (2008-06-12T00:52Z), its framing (fov 16.2, 1920x1285) and the profile flags.
# Builds into /root (container disk; pod /workspace is nearly full, /dev/shm is noexec). Shared GPU lock (not a timing run).
set -euo pipefail
OUT=${1:?out dir}; shift
export CARGO_TARGET_DIR=${STW_SHM_TARGET:-/root/target-rock1}
nice -n 19 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8 || [ "${PIPESTATUS[0]}" = 0 ]
BIN=$CARGO_TARGET_DIR/release/stw
POSE=${POSE:-40.6646,-111.8356,100,9.9}
UTC=${UTC:-2008-06-12T00:52}
BASE=${BASE:---materials analytic --trees --forest}
mkdir -p "$OUT"
# TIMING=1: exclusive lock (a timing run) and nvidia-smi clock samples every 100 ms.
LOCKARG=--shared
[ "${TIMING:-0}" = 1 ] && LOCKARG=
for v in "$@"; do
  name=${v%%|*}; flags=${v#*|}; [ "$flags" = "$v" ] && flags=""
  mkdir -p "$OUT/$name"
 [ "${TIMING:-0}" = 1 ] && { nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu --format=csv,noheader -lms 100 > "$OUT/$name/clocks.csv" & SMI=$!; }
  tools/gpu-lock $LOCKARG timeout 300 "$BIN" --headless --no-hud $BASE --stand "$POSE" --utc "$UTC" \
    --size 1920x1285 --fov 16.2 --shots 0 --warm ${WARM:-160} --shots-dir "$OUT/$name" \
    --stats "$OUT/$name/stats.jsonl" $flags > "$OUT/$name/log.txt" 2>&1 || echo "$name failed"
  [ "${TIMING:-0}" = 1 ] && kill $SMI 2>/dev/null
  tail -1 "$OUT/$name/stats.jsonl" 2>/dev/null | head -c 600; echo
done
