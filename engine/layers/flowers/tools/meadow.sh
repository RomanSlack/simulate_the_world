#!/bin/bash
# Pod only: drifts (STW_COMMUNITIES=0) against meadow communities (1), one binary, same poses.
# meadow.sh TAG "view view" "0 1" ; raw images stay on the pod under a new folder, nothing is
# deleted; out/TAG gets JPGs. Compile first, outside the GPU lock.
set -uo pipefail
TAG=$1; VIEWS=$2; MODES=${3:-0 1}
RAW=/root/fb2-raw/$TAG-$(date +%H%M%S); mkdir -p "$RAW" "out/$TAG"
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
A=40.5800,-111.6150
pose() { case $1 in
  albion) echo "--stand $A,200,-8 --utc 2012-07-19T18:30";;
  albion-down) echo "--stand $A,200,-38 --fov 40 --utc 2012-07-19T18:30";;
  albion-air) echo "--stand $A,200,-20 --eye 60 --utc 2012-07-19T18:30";;
  slope) echo "--stand 40.7420,-111.8060,90,-8 --utc 2012-05-15T19:00";;
  olympus-air) echo "--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30";;
  slope-close) echo "--stand 40.7420,-111.8060,90,-35 --eye 1.2 --fov 40 --utc 2012-05-15T19:00";;
  esac; }
for v in $VIEWS; do for m in $MODES; do
  d=$RAW/$v-$m; mkdir -p "$d"
  if STW_COMMUNITIES=$m tools/gpu-lock --shared timeout 600 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-120}" $(pose "$v") $FULL > "$d/log.txt" 2>&1; then
    python3 -c "import sys; from PIL import Image; Image.open(sys.argv[1]).convert('RGB').save(sys.argv[2], quality=90)" "$d/shot-00000.ppm" "out/$TAG/$v-$m.jpg" && echo "ok $v $m: $(grep -m1 'plants near' "$d/log.txt")"
  else echo "FAIL $v $m"; tail -6 "$d/log.txt" | cut -c1-300; fi
done; done
