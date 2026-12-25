#!/bin/bash
# Sun map against sun rays (ADR 0163), one binary (pod): tools/remote layers/trees-broadleaf/tools/rays_set.sh OUT "NAMES" [stw flags]
# Writes OUT/NAME-map.jpg and OUT/NAME-rays.jpg with their logs. WARM=400 for final stills.
# WAIT_BUILD=N waits up to N times 20 s for the app first. Raw images stay on the pod; the next run overwrites them.
set -uo pipefail
OUT=$(realpath -m "$1"); NAMES=$2; shift 2
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
RAW=/root/raytrace-raw/now; mkdir -p "$OUT" "$RAW"
n=0; until [ -x "$BIN" ] || [ $n -ge "${WAIT_BUILD:-0}" ]; do sleep 20; n=$((n+1)); done
[ -x "$BIN" ] || { echo "no $BIN"; exit 1; }
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
one() { # name, rays 0 or 1, flags
  local n=$1-$([ "$2" = 1 ] && echo rays || echo map) on=$2; shift 2
  mkdir -p "$RAW/$n"
  local env=(STW_SUN_RAYS=$on); [ "${STATS:-1}" = 1 ] && env+=(STW_SUN_RAYS_STATS=1)
  env "${env[@]}" tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$RAW/$n" --warm "${WARM:-120}" $FULL --per-pass --stats "$RAW/$n/stats.json" "$@" > "$OUT/$n.log" 2>&1 \
    || { echo "FAIL $n"; tail -12 "$OUT/$n.log" | cut -c1-600; return; }
  python3 -c "from PIL import Image; Image.open('$RAW/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=93)" && echo "ok $n"
  grep -E "sun rays|panicked|error|WARNING" "$OUT/$n.log" | tail -8 | cut -c1-300
  tail -1 "$RAW/$n/stats.json" | cut -c1-6000 > "$OUT/$n.stats"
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
    lowsun) pose="--stand $P,120,4 --utc 2012-06-26T01:45 --clouds" ;;
    underlow) pose="--stand 40.695330,-111.858450,300,-6 --utc 2012-06-26T01:45" ;;
    cross) pose="--stand 40.696400,-111.858420,180,-3 --fov 30 --utc $NOON" ;; # trees from 100 m on: what jumps when one starts to be traced (STW_SUN_RAYS_M=250)
    *) echo "no pose $n"; exit 2 ;;
  esac
  for on in ${ARMS:-0 1}; do
    while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done
    one "$n" "$on" $pose "$@" &
  done
done
wait
echo "raw: $RAW"
