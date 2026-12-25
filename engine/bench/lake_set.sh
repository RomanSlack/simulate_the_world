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
J=2012-06-25T17:00
pose() { # lat,lon,heading,pitch,eye,fov
  case $1 in
    p03)    echo 40.60617,-111.69317,145,3,1.7,43;;
    bank)   echo 40.60650,-111.69330,145,-6,3,50;;
    edge)   echo 40.60610,-111.69265,140,-20,1.6,55;;
    across) echo 40.60617,-111.69317,150,2,1.7,14;;
    high)   echo 40.60700,-111.69400,142,-8,25,45;;
    *) echo "$1";;
  esac
}
render() { # name, shots, names, flags...
  local n=$1 shots=$2 names=$3; shift 3; mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 420 "$BIN" --headless --no-hud --shots "$shots" --shots-dir "$OUT/raw/$n" --warm "${WARM:-160}" "$@" > "$OUT/raw/$n/log.txt" 2>&1
  local rc=$?
  if [ $rc -ne 0 ] || grep -q "wgpu error" "$OUT/raw/$n/log.txt"; then
    echo "FAIL $n: $(tail -2 "$OUT/raw/$n/log.txt" | tr '\n' ' ' | cut -c1-300)"; return
  fi
  python3 - "$OUT" "$n" $names <<'PY'
import sys, glob, os
from PIL import Image
out, n, *names = sys.argv[1:]
for f, name in zip(sorted(glob.glob(f"{out}/raw/{n}/shot-*.ppm")), names):
    Image.open(f).save(f"{out}/{name}.jpg", quality=92); os.remove(f); print("ok", name)
PY
}
# The shore poses share one run (--stops): the world loads once and holds one queue slot.
stops= shots= names= k=0
for p in $POSES; do
  if [ "$p" = air ]; then render air 0 air --scene blanche-golden $FULL "$@" & continue; fi
  stops+="${stops:+;}$(pose "$p")"; shots+="${shots:+,}$((1000 * k + 500))"; names+=" $p"; k=$((k + 1))
done
[ $k -eq 0 ] || render shore "$shots" "$names" --stand 40.60617,-111.69317,145,3 --stops "$stops" --size "${SIZE:-1600x1000}" --utc "${UTC:-$J}" $FULL "$@"
wait
