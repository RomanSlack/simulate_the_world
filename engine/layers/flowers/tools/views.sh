#!/bin/bash
# Flower views from the live engine (pod): layers/flowers/tools/views.sh OUT "name name..." [extra flags]
# Shared GPU lock, no timing claims. Writes OUT/<name>.jpg.
set -uo pipefail
OUT=$1; NAMES=$2; shift 2; mkdir -p "$OUT"
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
A=40.5800,-111.6150; B=40.7000,-111.7900; P=40.701214,-111.858794
pose() { case $1 in
  albion) echo "--stand $A,200,-8 --utc 2012-07-19T18:30";;
  albion-down) echo "--stand $A,200,-38 --fov 40 --utc 2012-07-19T18:30";;
  albion-close) echo "--stand $A,200,-45 --eye 0.8 --fov 40 --utc 2012-07-19T18:30";;
  albion-air) echo "--stand $A,200,-20 --eye 60 --utc 2012-07-19T18:30";;
  bench) echo "--stand 40.6985,-111.7925,120,-8 --eye 2.5 --utc 2012-05-15T21:00";;
  bench-close) echo "--stand $B,90,-35 --eye 1.2 --fov 40 --utc 2012-05-15T21:00";;
  owner-ground) echo "--stand $P,156,-35 --utc 2012-06-25T21:00";;
  owner) echo "--stand $P,156,2 --utc 2012-06-25T21:00";;
  at:*) echo "${1#at:}" | tr '+' ' ';;
  esac; }
i=0
for n in $NAMES; do
  i=$((i+1)); s=$(echo "$n" | cut -c1-40 | tr -c 'a-z0-9\n' '_'); d=$OUT/raw/$s; mkdir -p "$d"
  ( try() { tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-120}" $(pose "$n") $FULL "$@" > "$d/log.txt" 2>&1; }
    # one retry: other lanes can fill the shared GPU's memory
    { try "$@" || { sleep 15; try "$@"; }; } \
    && python3 -c "from PIL import Image; Image.open('$d/shot-00000.ppm').save('$OUT/$s.jpg', quality=92)" && rm -f "$d"/*.ppm && echo "ok $s" || { echo "FAIL $s"; grep -v "^ *[0-9]*:" "$d/log.txt" | tail -5 | cut -c1-300; } ) &
  [ $((i % 2)) = 0 ] && wait
done
wait
