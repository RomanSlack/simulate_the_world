#!/bin/bash
# Aspen review views (pod, ADR 0113): tools/remote layers/trees-broadleaf/tools/aspen_set.sh OUT "NAMES" [stw flags]
# NAMES: inside edge far (default all), with a date suffix: -jun (default) -sep -jan, e.g. "edge edge-sep".
set -uo pipefail
OUT=$(realpath -m "$1"); NAMES=${2:-inside edge far}; shift 2; mkdir -p "$OUT"
export CARGO_TARGET_DIR=${ASPEN_TARGET:-/root/target/aspen-x}
if [ "${BUILD:-1}" = 1 ]; then
  touch layers/trees-broadleaf/shaders/*.slang layers/trees-conifer/stand/shaders/stand.slang
  CARGO_BUILD_JOBS=4 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning: unused)" -A14 && exit 1
fi
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
one() {
  local n=$1; shift; mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" $FULL --per-pass --stats "$OUT/raw/$n/stats.json" "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    || { echo "FAIL $n"; tail -4 "$OUT/raw/$n/log.txt" | cut -c1-400; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"
}
for n in $NAMES; do
  while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done
  case $n in *-sep) D=2012-09-27T20:00 ;; *-jan) D=2012-01-20T20:00 ;; *) D=2012-06-25T20:00 ;; esac
  case $n in
    inside*) one $n --stand ${INSIDE:-40.632404,-111.642418,20,6} --utc $D "$@" & ;;
    edge*) one $n --stand ${EDGE:-40.626465,-111.641441,20,8} --utc $D "$@" & ;;
    far*) one $n --stand ${FAR:-40.6050,-111.6424,0,-3} --eye ${FAR_EYE:-250} --fov 30 --utc $D "$@" & ;;
    top*) one $n --stand ${TOP:-40.6260,-111.6424,0,-30} --eye 700 --fov 50 --utc $D "$@" & ;;
  esac
done
wait
grep -h "trees-broadleaf" "$OUT"/raw/*/log.txt | sort | uniq -c | head -8
