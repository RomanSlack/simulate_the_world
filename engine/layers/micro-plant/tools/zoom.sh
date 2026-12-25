#!/bin/bash
# Zoom strip from the live engine (pod): zoom.sh OUT "d_m d_m ..." [flags]. Shared GPU lock, no timing claims.
set -uo pipefail
OUT=$1; DS=$2; shift 2; mkdir -p "$OUT"
BIN=$CARGO_TARGET_DIR/release/stw
SCENE="--stand ${STAND:-40.5800,-111.6150,200,-8} --utc ${UTC:-2012-06-25T21:00} --fov 40 --grass --trees --shrubs --forest --rock --clouds --materials analytic"
i=0
for z in $DS; do
  i=$((i+1)); d=$OUT/raw/$z; mkdir -p "$d"
  ( try() { tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-60}" --blade-zoom "$z" $SCENE "$@" > "$d/log.txt" 2>&1; }
    # one retry: other lanes can fill the shared GPU's memory
    { try "$@" || { sleep 15; try "$@"; }; } \
    && python3 -c "from PIL import Image; Image.open('$d/shot-00000.ppm').save('$OUT/z$z.jpg', quality=93)" && rm -f "$d"/*.ppm && echo "ok $z" || { echo "FAIL $z"; grep -v "^ *[0-9]*:" "$d/log.txt" | tail -6 | cut -c1-400; } ) &
  [ $((i % 2)) = 0 ] && wait
done
wait
