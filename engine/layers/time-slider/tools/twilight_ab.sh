#!/bin/bash
# time-slider-0001 hill-climb A/B on twilight at the owner pose and the orbit stills.
#   tools/remote layers/time-slider/tools/twilight_ab.sh OUT TAG
# Renders with the binary built from the current tree (TAG names it), with --stats for the
# ground light (e_sun_g, e_sky_g in W/m^2, green channel), and runs orbit_shots_check.
set -uo pipefail
OUT=${1:?}; TAG=${2:?}
CARGO_BUILD_JOBS=24 nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished"
BIN=$CARGO_TARGET_DIR/release/stw
mkdir -p $OUT
own() { local n=$1 u=$2 hd=$3; shift 3
  tools/gpu-lock --shared timeout -k 10 300 $BIN --headless --no-hud --clouds --trees --grass --materials analytic --stand 40.701214,-111.858794,$hd,0 --eye 2 --utc $u --size 960x540 --shots 0 --warm 64 --stats $OUT/${TAG}_$n.jsonl --shots-dir $OUT/${TAG}_$n "$@" > $OUT/${TAG}_$n.log 2>&1 || echo "$n failed"; }
#own golden 2012-06-26T02:30 156
own sunset 2012-06-26T03:00 156
own sunset_w 2012-06-26T03:00 300
own s1 2012-06-26T03:10 156
own civil 2012-06-26T03:20 156
own civil_w 2012-06-26T03:20 300
own c2 2012-06-26T03:30 156
#own nautical 2012-06-26T04:00 156
python3 layers/atmosphere/tools/orbit_shots_check.py $OUT/${TAG}_orbit_day --stw "$BIN" > $OUT/${TAG}_orbit_day.txt 2>&1 || echo "orbit check day: exit $?"
tools/gpu-lock --shared timeout -k 10 300 $BIN --headless --no-hud --utc 2026-10-02T01:00 --size 960x540 --shots 0,600,1200,1800,2400,3600 --warm 30 --shots-dir $OUT/${TAG}_orbit_sunset > /dev/null 2>&1
python3 layers/atmosphere/tools/orbit_shots_check.py $OUT/${TAG}_orbit_sunset > $OUT/${TAG}_orbit_sunset.txt 2>&1 || echo "orbit check sunset: exit $?"
