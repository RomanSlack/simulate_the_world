#!/bin/bash
# Snow poses, one process each (lane water-snow-b2). Runs on the pod:
#   STW_REMOTE_WT=/root/wt tools/remote env STW_SNOW_DEPTH=1 bench/snow_set.sh OUT_DIR "pose pose..." [stw flags...]
# Poses: snow high wall late plain cleft olympus. Shared GPU lock, no timing claims.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
POSES=$1; shift
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
one() { # name, flags...
  local n=$1; shift; mkdir -p "$OUT/raw/$n"; rm -f "$OUT/$n.jpg"
  tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" --size "${SIZE:-1920x1080}" "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -2 "$OUT/raw/$n/log.txt" | tr '\n' ' ' | cut -c1-300)"; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n $(grep -h 'snow \(thickness\|lay\)' "$OUT/raw/$n/log.txt" | head -1)"
}
pose() {
  local n=$1; shift
  case $n in
    snow)    one $n --scene fresh-snow $FULL "$@";;
    plain)   one $n --stand 40.701214,-111.858794,140,-14 --fov 60 --utc 2026-12-07T17:30 --snow $FULL "$@";;
    high)    one $n --stand 40.60640,-111.69290,150,-2 --eye 3 --fov 55 --utc 2026-12-07T18:00 --snow $FULL "$@";;
    wall)    one $n --stand 40.60640,-111.69290,146,9 --eye 3 --fov 18 --utc 2026-12-07T18:00 --snow $FULL "$@";;
    late)    one $n --stand 40.60640,-111.69290,150,-2 --eye 3 --fov 55 --utc 2012-05-10T21:00 --snow $FULL "$@";;
    olympus) one $n --stand 40.701214,-111.858794,118,4 --fov 22 --utc 2026-12-07T20:30 --snow $FULL "$@";;
    cleft)   one $n --stand 40.701214,-111.858794,118,4 --fov 22 --utc 2012-06-25T21:00 --snow $FULL "$@";;
    *) echo "unknown pose $n";;
  esac
}
for p in $POSES; do
  while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-2}" ]; do wait -n; done
  pose "$p" "$@" &
done
wait
