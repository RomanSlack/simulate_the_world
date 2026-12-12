#!/bin/bash
# time-slider-0001 batch 2: night with a tripod exposure (--shutter-max 20 s), so the
# handheld camera floor (f/4, 1/30 s, ISO 12,800, EV100 1.9) does not hide what the
# scene holds.
set -uo pipefail
OUT=${1:-out/ts1}
BIN=$CARGO_TARGET_DIR/release/stw
own() { local n=$1 u=$2 hd=$3 p=$4; shift 4
  tools/gpu-lock --shared timeout -k 10 300 $BIN --headless --no-hud --clouds --trees --grass --materials analytic --stand 40.701214,-111.858794,$hd,$p --eye 2 --utc $u --size 960x540 --shots 0 --warm 64 --shutter-max 20 --shots-dir $OUT/own_$n "$@" > $OUT/own_$n.log 2>&1 || echo "own $n failed"; }
own t_moonless    2012-06-26T07:30 156 0
own t_moonless_up 2012-06-26T07:30 180 45 --fov 70
own t_moonlit     2026-10-02T05:00 156 0
own t_moonlit_up  2026-10-02T05:00 94 35 --fov 100
own t_nautical    2012-06-26T04:00 156 0
tools/gpu-lock --shared timeout -k 10 300 $BIN --headless --no-hud --clouds --utc 2026-10-02T05:00 --shutter-max 20 --size 960x540 --shots 0,1200,1800,2400,3000,3600 --warm 30 --shots-dir $OUT/dive_night_tripod > $OUT/dive_night_tripod.log 2>&1 || echo "dive tripod failed"
