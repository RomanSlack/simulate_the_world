#!/bin/bash
# Quick look loop for this layer (pod, via tools/remote): build, then render the named views to OUT.
# Usage: layers/shrubs/tools/look.sh OUT "vv014 owner ..." [extra stw flags]. WARM=120 by default.
set -uo pipefail
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT"
touch layers/shrubs/shaders/*.slang
CARGO_BUILD_JOBS=6 cargo build --release -p stw-app > /tmp/shrubs_build.log 2>&1 || { grep -E "^ *(error|thread)" -A14 /tmp/shrubs_build.log | head -90; exit 1; }
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
PH="--trees --forest --rock --shrubs --materials analytic"
one() { local n=$1; shift; mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    || { echo "FAIL $n"; tail -4 "$OUT/raw/$n/log.txt"; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=93)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"; }
pose() { python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$1'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))"; }
P=40.701214,-111.858794
O=${OAK:-40.6700,-111.7900}
for v in $VIEWS; do
  while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done
  case $v in
    vv*) one $v $(pose $v) $PH "$@" & ;;
    owner) one $v --stand $P,156,2 --utc 2012-06-25T21:00 $FULL "$@" & ;;
    ownerzoom) one $v --stand $P,120,3 --fov 12 --utc 2012-06-25T21:00 $FULL "$@" & ;;
    lowsun) one $v --stand $P,120,4 --utc 2012-06-26T01:45 $FULL "$@" & ;;
    ground) one $v --stand $P,156,-35 --utc 2012-06-25T21:00 $FULL "$@" & ;;
    air) one $v --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 $FULL "$@" & ;;
    oakair) one $v --stand $O,110,-15 --eye 120 --fov 45 --utc 2012-06-26T00:30 $FULL "$@" & ;;
    oak30) one $v --stand $O,110,-12 --eye 25 --fov 50 --utc 2012-06-26T00:30 $FULL "$@" & ;;
    sagenear) one $v --stand $P,156,-8 --eye 1.7 --fov 45 --utc 2012-06-25T21:00 $FULL "$@" & ;;
    oakeye) one $v --stand $O,110,2 --utc 2012-06-26T00:30 $FULL "$@" & ;;
  esac
done
wait
