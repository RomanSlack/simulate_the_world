#!/bin/bash
# Before and after pairs of the rock formations (ADR 0253) from one binary, one process per view.
#   STW_REMOTE_WT=/root/wt tools/remote bench/rock_formations.sh OUT FORM_DIR "vv014 air granite canyon"
# Writes OUT/<view>-<arm>.jpg; arms: off (as before), on (the default), granite and colours (STW_ROCK_COLOURS 1 and 2).
set -uo pipefail
OUT=$(realpath -m "$1"); FORM=$2; VIEWS=$3; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
one() { # view, arm, flags
  local n=$1-$2 raw f=$FORM c=0; raw=${RAW:-/dev/shm/col-rocks}/$n; mkdir -p "$raw"
  case $2 in off*) f=0 ;; granite) c=1 ;; colours) c=2 ;; esac; shift 2
  STW_GEOLOGY_FORMATION=$f STW_ROCK_COLOURS=$c tools/gpu-lock --shared timeout 300 "$BIN" --headless --no-hud --shots 0 --shots-dir "$raw" --warm "${WARM:-120}" "$@" > "$raw/log.txt" 2>&1
  grep -q "wgpu error" "$raw/log.txt" && { echo "FAIL $n: $(grep -m1 "wgpu error" "$raw/log.txt")"; return; }
  python3 -c "from PIL import Image; Image.open('$raw/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && echo "ok $n" || tail -3 "$raw/log.txt"
}
pose() { # the solved photo pose of bench/mountains/views.json
  python3 -c "
import json; v=json.load(open('bench/mountains/views.json'))['$1']; p=v['pose']; W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc']))"
}
for v in $VIEWS; do
  case $v in
    vv014) P="$(pose vv014) --trees --forest --rock --shrubs --materials analytic"; ARMS="off on" ;;
    air) P="--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 $FULL"; ARMS="off on" ;;
    granite) P="--stand 40.5680,-111.7600,12,3 --eye 12 --fov 45 --utc 2012-06-25T16:00 $FULL"; ARMS="off on granite colours" ;;
    canyon) P="--stand 40.6240,-111.7420,90,10 --eye 60 --fov 55 --utc 2012-06-25T20:00 $FULL"; ARMS="off on granite colours" ;;
    *) echo "unknown view $v"; continue ;;
  esac
  for a in ${ONLY:-$ARMS}; do
    while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done
    one "$v" "$a" $P &
  done
done
wait
