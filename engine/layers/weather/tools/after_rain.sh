#!/bin/bash
# Pairs of the same view on a dry day and after rain (ADR 0307), one at a time.
#   tools/remote layers/weather/tools/after_rain.sh OUT_DIR
set -uo pipefail
OUT=$(realpath -m "$1"); mkdir -p "$OUT/raw"
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
P=40.701214,-111.858794
one() { local n=$1; shift; mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 170 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" $FULL "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    && python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=90)" && echo "ok $n" \
    || { echo "FAIL $n"; tail -3 "$OUT/raw/$n/log.txt" | cut -c1-300; }
  rm -f "$OUT/raw/$n/"*.ppm; }
pair() { local n=$1 hour=$2; shift 2
  one "$n-dry" "$@" --weather auto
  one "$n-wet" "$@" --weather "auto,rained=$hour"; }
# 13:30 solar time, half an hour after the rain. Then 17:00, the same.
pair ground 13 --stand $P,156,-35 --utc 2012-06-25T21:00
pair owner 13 --stand $P,156,2 --utc 2012-06-25T21:00
pair olympus 16.5 --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30
