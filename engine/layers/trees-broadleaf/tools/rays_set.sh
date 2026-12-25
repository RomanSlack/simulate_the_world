#!/bin/bash
# Sun map against sun rays (ADR 0163), one binary (pod): tools/remote layers/trees-broadleaf/tools/rays_set.sh OUT "NAMES" [stw flags]
# Writes OUT/NAME-map.jpg and OUT/NAME-rays.jpg, and prints both runs' passes. WARM=400 for final stills.
set -uo pipefail
OUT=$(realpath -m "$1"); NAMES=$2; shift 2
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
one() { # name, rays 0 or 1, flags
  local n=$1-$([ "$2" = 1 ] && echo rays || echo map) on=$2; shift 2
  mkdir -p "$OUT/raw/$n"
  STW_SUN_RAYS=$on STW_SUN_RAYS_STATS=${STATS-1} tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" $FULL --per-pass --stats "$OUT/raw/$n/stats.json" "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    || { echo "FAIL $n"; tail -12 "$OUT/raw/$n/log.txt" | cut -c1-600; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=93)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"
}
P=40.701214,-111.858794
NOON=2012-06-25T21:00
for n in $NAMES; do
  case $n in
    under) pose="--stand 40.695500,-111.858420,0,-35 --utc $NOON" ;;
    foot) pose="--stand 40.695543,-111.857900,260,-14 --utc $NOON" ;;
    edge) pose="--stand 40.695330,-111.858450,8,-8 --utc $NOON" ;;
    valley-trees) pose="--stand $P,200,1 --fov 15 --utc $NOON --clouds" ;;
    owner) pose="--stand $P,156,2 --utc $NOON --clouds" ;;
    *) echo "no pose $n"; exit 2 ;;
  esac
  for on in ${ARMS:-0 1}; do
    while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done
    one "$n" "$on" $pose "$@" &
  done
done
wait
