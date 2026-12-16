#!/bin/bash
# time-slider-0005 moonlight: owner pose stills (camera and tripod) with and without the
# Moon as the light, plus stats (moon_key, ground light). Run through tools/remote.
set -uo pipefail
OUT=${1:-out/moon}; mkdir -p $OUT
CARGO_BUILD_JOBS=32 nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A9 | head -50
BIN=$CARGO_TARGET_DIR/release/stw
P=(--clouds --trees --grass --materials analytic --size 960x540 --shots 0 --warm 400 --headless --no-hud)
r() { n=$1; shift; tools/gpu-lock --shared timeout -k 10 300 $BIN "${P[@]}" --stats $OUT/$n.jsonl --shots-dir $OUT/$n "$@" > $OUT/$n.log 2>&1 || { echo "$n failed"; grep -A3 panick $OUT/$n.log | head -5; }; }
M=(--stand 40.701214,-111.858794,83,12)
r moon_on --utc 2026-10-02T08:00 "${M[@]}"
r moon_off --utc 2026-10-02T08:00 "${M[@]}" --no-moonlight
r moon_tripod --utc 2026-10-02T08:00 "${M[@]}" --shutter-max 8
r moon_west --utc 2026-10-02T08:00 --stand 40.701214,-111.858794,263,3 --shutter-max 8
r full_moon --utc ${FULL:-2026-10-26T07:00} "${M[@]}"
r nomoon --utc 2026-10-12T08:00 "${M[@]}" --shutter-max 8
