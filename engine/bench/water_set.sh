#!/bin/bash
# Water and snow close poses (lane water-snow). Runs on the pod:
#   STW_REMOTE_WT=/root/wt tools/remote bench/water_set.sh OUT_DIR "pose pose..." [extra stw flags...]
# Poses: shore bank rim far creek drop trib canyon canyonbank jordan snowlow snowhigh couloir. Shared GPU lock, no timing claims.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
POSES=$1; shift
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--clouds --trees --grass --shrubs --rock --forest --micro --rivers --materials analytic --taa on"
one() { # name, flags...
  local n=$1; shift; mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-160}" --size "${SIZE:-1600x900}" "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -2 "$OUT/raw/$n/log.txt" | tr '\n' ' ' | cut -c1-300)"; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"
}
J=2012-06-25T17:00
pose() {
  local n=$1; shift
  case $n in
    shore)    one $n --stand 40.60610,-111.69310,151,-1 --fov 56 --utc $J $FULL "$@";;
    bank)     one $n --stand 40.606146,-111.692602,140,-20 --fov 58 --utc $J $FULL "$@";;
    shallows) one $n --stand 40.606124,-111.692572,125,-38 --fov 50 --utc $J $FULL "$@";;
    rim)      one $n --stand 40.60640,-111.69290,150,-9 --eye 8 --fov 50 --utc $J $FULL "$@";;
    far)      one $n --stand 40.60800,-111.69480,148,-12 --eye 90 --fov 45 --utc $J $FULL "$@";;
    creek)    one $n --stand 40.622856,-111.755110,102,-14 --fov 55 --utc $J $FULL "$@";;
    drop)     one $n --stand 40.603872,-111.700038,112,-28 --fov 62 --utc $J $FULL "$@";;
    trib)     one $n --stand 40.617388,-111.682352,99,-23 --fov 52 --utc $J $FULL "$@";;
    canyon)   one $n --stand 40.629371,-111.739258,75,3 --eye 1.5 --fov 50 --utc $J $FULL "$@";;
    canyonbank) one $n --stand 40.629290,-111.739350,50,-4 --eye 1.7 --fov 50 --utc $J $FULL "$@";;
    jordan)   one $n --stand 40.639244,-111.922542,271,-6 --utc $J $FULL "$@";;
    snowlow)  one $n --stand 40.701214,-111.858794,140,-12 --fov 60 --utc 2026-12-07T17:30 --snow $FULL "$@";;
    snowhigh) one $n --stand 40.60640,-111.69290,150,-6 --eye 3 --fov 55 --utc 2026-12-07T18:00 --snow $FULL "$@";;
    couloir)  one $n --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 30 --utc 2012-06-26T00:30 $FULL "$@";;
    *) echo "unknown pose $n";;
  esac
}
for p in $POSES; do
  while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-3}" ]; do wait -n; done
  pose "$p" "$@" &
done
wait
