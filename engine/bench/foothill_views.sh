#!/bin/bash
# view-foothills review views (ADR 0122): the foothill front from 17 km down to 300 m. On the pod:
#   STW_REMOTE_WT=/root/wt tools/remote bench/foothill_views.sh OUT "vv009 oak300" [stw flags...]
# BUILD=0 skips cargo. WARM frames (120), JOBS parallel renders (2). A frame with a GPU error is retried.
set -uo pipefail
OUT=$(realpath -m "$1"); LIST=$2; shift 2; mkdir -p "$OUT"
export CARGO_TARGET_DIR=/root/target/view-foothills
[ -x "$STW_DATA/tools/slang/2026.23.1/bin/slangc" ] || export SLANGC=/root/slang-vf/2026.23.1/bin/slangc
if [ "${BUILD:-1}" = 1 ]; then
  find layers apps -name '*.slang' -newer "$CARGO_TARGET_DIR/.stamp" -exec touch {} + 2>/dev/null
  touch "$CARGO_TARGET_DIR/.stamp"
  CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-6} cargo build --release -p stw-app > "$OUT/build.log" 2>&1 \
    || { grep -E "^ *(error|thread)" -A14 "$OUT/build.log" | head -80; exit 1; }
fi
BIN=${STW_BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
one() {
  local n=$1; shift; local r=$OUT/raw/$n t; mkdir -p "$r"
  for t in 1 2 3; do
    tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$r" --warm "${WARM:-120}" "$@" > "$r/log.txt" 2>&1 \
      && ! grep -qE "wgpu error|Out of Memory" "$r/log.txt" && break
    rm -f "$r"/*.ppm; [ $t = 3 ] && { echo "FAIL $n: $(tail -3 "$r/log.txt" | tr '\n' ' ' | cut -c1-400)"; return; }
    sleep $((6 * t))
  done
  python3 -c "from PIL import Image; Image.open('$r/shot-00000.ppm').save('$OUT/$n.jpg', quality=93)" && rm -f "$r"/*.ppm && echo "ok $n"
}
pose() { python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$1'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))"; }
# VIEWS=FILE: every still of the list from one start (stw --poses), at vv009's sun or UTC. One line
# each: NAME LAT,LON,HEADING,PITCH EYE_M FOV_DEG. Keep a list within 700 m of its first view: the
# conifer tree map stayed at the first standpoint after a longer jump (seen 2026-12-24).
if [ -n "${VIEWS:-}" ]; then
  tools/gpu-lock --shared timeout 280 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT" --warm "${WARM:-60}" --size 1600x900 \
    --stand $(awk 'NR==1{print $2" --eye "$3" --fov "$4}' "$VIEWS") --poses "$(awk '{printf "%s:%s:%s:%s;",$1,$2,$3,$4}' "$VIEWS")" \
    --utc ${UTC:-2016-07-06T20:36:29} --aod 0.075 ${FULL2:-$FULL} "$@" > "$OUT/log.txt" 2>&1 || tail -5 "$OUT/log.txt"
  grep -m1 -E "wgpu error|panicked" "$OUT/log.txt"
  for p in "$OUT"/*-shot-00000.ppm; do python3 -c "import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[1][:-15]+'.jpg', quality=93)" "$p" && rm "$p"; done
  exit
fi
for v in $LIST; do
  while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-2}" ]; do wait -n; done
  case $v in
    vv*) one $v $(pose $v) --trees --forest --rock --shrubs --materials analytic "$@" & ;;
    zoom009) one $v $(pose vv009 | sed 's/--fov [0-9.]*/--fov 6/; s/,-5.850/,1.0/; s/--size [0-9x]*/--size 1600x900/') --trees --forest --rock --shrubs --materials analytic "$@" & ;;
    oak300) one $v --stand ${OAK:-40.6700,-111.7900,110,-6} --eye ${EYE:-60} --fov 40 --size 1600x1066 --utc 2012-08-25T17:00 $FULL "$@" & ;;
    *) echo "unknown view $v" ;;
  esac
done
wait
