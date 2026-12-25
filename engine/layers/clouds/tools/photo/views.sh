#!/bin/bash
# Cloud review poses from the live engine (sky only: no vegetation, so a run takes seconds).
# On the pod: STW_REMOTE_WT=/root/wt tools/remote layers/clouds/tools/photo/views.sh OUT_DIR [names...]
# Extra stw flags in STW_FLAGS, warm frames in WARM. Shared GPU lock, no timing claims.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
P=40.701214,-111.858794
declare -A V=(
  [owner]="--stand $P,156,2 --utc 2012-06-25T21:00"
  [zoom]="--stand $P,200,4 --fov 15 --utc 2012-06-25T21:00"
  [up]="--stand $P,96,30 --utc 2012-06-25T21:00"
  [lowsun]="--stand $P,120,4 --utc 2012-06-26T01:45"
  [dusk]="--stand $P,120,6 --utc 2012-06-26T02:35"
  [sunset]="--stand $P,295,6 --utc 2012-06-26T02:35"
  [backlit]="--stand $P,285,12 --utc 2012-06-26T01:15"
  [above]="--stand $P,120,-12 --eye 9000 --utc 2012-06-25T21:00"
  [high]="--stand $P,120,-50 --eye 60000 --utc 2012-06-25T21:00"
)
one() {
  local n=$1 d="${RAW:-/root/clouds-raw}/$(basename "$(dirname "$OUT")")-$(basename "$OUT")-$1"; mkdir -p "$d"
  tools/gpu-lock --shared timeout 280 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-120}" ${V[$n]} --clouds --materials analytic ${STW_FLAGS:-} > "$d/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -3 "$d/log.txt" | tr '\n' ' ' | cut -c1-400)"; return; }
  python3 -c "from PIL import Image; Image.open('$d/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && echo "ok $n $(grep -i -E 'clouds' "$d/log.txt" | grep -i p50 | head -1 | cut -c1-200)"
}
[ $# -gt 0 ] || set -- owner zoom up lowsun backlit above high
for n in "$@"; do
  while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-3}" ]; do wait -n; done
  one "$n" &
done
wait
