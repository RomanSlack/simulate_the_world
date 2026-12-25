#!/bin/bash
# Mirror Lake, western Uinta Mountains (40.704 N, 110.888 W, 3,060 m), midday in mid July.
# Transfer test: the place lies outside every regional data set (terrain here is 30 m).
# On the pod: tools/remote bench/places/uinta.sh NEW_OUT_DIR [view...]   (WARM=120, BIN=.../stw, EXTRA="flags")
# One view after the other, one process each. Deletes nothing: give every run a new OUT_DIR.
set -uo pipefail
OUT=$(realpath -m "$1"); shift
[ ! -e "$OUT" ] || { echo "$OUT exists: name a new folder"; exit 2; }
mkdir -p "$OUT"
RAW=/root/place-uinta-raw/$(basename "$OUT")-$$   # raw frames stay on the pod
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic --utc 2022-07-15T19:00"
declare -A V=(
  [shore]="--stand 40.7040,-110.8908,95,0 --fov 45"              # west shore, over the lake to Mount Agassiz
  [bald]="--stand 40.7025,-110.8852,253,8 --fov 40"              # south-east shore, over the lake to Bald Mountain
  [wide]="--stand 40.6960,-110.9010,62,-9 --eye 450 --fov 50"    # above Bald Mountain Pass, over the lakes to Hayden Peak and Mount Agassiz
)
[ $# -gt 0 ] || set -- shore bald wide
for n in "$@"; do
  mkdir -p "$RAW/$n"
  tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$RAW/$n" --warm "${WARM:-120}" ${V[$n]} $FULL ${EXTRA:-} > "$OUT/$n.log" 2>&1 \
    || { echo "FAIL $n: $(tail -2 "$OUT/$n.log" | tr '\n' ' ' | cut -c1-400)"; continue; }
  python3 -c "from PIL import Image; Image.open('$RAW/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=90)" && echo "ok $n"
done
