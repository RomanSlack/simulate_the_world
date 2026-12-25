#!/bin/bash
# Review views of the valley trees (pod): tools/remote layers/trees-broadleaf/tools/tree_set.sh OUT "NAMES" [stw flags]
# NAMES: any of near15 front side backlit creek tele ("" for all). BUILD=1 builds first.
set -uo pipefail
OUT=$(realpath -m "$1"); NAMES=${2:-near15 front side backlit creek tele}; shift 2; mkdir -p "$OUT"
if [ "${BUILD:-1}" = 1 ]; then
  touch layers/trees-broadleaf/shaders/*.slang
  CARGO_BUILD_JOBS=6 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning: unused)" -A12 && exit 1
fi
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
one() {
  local n=$1; shift; mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" $FULL $([ $n = backlit ] || echo --clouds) --per-pass --stats "$OUT/raw/$n/stats.json" "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    || { echo "FAIL $n"; tail -4 "$OUT/raw/$n/log.txt" | cut -c1-400; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"
}
DAY=2012-06-25T21:00
for n in $NAMES; do
  while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done
  case $n in
    near15) one $n --stand 40.695700,-111.858399,180,20 --utc $DAY "$@" & ;;
    front) one $n --stand 40.695330,-111.858450,8,14 --utc $DAY "$@" & ;;
    side) one $n --stand 40.695543,-111.857900,275,12 --utc $DAY "$@" & ;;
    backlit) one $n --stand 40.695578,-111.858071,262,12 --utc 2012-06-26T01:50 "$@" & ;;
    creek) one $n --stand 40.697200,-111.859700,190,4 --utc $DAY "$@" & ;;
    tele) one $n --stand 40.701214,-111.858794,200,1 --fov 15 --utc $DAY "$@" & ;;
  esac
done
wait
grep -h "trees-broadleaf" "$OUT"/raw/*/log.txt | sort | uniq -c | head -4
