#!/bin/bash
# time-slider-0003 night look: owner pose with the default (auto) observer, eye and camera,
# from golden hour to night; tripod camera for reference. Run through tools/remote.
set -uo pipefail
OUT=${1:-out/ts3}; TAG=${2:-x}; mkdir -p $OUT
CARGO_BUILD_JOBS=32 nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A7
BIN=$CARGO_TARGET_DIR/release/stw
P=(--clouds --trees --grass --materials analytic --stand 40.701214,-111.858794,156,2)
own() { local n=$1; shift
  tools/gpu-lock --shared timeout -k 10 300 $BIN --headless --no-hud "${P[@]}" --size 960x540 --shots 0 --warm 400 --stats $OUT/${TAG}_$n.jsonl --shots-dir $OUT/${TAG}_$n "$@" > $OUT/${TAG}_$n.log 2>&1 || echo "$n failed"; }
for t in 03:10 03:30 03:50 04:20 05:30 07:30; do own "auto_$t" --utc 2012-06-26T$t; done
own camera_0730 --utc 2012-06-26T07:30 --observer camera
own tripod_0730 --utc 2012-06-26T07:30 --observer camera --shutter-max 20
own up_0730 --utc 2012-06-26T07:30 --stand 40.701214,-111.858794,180,45 --fov 70
own moon_0800 --utc 2026-10-02T08:00
own moonup_0800 --utc 2026-10-02T08:00 --stand 40.701214,-111.858794,83,30 --fov 60
