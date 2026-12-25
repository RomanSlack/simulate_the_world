#!/bin/bash
# Lane agree-water: water from high up and far away. Runs on the pod: bench/agree_water.sh OUT "view ..."
# Views high, orbit: the Great Salt Lake; horizon: the lake from home toward a low sun; creek, creekup: a rapid near and from
# 120 m. Environment variables pass through to stw. One render at a time, shared GPU lock, no timing claims.
set -uo pipefail
OUT=$(realpath -m "$1"); mkdir -p "$OUT/raw"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --rivers --materials analytic --taa on"
for n in $2; do
  case $n in
    high)    v="--stand 40.95,-112.05,290,-18 --eye 9000 --fov 50 --utc 2012-06-25T18:00";;
    orbit)   v="--stand 41.05,-112.40,0,-85 --eye 380000 --fov 30 --utc 2012-06-25T18:00";;
    horizon) v="--stand 40.701214,-111.858794,297,1 --fov 15 --utc 2012-06-26T02:20";;
    creek)   v="--stand 40.622856,-111.755110,102,-14 --fov 55 --utc 2012-06-25T17:00";;
    creekup) v="--stand 40.622856,-111.755110,102,-35 --eye 120 --fov 40 --utc 2012-06-25T17:00";;
  esac
  tools/gpu-lock --shared timeout 300 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" --size 1600x900 $v $FULL > "$OUT/raw/$n.txt" 2>&1 || { echo "FAIL $n"; tail -3 "$OUT/raw/$n.txt" | cut -c1-300; continue; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && echo "ok $n"
done
