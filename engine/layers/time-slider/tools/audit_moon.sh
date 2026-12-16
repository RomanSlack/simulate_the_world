#!/bin/bash
# time-slider-0001 batch 3: a real moonlit night (2026-10-02T08:00Z: Moon about 38 deg up at
# azimuth 83, 64% lit; sun -52), 20 s tripod and handheld.
set -uo pipefail
OUT=${1:-out/ts1}
BIN=$CARGO_TARGET_DIR/release/stw
own() { local n=$1 u=$2 hd=$3 p=$4; shift 4
  tools/gpu-lock --shared timeout -k 10 300 $BIN --headless --no-hud --clouds --trees --grass --materials analytic --stand 40.701214,-111.858794,$hd,$p --eye 2 --utc $u --size 960x540 --shots 0 --warm 64 --shots-dir $OUT/own_$n "$@" > $OUT/own_$n.log 2>&1 || echo "own $n failed"; }
own m8_moon_t   2026-10-02T08:00 83 30 --fov 60 --shutter-max 20
own m8_owner_t  2026-10-02T08:00 156 0 --shutter-max 20
own m8_moon_h   2026-10-02T08:00 83 30 --fov 60
