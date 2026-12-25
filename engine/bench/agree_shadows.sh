#!/bin/bash
# Mapped conifers' shadows at the hand-over from the trees' sun map to the traced trees
# (docs/research/agree-shadows-2026-12-25.md). On the pod, after the build:
#   bench/agree_shadows.sh OUT_DIR "0 1 2"     (values of STW_STAND_SHADE)
set -uo pipefail
OUT=$(realpath -m "$1"); mkdir -p "$OUT"
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
one() { # name, shade, flags...
  local n=$1-$2 s=$2; shift 2; mkdir -p "$OUT/raw/$n"
  STW_STAND_SHADE=$s tools/gpu-lock --shared timeout 200 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" \
    --warm "${WARM:-120}" --size 1600x900 $FULL "$@" > "$OUT/raw/$n/log.txt" 2>&1 || { echo "FAIL $n: $(tail -2 "$OUT/raw/$n/log.txt" | cut -c1-300)"; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && echo "ok $n"
}
for s in $2; do
  one toward $s --stand 40.6030,-111.6900,265,-24 --eye 110 --fov 40 --utc 2012-06-25T23:15 # sun about 45 deg, ahead
  one away $s --stand 40.6030,-111.6900,85,-24 --eye 110 --fov 40 --utc 2012-06-25T23:15
  one near $s --stand 40.6030,-111.6900,85,-4 --eye 2 --fov 60 --utc 2012-06-25T23:15
  one sunset $s --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T02:52
done
