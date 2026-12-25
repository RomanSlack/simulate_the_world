#!/bin/bash
# The rock face at its review poses (ADR 0165), on the pod:
#   tools/remote bench/rock_blocks.sh OUT "vv014 air mid near" [extra stw flags...]
# Two renders at a time, shared GPU lock. Environment switches (STW_ROCK_BLOCKS) pass through.
set -uo pipefail
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT"
BIN=$CARGO_TARGET_DIR/release/stw
RAW=/root/raw/terrain-b-b2/$(basename "$OUT") # large files stay on the pod, overwritten by the next run
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
one() {
  local n=$1; shift; mkdir -p "$RAW/$n"
  tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$RAW/$n" --warm "${WARM:-120}" "$@" > "$RAW/$n/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -2 "$RAW/$n/log.txt" | cut -c1-300)"; return; }
  python3 -c "from PIL import Image; Image.open('$RAW/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && echo "ok $n"
}
for v in $VIEWS; do
  while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done
  case $v in
    vv014) one vv014 --stand 40.684627,-111.797970,145.630,14.640 --eye 5 --fov 16.2 --size 1920x1285 --utc 2008-06-12T00:52 --aod 0.07 --trees --forest --rock --shrubs --materials analytic "$@" & ;;
    air) one air --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 $FULL "$@" & ;;
    mid) one mid --stand 40.6575,-111.7765,100,5 --eye 120 --fov 45 --utc 2012-06-26T00:30 $FULL "$@" & ;;
    near) one near --stand 40.6566,-111.7722,95,-10 --eye 20 --fov 50 --utc 2012-06-26T00:30 $FULL "$@" & ;;
  esac
done
wait
