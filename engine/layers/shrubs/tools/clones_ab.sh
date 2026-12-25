#!/bin/bash
# Brush as clones (ADR 0167) against crowns over a cover field: same binary, pod and pose.
# Usage (pod, via tools/remote): [BUILD=1] [WARM=120] layers/shrubs/tools/clones_ab.sh OUT "arms" "views"
#   arms: 0 (STW_CLONES=0), 1 (STW_CLONES=1); views: as below. Writes OUT/<view>-<arm>.jpg.
set -uo pipefail
OUT=$(realpath -m "$1"); ARMS=$2; VIEWS=$3; RAW=/root/raw-shrubs-b2/$(basename "$OUT"); mkdir -p "$OUT" "$RAW"
if [ "${BUILD:-1}" = 1 ]; then
  touch layers/shrubs/shaders/*.slang layers/shrubs/src/*
  CARGO_BUILD_JOBS=3 /root/l2/l2slot cargo build --release -p stw-app > "$OUT/build.log" 2>&1 || { grep -E "^ *(error|thread)" -A14 "$OUT/build.log" | head -90; exit 1; }
fi
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
pose() { python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$1'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))"; }
one() { local v=$1 a=$2 d=$RAW/$1-$2; shift 2; mkdir -p "$d"
  STW_CLONES=$a timeout -k 5 600 tools/gpu-lock --shared timeout -k 5 300 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --stats "$d/stats.jsonl" --warm "${WARM:-120}" "$@" > "$d/log.txt" 2>&1
  python3 -c "from PIL import Image; Image.open('$d/shot-00000.ppm').save('$OUT/$v-$a.jpg', quality=93)" && echo "ok $v $a" || { echo "FAIL $v $a"; grep -m3 -iE "error|panicked|memory" "$d/log.txt" | cut -c1-300; tail -3 "$d/log.txt" | cut -c1-300; }; }
for v in $VIEWS; do for a in $ARMS; do
  while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done
  case $v in
    vv*) one $v $a $(pose $v) --trees --forest --rock --shrubs --materials analytic & ;;
    low) one $v $a --stand 40.6700,-111.7900,110,-15 --eye 120 --fov 45 --utc 2012-06-26T00:30 $FULL & ;;
    low300) one $v $a --stand 40.6700,-111.7900,110,-20 --eye 300 --fov 45 --utc 2012-06-26T00:30 $FULL & ;;
    lownoon) one $v $a --stand 40.6700,-111.7900,110,-15 --eye 120 --fov 45 --utc 2012-06-25T19:30 $FULL & ;;
    oak30) one $v $a --stand 40.6700,-111.7900,110,-12 --eye 25 --fov 50 --utc 2012-06-26T00:30 $FULL & ;;
    olyair) one $v $a --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 $FULL & ;;
  esac
done; done
wait
