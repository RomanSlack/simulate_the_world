#!/bin/bash
# lane skyline: every review view with one binary. BIN=stw bench/skyline_all.sh OUT_DIR [stw flags]
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
photo() { python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$1'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))"; }
one() { local n=$1; shift; mkdir -p "$OUT/raw-$n"
  tools/gpu-lock --shared timeout 400 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw-$n" --warm "${WARM:-120}" "$@" > "$OUT/$n.log" 2>&1 || { echo "FAIL $n"; tail -3 "$OUT/$n.log" | cut -c1-300; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw-$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=93)" && rm -r "$OUT/raw-$n" && echo "ok $n"; }
for v in ${VIEWS:-vv014 vv009 owner blanche}; do
  case $v in
    vv*) one $v $(photo $v) --materials analytic --trees --forest --rock --shrubs "$@" & ;;
    owner) one owner --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 $FULL "$@" & ;;
    tele) one tele --stand 40.701214,-111.858794,${TELE:-140,3} --fov 12 --utc 2012-06-25T21:00 $FULL "$@" & ;;
    blanche) one blanche --scene blanche-golden $FULL "$@" & ;;
  esac
done
bench/skyline.sh "$OUT" "${RIDGE:-r0 r1 r2 r3 r4 r5}" "$@" &
wait
