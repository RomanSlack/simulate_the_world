#!/bin/bash
# Foliage light review views (pod): tools/remote layers/materials/tools/foliage_set.sh OUT "NAMES" [stw flags]
# Names below; "" for all of them. BIN picks the binary (default stw). BUILD=1 builds first.
set -uo pipefail
OUT=$(realpath -m "$1"); NAMES=${2:-front side backlit tele groves grovesnoon owner lowsun ground blanche}; shift 2; mkdir -p "$OUT"
if [ "${BUILD:-0}" = 1 ]; then
  CARGO_BUILD_JOBS=4 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A12 && exit 1
fi
BIN=$CARGO_TARGET_DIR/release/${BIN:-stw}
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
one() {
  local n=$1; shift; mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" $FULL "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    || { echo "FAIL $n"; tail -4 "$OUT/raw/$n/log.txt" | cut -c1-400; return; }
  grep -q "wgpu error" "$OUT/raw/$n/log.txt" && echo "GPU ERROR $n"
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=93)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"
}
DAY=2012-06-25T21:00; LOW=2012-06-26T01:45; P=40.701214,-111.858794; O=40.6700,-111.7900
for n in $NAMES; do
  while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done
  case $n in
    front) one $n --stand 40.695330,-111.858450,8,14 --utc $DAY "$@" & ;;
    side) one $n --stand 40.695543,-111.857900,275,12 --utc $DAY "$@" & ;;
    foot) one $n --stand 40.695543,-111.857900,260,-14 --utc $DAY "$@" & ;;
    backlit) one $n --stand 40.695578,-111.858071,262,12 --utc 2012-06-26T01:50 "$@" & ;;
    tele) one $n --clouds --stand $P,200,1 --fov 15 --utc $DAY "$@" & ;;
    teleclear) one $n --stand $P,200,1 --fov 15 --utc $DAY "$@" & ;;
    groves) one $n --stand $P,200,-7 --eye 70 --fov 40 --utc 2012-06-26T00:30 "$@" & ;;
    grovesnoon) one $n --stand $P,200,-7 --eye 70 --fov 40 --utc $DAY "$@" & ;;
    owner) one $n --clouds --stand $P,156,2 --utc $DAY "$@" & ;;
    lowsun) one $n --clouds --stand $P,120,4 --utc $LOW "$@" & ;;
    ground) one $n --clouds --stand $P,156,-35 --utc $DAY "$@" & ;;
    olympus) one $n --clouds --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 "$@" & ;;
    oakair) one $n --stand $O,110,-15 --eye 120 --fov 45 --utc 2012-06-26T00:30 "$@" & ;;
    oak30) one $n --stand $O,110,-12 --eye 25 --fov 50 --utc 2012-06-26T00:30 "$@" & ;;
    oaknoon) one $n --stand $O,110,-12 --eye 25 --fov 50 --utc $DAY "$@" & ;;
    oakeye) one $n --stand $O,110,2 --utc 2012-06-26T00:30 "$@" & ;;
    foothill) one $n --stand $O,110,-6 --eye 60 --fov 40 --utc 2012-07-06T21:00 "$@" & ;;
    aspensep) STW_ASPEN=1 one $n --stand 40.626465,-111.641441,20,6 --fov 50 --utc 2012-09-27T20:00 "$@" & ;;
    sagenear) one $n --stand $P,156,-8 --fov 45 --utc $DAY "$@" & ;;
    blanche) one $n --clouds --scene blanche-golden "$@" & ;;
  esac
done
wait
