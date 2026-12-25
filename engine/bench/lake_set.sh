#!/bin/bash
# Lake Blanche review poses (lane view-lake). Runs on the pod:
#   STW_REMOTE_WT=/root/wt tools/remote bench/lake_set.sh OUT_DIR "pose pose..." [extra stw flags...]
# Poses: air (the blanche view of swarm_set.sh), p03 (photo refs/blanche/03.jpg, at its own GPS fix
# and heading, in June), bank (the north-west slabs of photos 06 and 12), edge (the waterline close
# up), across (long lens on the far shore from p03). Shared GPU lock, no timing claims.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
POSES=$1; shift
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --micro --materials analytic"
one() { # name, flags...
  local n=$1; shift; mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-160}" "$@" > "$OUT/raw/$n/log.txt" 2>&1
  local rc=$?
  if [ $rc -ne 0 ] || grep -q "wgpu error" "$OUT/raw/$n/log.txt"; then
    echo "FAIL $n: $(tail -2 "$OUT/raw/$n/log.txt" | tr '\n' ' ' | cut -c1-300)"; return
  fi
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"
}
J=2012-06-25T17:00
S="--size ${SIZE:-1600x1000}"
pose() {
  local n=$1; shift
  case $n in
    air)    one $n --scene blanche-golden $FULL "$@";;
    p03)    one $n --stand 40.60617,-111.69317,145,3 --eye 1.7 --fov 43 $S --utc 2012-06-25T20:42 $FULL "$@";;
    morn)   one $n --stand 40.60617,-111.69317,145,3 --eye 1.7 --fov 43 $S --utc $J $FULL "$@";;
    bank)   one $n --stand 40.60650,-111.69330,145,-6 --eye 3 --fov 50 $S --utc $J $FULL "$@";;
    edge)   one $n --stand 40.60610,-111.69265,140,-20 --eye 1.6 --fov 55 $S --utc $J $FULL "$@";;
    across) one $n --stand 40.60617,-111.69317,150,2 --eye 1.7 --fov 14 $S --utc $J $FULL "$@";;
    *) echo "unknown pose $n";;
  esac
}
for p in $POSES; do
  while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-3}" ]; do wait -n; done
  pose "$p" "$@" &
done
wait
