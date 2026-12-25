#!/bin/bash
# Slopes lane views (meadow, scree, gully, land colour), on the pod:
#   STW_REMOTE_WT=/root/wt tools/remote env CARGO_TARGET_DIR=/root/target/slopes-x bench/slope_views.sh OUT "air near" [stw flags...]
# LOCKED=1: the caller holds the GPU lock (one hold for a whole set, about a minute).
# Set BUILD=0 to skip cargo. TAG names a variant, WARM the frames, JOBS the parallel renders (3).
set -uo pipefail
OUT=$(realpath -m "$1"); LIST=$2; shift 2; mkdir -p "$OUT"
if [ "${BUILD:-1}" = 1 ]; then cargo build --release -p stw-app 2>&1 | grep -E "^error" -A12; [ "${PIPESTATUS[0]}" = 0 ] || exit 1; fi
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
LOCK="tools/gpu-lock --shared"; [ "${LOCKED:-0}" = 1 ] && LOCK=
FULL="${FULL:---clouds --trees --grass --shrubs --rock --forest --materials analytic}"
one() {
  local n=$1; shift; local r=$OUT/raw/$n; mkdir -p "$r"
  $LOCK timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$r" --warm "${WARM:-120}" "$@" > "$r/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -2 "$r/log.txt" | cut -c1-300)"; return; }
  python3 -c "from PIL import Image; Image.open('$r/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$r"/*.ppm && echo "ok $n"
}
photo() {
  local n=$1 v=$2; shift 2
  one "$n" $(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$v'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))") \
    --trees --forest --rock --shrubs --materials analytic "$@"
}
for v in $LIST; do
  while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-3}" ]; do wait -n; done
  n=$v${TAG:+-$TAG}
  case $v in
    vv*) photo "$n" "$v" "$@" & ;;
    air) one "$n" --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 $FULL "$@" & ;;
    near) one "$n" --stand 40.6560,-111.7830,95,-20 --eye 120 --fov 45 --utc 2012-06-25T21:00 $FULL "$@" & ;;
    gully) one "$n" --stand 40.6560,-111.7900,97,-13 --eye 300 --fov 14 --utc 2012-06-26T00:30 $FULL "$@" & ;;
    far) one "$n" --stand 40.701214,-111.858794,140,5 --fov 12 --utc 2012-06-25T21:00 $FULL "$@" & ;;
  esac
done
wait
