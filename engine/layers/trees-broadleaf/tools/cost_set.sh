#!/bin/bash
# Cost views of the broadleaves. On the pod, with OUT outside the worktree and new for each run: layers/trees-broadleaf/tools/cost_set.sh OUT "NAMES" [stw flags]
# NAMES: any of backlit tele vv014 olympus creek, aspens on: top inside edge. Per-pass p50 of the last frames (shared, indicative).
set -uo pipefail
OUT=$(realpath -m "$1"); NAMES=$2; shift 2; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
DAY=2012-06-25T21:00
one() {
  local n=$1; shift; mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 300 "$BIN" --headless --no-hud --shots "${SHOTS:-0}" --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" --trees --grass --shrubs --rock --forest --materials analytic \
    --per-pass --stats "$OUT/raw/$n/stats.json" "$@" > "$OUT/raw/$n/log.txt" 2>&1 || { echo "FAIL $n"; tail -4 "$OUT/raw/$n/log.txt" | cut -c1-400; return; }
  python3 - "$OUT" "$n" <<'P'
import sys, glob
from PIL import Image
out, n = sys.argv[1:]
for f in glob.glob(f'{out}/raw/{n}/*.ppm'):
    k = int(f[-9:-4]); Image.open(f).save(f'{out}/{n}{"" if k == 0 else f"-{k}"}.png')
print('ok', n)
P
}
for n in $NAMES; do
  while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done
  case $n in
    backlit) one $n --stand 40.695578,-111.858071,262,12 --utc 2012-06-26T01:50 "$@" & ;;
    tele) one $n --stand 40.701214,-111.858794,200,1 --fov 15 --utc $DAY "$@" & ;;
    creek) one $n --stand 40.697200,-111.859700,190,4 --utc $DAY "$@" & ;;
    olympus) one $n --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 "$@" & ;;
    vv014) one $n $(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['vv014'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc']))") "$@" & ;;
    top) STW_ASPEN=1 one $n --stand 40.6260,-111.6424,0,-30 --eye 700 --fov 50 --utc 2012-06-25T20:00 "$@" & ;;
    inside) STW_ASPEN=1 one $n --stand 40.632404,-111.642418,20,4 --eye 1.7 --fov 50 --utc 2012-06-25T20:00 "$@" & ;;
    edge) STW_ASPEN=1 one $n --stand 40.626465,-111.641441,20,6 --eye 1.7 --fov 50 --utc 2012-06-25T20:00 "$@" & ;;
  esac
done
wait
