#!/bin/bash
# Tall-forb meadow in Albion Basin (about 40.58 N, 111.61 W, 2,850 m), third week of July, morning.
# Transfer test for flowers, grass, alpine and conifers. Runs on the pod, after the app is built:
#   STW_REMOTE_WT=/root/wt tools/remote bench/places/albion.sh OUT "eye down wide photo" [stw flags]
# One process per view, two at once, shared GPU lock, no timing claims. Writes OUT/<name>.jpg.
# ladder: the same ground from 10 to 500 m along one ray, exposure and white balance held, linear
# colour of the ground patch printed: does a meadow keep its mean colour with distance?
set -uo pipefail
OUT=$(realpath -m "$1"); NAMES=$2; shift 2; mkdir -p "$OUT"
BIN=${STW_BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
T="--utc 2017-07-21T15:30"
pose() { case $1 in
  eye) echo "--stand ${P:-40.5812,-111.6188},${H:-165},-7 --eye 1.6 --fov 50 $T";;
  down) echo "--stand ${P:-40.5812,-111.6188},${H:-165},-52 --eye 1.6 --fov 45 $T";;
  wide) echo "--stand ${P:-40.5812,-111.6188},${H:-165},-3 --eye 12 --fov 55 $T";;
  air) echo "--stand 40.5860,-111.6170,170,-22 --eye 450 --fov 55 $T";;
  # solved pose of ab081 (US Forest Service, public domain, 2017-07-29 09:18), alpine/views.json
  photo) echo "--stand 40.5806356,-111.6205464,335.626,-4.122 --eye 1.6 --fov 47.037 --size 1920x1280 --utc 2017-07-29T15:18";;
  esac; }
one() {
  local n=$1; shift; local d=$OUT/raw/$n; mkdir -p "$d"
  tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-120}" $(pose "$n") $FULL "$@" > "$d/log.txt" 2>&1 \
    && python3 -c "from PIL import Image; Image.open('$d/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && echo "ok $n $(grep -m1 "plants near" "$d/log.txt")" \
    || { echo "FAIL $n"; tail -4 "$d/log.txt" | cut -c1-300; }
}
i=0
for n in $NAMES; do
  if [ "$n" = ladder ]; then python3 bench/places/ladder.py "$OUT/ladder" "$BIN" "${P:-40.5812,-111.6188}" "$@"; continue; fi
  one "$n" "$@" & i=$((i+1)); [ $((i % 2)) = 0 ] && wait
done
wait
