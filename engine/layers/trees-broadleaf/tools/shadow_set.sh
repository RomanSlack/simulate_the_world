#!/bin/bash
# Views of plant shadows on the ground (pod): tools/remote layers/trees-broadleaf/tools/shadow_set.sh OUT "NAMES" [stw flags]
# PAR=1 inside one tools/gpu-lock --shared call waits for the card once for the whole set.
# BUILD=1 builds first; BIN_TAG=x uses (and with BUILD=1 stores) the binary copy stw-x, for before and after.
set -uo pipefail
OUT=$(realpath -m "$1"); NAMES=$2; shift 2; mkdir -p "$OUT"
BIN=$CARGO_TARGET_DIR/release/stw
if [ "${BUILD:-0}" = 1 ]; then
  touch layers/trees-broadleaf/shaders/*.slang layers/shrubs/shaders/*.slang apps/stw/shaders/app.slang
  CARGO_BUILD_JOBS=${JOBS:-6} cargo build --release -p stw-app > "$OUT/build.txt" 2>&1 || { grep -E "^ *(error|thread)" -A14 "$OUT/build.txt" | head -80; exit 1; }
  [ -n "${BIN_TAG:-}" ] && cp "$BIN" "$BIN-$BIN_TAG"
fi
[ -n "${BIN_TAG:-}" ] && BIN=$BIN-$BIN_TAG
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
one() {
  local n=$1; shift; mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" $FULL --per-pass --stats "$OUT/raw/$n/stats.json" "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    || { echo "FAIL $n"; tail -4 "$OUT/raw/$n/log.txt" | cut -c1-400; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=93)" && echo "ok $n"
}
NOON=2012-06-25T21:00
LOW=2012-06-26T01:45
T=40.695500,-111.858420
for n in $NAMES; do
  while [ "$(jobs -rp | wc -l)" -ge "${PAR:-3}" ]; do wait -n; done
  case $n in
    under) one $n --stand $T,0,-35 --utc $NOON "$@" & ;;
    foot) one $n --stand 40.695543,-111.857900,260,-14 --utc $NOON "$@" & ;;
    edge) one $n --stand 40.695330,-111.858450,8,-8 --utc $NOON "$@" & ;;
    edgelow) one $n --stand 40.695330,-111.858450,300,-6 --utc $LOW "$@" & ;;
    steppe) one $n --stand 40.6945,-111.8584,10,-8 --eye 15 --utc $LOW "$@" & ;;
    groves) one $n --stand 40.701214,-111.858794,200,-7 --eye 70 --fov 40 --utc 2012-06-26T00:30 "$@" & ;;
    owner) one $n --stand 40.701214,-111.858794,156,2 --utc $NOON "$@" & ;;
    valley) one $n --stand 40.701214,-111.858794,200,1 --fov 15 --utc $NOON "$@" & ;;
    vv014) one $n $(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['vv014'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc']))") "$@" & ;;
    sage) one $n --stand 40.701214,-111.858794,156,-20 --utc $NOON "$@" & ;;
    ownerground) one $n --stand 40.701214,-111.858794,156,-35 --utc $NOON "$@" & ;;
    sagelow) one $n --stand 40.701214,-111.858794,120,-12 --utc $LOW "$@" & ;;
    oak) one $n --stand 40.6700,-111.7900,110,-20 --eye 6 --utc 2012-06-26T00:30 "$@" & ;;
    oakair) one $n --stand 40.6700,-111.7900,110,-12 --eye 25 --fov 50 --utc 2012-06-26T00:30 "$@" & ;;
    olympus) one $n --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 "$@" & ;;
    blanche) one $n --scene blanche-golden "$@" & ;;
    conifer) one $n --stand ${CONIFER:-40.6319,-111.7228},100,-12 --utc $NOON "$@" & ;;
    coniferlow) one $n --stand ${CONIFER:-40.6330,-111.7200},100,-10 --eye 30 --utc 2012-06-26T00:30 "$@" & ;;
  esac
done
wait
