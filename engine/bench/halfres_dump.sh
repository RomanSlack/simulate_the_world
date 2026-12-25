#!/bin/bash
# Raw buffers of the review poses for the half-resolution study (ADR 0308). Needs a scratch build with bench/halfres/dump.patch applied
# (made on 51c05b8e; never merge it). Then: rustc --edition 2024 -O bench/halfres/twin.rs -o twin; CROP=640,600,480,270 ./twin OUT/owner shot-00000 16 8
# and python3 bench/halfres/terms.py OUT/owner shot-00000.
set -u; OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"; . "$(dirname "$0")/swarm_pose.sh"
for n in "$@"; do mkdir -p "$OUT/$n"
  case $n in mid) a="--stand $P,250,-8 --utc 2012-06-25T17:00";; low) a="--stand $P,120,4 --utc 2012-06-26T01:45";; *) a=$(pose "$n");; esac
  tools/gpu-lock --shared timeout 400 env STW_DUMP_LIGHT=8 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --size 1920x1080 --shots 0 --shots-dir "$OUT/$n" --warm "${WARM:-120}" $FULL $a > "$OUT/$n/log.txt" 2>&1 && echo "ok $n" || { echo "FAIL $n"; tail -5 "$OUT/$n/log.txt" | cut -c1-300; }
done
