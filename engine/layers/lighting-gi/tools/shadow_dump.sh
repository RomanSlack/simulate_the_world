#!/bin/bash
# Owner-view stills with light buffer dumps (lighting-gi-0014), live engine, on the pod:
#   tools/remote layers/lighting-gi/tools/shadow_dump.sh OUT "name|utc|flags" ...
# A fourth field holds env assignments for that variant (e.g. STW_HZK=4,,70).
# Each variant renders the Valley View owner view (POSE, eye 2 m, fov 40, 1920x1080) at its
# UTC with the profile flags plus its own, and writes shot-00000.ppm and, with
# STW_DUMP_LIGHT=K, light.sun_vis (mean of the last K frames), vis.depth, light.sky_vis,
# color.hdr and the camera (apps/stw main.rs). Shared GPU lock: not a timing run.
set -euo pipefail
OUT=${1:?out dir}; shift
export CARGO_TARGET_DIR=${STW_SHM_TARGET:-/root/target-shadow1}
nice -n 19 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8 || [ "${PIPESTATUS[0]}" = 0 ]
BIN=$CARGO_TARGET_DIR/release/stw
POSE=${POSE:-40.701214,-111.858794,156,2}
BASE=${BASE:---materials analytic --trees --grass}
export STW_DUMP_LIGHT=${STW_DUMP_LIGHT:-8}
mkdir -p "$OUT"
# TIMING=1: exclusive lock and nvidia-smi clock samples every 100 ms (a timing run).
LOCKARG=--shared
[ "${TIMING:-0}" = 1 ] && LOCKARG=
for v in "$@"; do
  IFS='|' read -r name utc flags envs <<< "$v"
  mkdir -p "$OUT/$name"
  [ "${TIMING:-0}" = 1 ] && { nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu --format=csv,noheader -lms 100 > "$OUT/$name/clocks.csv" & SMI=$!; }
  env ${envs:-STW_NOOP=1} tools/gpu-lock $LOCKARG timeout -k 10 600 "$BIN" --headless --no-hud $BASE --stand "$POSE" --eye ${EYE:-2} --utc "$utc" \
    --size ${SIZE:-1920x1080} --fov ${FOV:-40} --shots 0 --warm ${WARM:-90} --shots-dir "$OUT/$name" --stats "$OUT/$name/stats.jsonl" $flags > "$OUT/$name/log.txt" 2>&1 || echo "$name failed"
  [ "${TIMING:-0}" = 1 ] && kill $SMI 2>/dev/null
  grep "shot 0" "$OUT/$name/log.txt" || tail -3 "$OUT/$name/log.txt"
done
