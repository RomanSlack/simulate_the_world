#!/bin/bash
# Snow poses, one process each (lane water-snow-b2). Runs on the pod:
#   STW_REMOTE_WT=/root/wt tools/remote [env STW_SNOW_DEPTH=0] bench/snow_set.sh OUT_DIR "pose pose..." [stw flags...]
# Poses: snow high wall late plain cleft olympus. Shared GPU lock, no timing claims.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
# Raw frames stay on the pod, outside the synced worktree; the next run writes over them.
RAW=/root/raw-water-snow-b2
POSES=$1; shift
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
one() { # name, flags...
  local n=$1; shift; mkdir -p "$RAW/$n"
  tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$RAW/$n" --warm "${WARM:-120}" --size "${SIZE:-1920x1080}" "$@" > "$RAW/$n/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -2 "$RAW/$n/log.txt" | tr '\n' ' ' | cut -c1-300)"; return; }
  python3 -c "from PIL import Image; Image.open('$RAW/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && echo "ok $n $(grep -h 'snow \(thickness\|lay\)' "$RAW/$n/log.txt" | head -1)"
}
pose() {
  local n=$1; shift
  case $n in
    bare)    one $n --scene fresh-snow --clouds --trees --rock --forest --materials analytic "$@";;
    snow)    one $n --scene fresh-snow $FULL "$@";;
    plain)   one $n --stand 40.701214,-111.858794,140,-14 --fov 60 --utc 2026-12-07T17:30 --snow $FULL "$@";;
    high)    one $n --stand 40.60640,-111.69290,150,-2 --eye 3 --fov 55 --utc 2026-12-07T18:00 --snow $FULL "$@";;
    wall)    one $n --stand 40.60640,-111.69290,146,9 --eye 3 --fov 18 --utc 2026-12-07T18:00 --snow $FULL "$@";;
    late)    one $n --stand 40.60640,-111.69290,150,-2 --eye 3 --fov 55 --utc 2012-05-10T21:00 --snow $FULL "$@";;
    olympus) one $n --stand 40.701214,-111.858794,118,4 --fov 22 --utc 2026-12-07T20:30 --snow $FULL "$@";;
    cleft)   one $n --stand 40.701214,-111.858794,118,4 --fov 22 --utc 2012-06-25T21:00 --snow $FULL "$@";;
    vv014)   one $n $(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['vv014'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --utc %s --aod %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],v['utc'],v['aod550']))") --materials analytic --trees --forest --rock --shrubs "$@";;
    *) echo "unknown pose $n";;
  esac
}
for p in $POSES; do
  while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-1}" ]; do wait -n; done
  pose "$p" "$@" &
done
wait
