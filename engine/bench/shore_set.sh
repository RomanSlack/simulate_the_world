#!/bin/bash
# Water's edge poses (lane water-edge-b2, ADR 0186). Runs on the pod:
#   STW_REMOTE_WT=/root/wt tools/remote bench/shore_set.sh OUT_DIR "pose pose..." [extra stw flags...]
# Poses: along (1.5 m above the shore of Lake Blanche, looking along it), line (the water line at the
# feet), across (far shore, long lens), bank (photos 06 and 12), air (blanche of swarm_set.sh),
# creek (water-snow's). All lake poses lie within 200 m and share one run. No timing claims.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
POSES=$1; shift
# Raw frames stay on the pod, outside the synced tree; nothing is deleted.
RAW=/root/we-raw/$(date +%m%d-%H%M%S)-$(basename "$OUT")
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --micro --materials analytic"
J=2012-06-25T17:00
pose() { # lat,lon,heading,pitch,eye,fov
  case $1 in
    along)  echo "${ALONG:-40.60614,-111.69260,112,-13,1.5,55}";;
    line)   echo "${LINE:-40.60614,-111.69260,140,-32,1.5,50}";;
    across) echo 40.60617,-111.69317,150,2,1.7,14;;
    p03)    echo 40.60617,-111.69317,145,3,1.7,43;;
    bank)   echo 40.60650,-111.69330,145,-6,3,50;;
    *) echo "$1";;
  esac
}
render() { # name, shots, names, flags...
  local n=$1 shots=$2 names=$3; shift 3; mkdir -p "$RAW/$n"
  tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots "$shots" --shots-dir "$RAW/$n" --warm "${WARM:-120}" "$@" > "$RAW/$n/log.txt" 2>&1
  local rc=$?
  if [ $rc -ne 0 ] || grep -q "wgpu error" "$RAW/$n/log.txt"; then
    echo "FAIL $n: $(tail -4 "$RAW/$n/log.txt" | tr '\n' ' ' | cut -c1-600)"; return
  fi
  python3 - "$OUT" "$RAW/$n" $names <<'PY'
import sys, glob
from PIL import Image
out, raw, *names = sys.argv[1:]
for f, name in zip(sorted(glob.glob(f"{raw}/shot-*.ppm")), names):
    Image.open(f).save(f"{out}/{name}.jpg", quality=92); print("ok", name)
PY
}
stops= shots= names= k=0
for p in $POSES; do
  case $p in
    air) render air 0 air --scene blanche-golden $FULL "$@";;
    creek) render creek 0 creek --stand 40.622856,-111.755110,102,-14 --fov 55 --size 1600x900 --utc $J $FULL --rivers "$@";;
    *) stops+="${stops:+;}$(pose "$p")"; shots+="${shots:+,}$((1000 * k + 500))"; names+=" $p"; k=$((k + 1));;
  esac
done
[ $k -eq 0 ] || render shore "$shots" "$names" --stand 40.60617,-111.69317,145,3 --stops "$stops" --size "${SIZE:-1600x1000}" --utc "${UTC:-$J}" $FULL "$@"
# One sheet to look at.
nice python3 - "$OUT" $POSES <<'PY'
import sys, os
from PIL import Image
out, *names = sys.argv[1:]
ims = [Image.open(f"{out}/{n}.jpg") for n in names if os.path.exists(f"{out}/{n}.jpg")]
s = Image.new("RGB", (1800, 600 * ((len(ims) + 1) // 2)))
for k, i in enumerate(ims):
    i.thumbnail((896, 596)); s.paste(i, (k % 2 * 900, k // 2 * 600))
s.save(f"{out}/sheet.jpg", quality=88)
PY
