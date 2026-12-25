#!/bin/bash
# Same binary, same poses, several terrain page sets. Runs on the pod, build first:
#   tools/remote bench/terrain_ab.sh OUT "vv014 air close" PAGES_DIR... (WARM=120)
# Writes OUT/<pages>-<view>.jpg. One render at a time through the shared GPU lock.
set -uo pipefail
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
bad=0
for v in $VIEWS; do
  case $v in
    air) A="--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --size 1920x1080 --utc 2012-06-26T00:30 $FULL" ;;
    close) A="--stand 40.6555,-111.7810,80,-2 --eye 150 --fov 45 --size 1920x1080 --utc 2012-06-26T00:30 $FULL" ;;
    *) A=$(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$v'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))")
       A="$A --materials analytic --trees --forest --rock --shrubs" ;;
  esac
  for d in "$@"; do
    n=$(basename "$d")-$v; mkdir -p "$OUT/raw/$n"
    STW_TERRAIN_PAGES=$d tools/gpu-lock --shared timeout 300 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" \
      --warm "${WARM:-120}" $A > "$OUT/raw/$n/log.txt" 2>&1 &&
      python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=90)" && echo "ok $n" ||
      { echo "FAIL $n: $(tail -2 "$OUT/raw/$n/log.txt")"; bad=1; }
  done
done
exit $bad
