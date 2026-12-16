#!/bin/bash
# time-slider-0001 batch: build, Dive recordings (day/sunset/night, clouds on and off),
# Dive stills, owner-pose stills. Run through tools/remote; each render is its own short
# shared gpu-lock hold.
set -uo pipefail
OUT=${1:-out/ts1}
D=layers/time-slider/tools
CARGO_BUILD_JOBS=24 nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished"
BIN=$CARGO_TARGET_DIR/release/stw
DAY=2026-10-01T22:30; SUNSET=2026-10-02T01:00; NIGHT=2026-10-02T05:00
$D/audit_dive.sh $OUT day_clouds --clouds --utc $DAY
$D/audit_dive.sh $OUT day_noclouds --utc $DAY
$D/audit_dive.sh $OUT sunset_clouds --clouds --utc $SUNSET
$D/audit_dive.sh $OUT sunset_noclouds --utc $SUNSET
$D/audit_dive.sh $OUT night_clouds --clouds --utc $NIGHT
# Dive stills (warm 30 like orbit_shots_check)
for t in day:$DAY sunset:$SUNSET night:$NIGHT; do
  n=${t%%:*}; u=${t#*:}
  tools/gpu-lock --shared timeout -k 10 300 $BIN --headless --no-hud --clouds --utc $u --size 960x540 --shots 0,600,1200,1800,2400,3000,3600,4000 --warm 30 --shots-dir $OUT/dive_$n > $OUT/dive_$n.log 2>&1 || echo "dive stills $n failed"
done
# Owner pose (Valley View world date) and a moonlit night on the default Dive date.
own() { # name utc heading pitch [extra]
  local n=$1 u=$2 hd=$3 p=$4; shift 4
  tools/gpu-lock --shared timeout -k 10 300 $BIN --headless --no-hud --clouds --trees --grass --materials analytic --stand 40.701214,-111.858794,$hd,$p --eye 2 --utc $u --size 960x540 --shots 0 --warm 64 --shots-dir $OUT/own_$n "$@" > $OUT/own_$n.log 2>&1 || echo "own $n failed"
  grep -E "shot 0|clouds|SUN|ev100" $OUT/own_$n.log | tail -2
}
own day        2012-06-25T21:00 156 0
own golden     2012-06-26T02:30 156 0
own golden_w   2012-06-26T02:30 300 3
own sunset     2012-06-26T03:00 156 0
own sunset_w   2012-06-26T03:00 300 3
own civil      2012-06-26T03:20 156 0
own civil_w    2012-06-26T03:20 300 3
own nautical   2012-06-26T04:00 156 0
own nautical_w 2012-06-26T04:00 300 3
own moonless   2012-06-26T07:30 156 0
own moonless_up 2012-06-26T07:30 180 45 --fov 70
own moonlit    2026-10-02T05:00 156 0
own moonlit_up 2026-10-02T05:00 94 25 --fov 60
tools/gpu-lock --shared timeout -k 10 300 $BIN --headless --no-hud --trees --grass --materials analytic --stand 40.701214,-111.858794,156,0 --eye 2 --utc 2026-10-02T05:00 --size 960x540 --shots 0 --warm 64 --shots-dir $OUT/own_moonlit_noclouds > $OUT/own_moonlit_noclouds.log 2>&1
