#!/bin/bash
# 15 January with snow, clear sky, at 09:00, 12:30 and 16:30 MST (lane season-winter).
# The field is 2013-01-15 (measured, 15 cm at KSLC, three days after a storm); the sun differs from
# 2027 by less than 0.1 deg. On the pod: bench/season_winter.sh OUT VIEWS HOURS [stw flags...]
#   VIEWS from: stand vv014 olympus-air   HOURS from: 0900 1230 1630
set -uo pipefail
OUT=$(realpath -m "$1"); VIEWS=$2; HOURS=$3; shift 3; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--trees --grass --shrubs --rock --forest --materials analytic --snow --aod ${AOD:-0.031}"
declare -A UTC=([0900]=16:00 [1230]=19:30 [1630]=23:30)
bad=0
for v in $VIEWS; do for h in $HOURS; do
  case $v in
    stand) pose="--stand 40.701214,-111.858794,156,2" ;;
    olympus-air) pose="--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45" ;;
    vv014) pose=$(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['vv014'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H))") ;;
    *) echo "unknown view $v"; exit 2 ;;
  esac
  d=$OUT/raw/$v-$h; mkdir -p "$d"; rm -f "$OUT/$v-$h.jpg"
  tools/gpu-lock --shared timeout 240 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-120}" \
    $pose --utc "2013-01-15T${UTC[$h]}" $FULL "$@" > "$d/log.txt" 2>&1 \
    && python3 -c "from PIL import Image; Image.open('$d/shot-00000.ppm').save('$OUT/$v-$h.jpg', quality=92)" \
    && rm -f "$d"/*.ppm && echo "ok $v-$h" || { echo "FAIL $v-$h: $(tail -2 "$d/log.txt" | cut -c1-300)"; bad=1; }
done; done
exit $bad
