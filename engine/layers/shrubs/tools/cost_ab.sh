#!/bin/bash
# A/B of STW_SHRUBS_COST on a pod: layers/shrubs/tools/cost_ab.sh OUT MODE, with MODE
# time (masks take turns in one process) | img (one still per mask, EXTRA="--exif 8,0.0025,100") | dbg (pixel classes).
# Then cost_ab.py OUT OUT2 prints image differences and quiet-frame times (labels and masks are listed in it).
set -uo pipefail
OUT=$(realpath -m "$1"); MODE=$2; mkdir -p "$OUT"
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
pose() { case $1 in
  olympus-air) echo "--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 $FULL";;
  oak-air) echo "--stand 40.6700,-111.7900,110,-15 --eye 120 --fov 45 --utc 2012-06-26T00:30 $FULL";;
  oak-in) echo "--stand 40.6700,-111.7900,110,2 --utc 2012-06-26T00:30 $FULL";;
  snow) echo "--scene fresh-snow $FULL";;
  vv0*) python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$1'];p=v['pose']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else '')+' $FULL')";;
esac; }
run() { # label pose warm env...
  local l=$1 p=$2 w=$3; shift 3; local d="$OUT/$l/$p"; mkdir -p "$d"
  tools/gpu-lock --shared timeout 110 env "$@" "$BIN" --headless --no-hud --size 1920x1080 --shots 0 --shots-dir "$d" --warm "$w" --per-pass --stats "$d/stats.jsonl" $(pose "$p") ${EXTRA:-} > "$d/log.txt" 2>&1 && echo "ok $l $p" || { echo "FAIL $l $p"; tail -3 "$d/log.txt"; }
}
for p in ${POSES:-olympus-air vv014 oak-air}; do
  case $MODE in
    time) run "time${TAG:-}" "$p" "${WARM:-1200}" STW_SHRUBS_COST="${MASKS:-0,1,2,4,8,16,32,63}";;
    img) for m in ${LABELS:-0a:0 0b:0 63:63}; do run "${m%%:*}" "$p" "${WARM:-300}" STW_SHRUBS_COST="${m##*:}"; done;;
    dbg) run dbg "$p" 120 STW_SHRUBS_DEBUG=6;;
  esac
done
