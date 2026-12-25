#!/bin/bash
# Pod: before (STW_CROWN_LIGHT=0) and after (1) of the same binary, one view after the other.
#   crown_light_views.sh OUT "NAMES" "MODES" [stw flags]
set -uo pipefail
OUT=$(realpath -m "$1"); NAMES=$2; MODES=$3; shift 3; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
DAY=2012-06-25T21:00; P=40.701214,-111.858794
one() { # name mode flags...
  local n=$1-$2 m=$2; shift 2; mkdir -p "$OUT/raw/$n"
  STW_CROWN_LIGHT=$m tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" $FULL "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    || { echo "FAIL $n"; tail -4 "$OUT/raw/$n/log.txt" | cut -c1-400; return; }
  grep -a "wgpu error" "$OUT/raw/$n/log.txt" | head -2
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=93)" && echo "ok $n $(grep -a 'crown light table' "$OUT/raw/$n/log.txt")"
}
for n in $NAMES; do for m in $MODES; do
  case $n in
    front) one $n $m --stand 40.695330,-111.858450,8,14 --utc $DAY "$@" ;;
    side) one $n $m --stand 40.695543,-111.857900,275,12 --utc $DAY "$@" ;;
    backlit) one $n $m --stand 40.695578,-111.858071,262,12 --utc 2012-06-26T01:50 "$@" ;;
    tele) one $n $m --clouds --stand $P,200,1 --fov 15 --utc $DAY "$@" ;;
    teleclear) one $n $m --stand $P,200,1 --fov 15 --utc $DAY "$@" ;;
    groves) one $n $m --stand $P,200,-7 --eye 70 --fov 40 --utc 2012-06-26T00:30 "$@" ;;
    foothill) one $n $m --stand 40.6700,-111.7900,110,-6 --eye 60 --fov 40 --utc 2012-07-06T21:00 "$@" ;;
    aspensep) STW_ASPEN=1 one $n $m --stand 40.626465,-111.641441,20,6 --fov 50 --utc 2012-09-27T20:00 "$@" ;;
  esac
done; done
