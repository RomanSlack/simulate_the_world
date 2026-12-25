#!/bin/bash
# Plant shadows from 30 to 800 m, before and after (ADR 0185), on the pod:
#   tools/remote layers/shrubs/tools/plant_sun.sh OUT "POSES" "0 1" [stw flags]
# One render at a time; BUILD=1 builds first. Use a new OUT for every run: nothing is deleted. Writes OUT/<pose>-<switch>.jpg and the pass times.
set -uo pipefail
OUT=$(realpath -m "$1"); POSES=$2; ARMS=$3; shift 3; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
if [ "${BUILD:-0}" = 1 ]; then
  touch layers/shrubs/shaders/*.slang layers/shrubs/src/*.rs apps/stw/shaders/app.slang layers/trees-conifer/stand/shaders/*.slang
  CARGO_BUILD_JOBS=3 $([ -x /root/l2/l2slot ] && echo /root/l2/l2slot) cargo build --release -p stw-app > "$OUT/build.txt" 2>&1 || { grep -E "^ *(error|thread)" -A14 "$OUT/build.txt" | head -60; exit 1; }
fi
for n in $POSES; do
  case $n in
    low) P="--stand 40.6700,-111.7900,110,-12 --eye 25 --fov 50 --utc 2012-06-26T00:30" ;;
    lowside) P="--stand 40.6700,-111.7900,20,-14 --eye 60 --fov 45 --utc 2012-06-26T00:30" ;;
    lownoon) P="--stand 40.6700,-111.7900,20,-20 --eye 90 --fov 45 --utc 2012-06-25T21:00" ;;
    valley-trees) P="--stand 40.701214,-111.858794,200,1 --fov 15 --utc 2012-06-25T21:00" ;;
    groves) P="--stand 40.701214,-111.858794,200,-7 --eye 70 --fov 40 --utc 2012-06-26T00:30" ;;
    olympus) P="--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30" ;;
    vv*) P=$(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$n'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))") ;;
  esac
  for a in $ARMS; do
    d="$OUT/raw/$n-$a"; mkdir -p "$d"
    STW_PLANT_SUN=$a tools/gpu-lock --shared timeout 300 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-120}" --trees --grass --shrubs --rock --forest --materials analytic --per-pass --stats "$d/stats.json" $P "$@" > "$d/log.txt" 2>&1 || { echo "FAIL $n-$a"; tail -3 "$d/log.txt" | cut -c1-300; }
    python3 -c "from PIL import Image; Image.open('$d/shot-00000.ppm').save('$OUT/$n-$a.jpg', quality=93)" && echo "ok $n-$a"
  done
done
