#!/bin/bash
# Frame time through wave-field rebuilds (water-lakes-0005): the Gilbert Bay view for 600
# frames with STW_LAKES_WAVES_REBUILD=30 (a rebuild every 30 frames, on the worker thread)
# against the same run without rebuilds. Exclusive lock (frame times are reported).
set -u
OUT=${1:-out/waves_rebuild}
STW=${CARGO_TARGET_DIR:-target}/release/stw
mkdir -p "$OUT"
for arm in steady rebuild; do
  env_=""; [ $arm = rebuild ] && env_="STW_LAKES_WAVES_REBUILD=30"
  tools/gpu-lock env $env_ timeout 280 nice -n 0 "$STW" --headless --no-hud --size 1920x1080 --utc 2026-06-21T19:00 \
    --eye 3 --stand 40.95,-112.35,150,-5 --warm 600 --shots 0 --shots-dir "$OUT/shot_$arm" \
    --stats "$OUT/stats_$arm.jsonl" 2> "$OUT/log_$arm.txt" > /dev/null
  grep -c "built in" "$OUT/log_$arm.txt"
done
