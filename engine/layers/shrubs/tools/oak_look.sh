#!/bin/bash
# Oak clumps against the leaf crowns they replace (ADR 0180), on the pod via tools/remote.
# Usage: layers/shrubs/tools/oak_look.sh OUT "o40 o120 o300 vv014" "arm=ENV:K=V,ENV:K=V -- arm2=..."
#   one image per view and arm: OUT/<view>_<arm>.jpg; pass times (shared GPU) in OUT/<view>_<arm>.stats.jsonl
# BUILD=0 skips the build. WARM=120.
set -uo pipefail
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2
RAW=${OAK_RAW:-/root/oak_raw}/$(date +%m%d-%H%M%S); mkdir -p "$OUT" "$RAW" # frames stay on the pod, a new folder each time
if [ "${BUILD:-1}" = 1 ]; then
  touch layers/shrubs/shaders/*.slang layers/shrubs/src/*.rs
  cargo build --release -p stw-app > "$OUT/build.log" 2>&1 || { grep -E "^ *(error|thread)" -A14 "$OUT/build.log" | head -90; exit 1; }
fi
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
PH="--trees --forest --rock --shrubs --materials analytic"
O=40.6700,-111.7900; T="--utc 2012-06-26T00:30"
pose() { python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$1'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))"; }
for v in $VIEWS; do
  case $v in
    vv*) f="$(pose $v) $PH" ;;
    o2) f="--stand $O,110,2 $T $FULL" ;;
    o15) f="--stand $O,110,-8 --eye 12 --fov 50 $T $FULL" ;;
    o40) f="--stand $O,110,-12 --eye 25 --fov 50 $T $FULL" ;;
    o120) f="--stand $O,110,-15 --eye 120 --fov 45 $T $FULL" ;;
    o300) f="--stand $O,110,-22 --eye 300 --fov 45 $T $FULL" ;;
    noon40) f="--stand $O,110,-12 --eye 25 --fov 50 --utc 2012-06-25T19:00 $FULL" ;;
    noon120) f="--stand $O,110,-15 --eye 120 --fov 45 --utc 2012-06-25T19:00 $FULL" ;;
    *) echo "no view $v"; continue ;;
  esac
  for arm in "$@"; do
    a=${arm%%=*}; envs=(); [ "$arm" != "$a" ] && IFS=, read -ra envs <<< "${arm#*=}"
    d=$RAW/${v}_$a; mkdir -p "$d"
    for t in 1 2 3; do
      env STW_NOOP=1 "${envs[@]//;/,}" timeout -k 5 600 tools/gpu-lock --shared timeout -k 5 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --stats "$d/stats.jsonl" --warm "${WARM:-120}" $f > "$d/log.txt" 2>&1 \
        && ! grep -q "Out of Memory" "$d/log.txt" && break
      grep -q "rejected\|Validation Error" "$d/log.txt" && { echo "FAIL $v $a"; tail -25 "$d/log.txt" | cut -c1-300; exit 1; }
      echo "retry $v $a:$(grep -m1 -iE "memory|panicked|error" "$d/log.txt" | cut -c1-300)"; sleep 8
    done
    python3 -c "from PIL import Image; Image.open('$d/shot-00000.ppm').save('$OUT/${v}_$a.jpg', quality=92)" && cp "$d/stats.jsonl" "$OUT/${v}_$a.stats.jsonl"; echo "ok $v $a $(grep -h "shrubs.oak:\|shrubs.near:" "$d/log.txt" | tr '\n' ' ')"
  done
done
