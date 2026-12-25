#!/bin/bash
# Review views of the valley trees (pod): tools/remote layers/trees-broadleaf/tools/tree_set.sh OUT "NAMES" [stw flags]
# NAMES: any of near15 front side foot backlit creek tele, bark bark5, or handoff groves grovesnoon owner olympus vv014 ("" for the first seven). BUILD=1 builds first.
set -uo pipefail
OUT=$(realpath -m "$1"); NAMES=${2:-near15 front side foot backlit creek tele}; shift 2; mkdir -p "$OUT"
if [ "${BUILD:-1}" = 1 ]; then
  touch layers/trees-broadleaf/shaders/*.slang
  CARGO_BUILD_JOBS=4 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning: unused)" -A12 && exit 1
fi
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
one() {
  local n=$1; shift; mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" $FULL $(case $n in tele|owner|olympus) echo --clouds ;; esac) --per-pass --stats "$OUT/raw/$n/stats.json" "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    || { echo "FAIL $n"; tail -4 "$OUT/raw/$n/log.txt" | cut -c1-400; return; }
  if grep -q "Out of Memory" "$OUT/raw/$n/log.txt"; then # the pod is shared: the frame is not valid
    [ "${TRY:-1}" -ge 4 ] && { echo "FAIL $n: GPU out of memory"; return; }
    sleep 15; TRY=$((${TRY:-1} + 1)) one "$n" "$@"; return
  fi
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"
}
DAY=2012-06-25T21:00
for n in $NAMES; do
  while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done
  case $n in
    near15) one $n --stand 40.695700,-111.858399,180,20 --utc $DAY "$@" & ;;
    front) one $n --stand 40.695330,-111.858450,8,14 --utc $DAY "$@" & ;;
    side) one $n --stand 40.695543,-111.857900,275,12 --utc $DAY "$@" & ;;
    backlit) one $n --stand 40.695578,-111.858071,262,12 --utc 2012-06-26T01:50 "$@" & ;;
    bare) one $n --stand 40.695543,-111.857900,275,12 --utc 2012-12-01T20:00 "$@" & ;;
    foot) one $n --stand 40.695543,-111.857900,260,-14 --utc $DAY "$@" & ;;
    bark) one $n --stand 40.695538,-111.858055,282,2 --utc $DAY "$@" & ;;
    bark5) one $n --stand 40.695534,-111.857982,262,4 --utc $DAY "$@" & ;;
    owner) one $n --stand 40.701214,-111.858794,156,2 --utc $DAY "$@" & ;;
    olympus) one $n --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 "$@" & ;;
    vv014) one $n $(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['vv014'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))") "$@" & ;;
    creek) one $n --stand 40.697200,-111.859700,190,4 --utc $DAY "$@" & ;;
    groves) one $n --stand 40.701214,-111.858794,200,-7 --eye 70 --fov 40 --utc 2012-06-26T00:30 "$@" & ;;
    grovesnoon) one $n --stand 40.701214,-111.858794,200,-7 --eye 70 --fov 40 --utc $DAY "$@" & ;;
    handoff) one $n --stand 40.698420,-111.860130,200,-12 --eye 60 --fov 60 --utc 2012-06-26T00:30 "$@" & ;;
    tele) one $n --stand 40.701214,-111.858794,200,1 --fov 15 --utc $DAY "$@" & ;;
  esac
done
wait
grep -H "instances\|WARNING" "$OUT"/raw/*/log.txt | sed "s|$OUT/raw/||"
grep -h "trees-broadleaf" "$OUT"/raw/*/log.txt | sort | uniq -c | head -4
