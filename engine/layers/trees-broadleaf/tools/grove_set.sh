#!/bin/bash
# Grove review views (ADR 0189), run ON THE POD: old far form and grove canopy from one binary.
#   tools/remote bash layers/trees-broadleaf/tools/grove_set.sh NAME "VIEWS" "MODES" [stw flags]
# VIEWS: above front edge air vv014. MODES: 0 (first lane), 1 (grove canopy), none (no aspens).
# Raw frames stay in /root/aspen-b2-raw/NAME; JPGs go to /root/aspen-b2-jpg/NAME. Deletes nothing: use a new NAME.
set -uo pipefail
NAME=$1 VIEWS=$2 MODES=$3; shift 3
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
OUT=/root/aspen-b2-jpg/$NAME; mkdir -p "$OUT" # outside the synced tree: tools/remote deletes there
for v in $VIEWS; do for m in $MODES; do
  case $v in
    above) a="--stand 40.6260,-111.6424,0,-30 --eye 700 --fov 50 --utc ${UTC:-2012-06-25T20:00}" ;;
    front) a="--stand 40.6200,-111.6179,0,-4 --eye 250 --fov 30 --utc ${UTC:-2012-06-25T20:00}" ;;
    edge) a="--stand 40.626465,-111.641441,20,6 --eye 1.7 --fov 50 --utc ${UTC:-2012-06-25T20:00}" ;;
    air) a="--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30" ;;
    vv014) a=$(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['vv014'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))") ;;
  esac
  case $m in none) e="STW_ASPEN=0 STW_GROVE=0" ;; *) e="STW_ASPEN=1 STW_GROVE=$m" ;; esac
  raw=/root/aspen-b2-raw/$NAME/$v-$m; mkdir -p "$raw"
  env $e tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$raw" --warm "${WARM:-120}" $a $FULL --per-pass --stats "$raw/stats.json" "$@" > "$raw/log.txt" 2>&1 \
    && python3 -c "import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[2], quality=90)" "$raw/shot-00000.ppm" "$OUT/$v-$m.jpg" && echo "ok $v $m" \
    || { echo "FAIL $v $m"; tail -5 "$raw/log.txt" | cut -c1-400; }
  grep -h -E 'trees-broadleaf: placed|tree map of|panick' "$raw/log.txt" | head -4
done; done
