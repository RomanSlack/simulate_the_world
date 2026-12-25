#!/bin/bash
# Transfer test: the quartz monzonite walls of lower Little Cottonwood Canyon (lane place-granite).
# Morning in late June, 10:00 local. Terrain 1.2 m lidar (L23), lithology granitic east of 111.775 W.
#   STW_REMOTE_WT=/root/wt tools/remote bench/places/little_cottonwood_granite.sh OUT "view view" [stw flags]
# Views: ground (canyon floor, up at the north wall), across (from the south slope, 700 m to the wall),
# wall (45 m off a 73 degree, 85 m tall face), close (11 m off it), foot (slab to talus to brush), mouth (wide, up the canyon from the
# valley), oct2008 (the standpoint of the Commons photo
# "Little Cottonwood Canyon Oct 2008", lifted 14 m over the oaks). UTC=2012-06-25T23:00 lights mouth and oct2008 as in the photos.
# Clear sky, so that the walls are lit; add --clouds for the day's clouds. Raw frames stay in /root/scratch/place-granite on the pod. BIN, WARM and UTC override.
set -uo pipefail
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
T=${UTC:-2012-06-25T16:00}
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
one() {
  local n=$1 raw; shift; raw=/root/scratch/place-granite/$(basename "$OUT")-$n-$$; mkdir -p "$raw"
  tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$raw" --warm "${WARM:-120}" --utc "$T" $FULL "$@" > "$raw/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -3 "$raw/log.txt" | cut -c1-400)"; return; }
  # out of GPU memory still exits 0 with a black frame
  if grep -q "wgpu error" "$raw/log.txt"; then echo "FAIL $n: $(grep -m1 "wgpu error" "$raw/log.txt")"; return; fi
  python3 -c "from PIL import Image; Image.open('$raw/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && echo "ok $n"
}
for v in $VIEWS; do
  while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done
  case $v in
    ground) one ground --stand 40.5722,-111.7640,35,20 --eye 1.7 --fov 55 "$@" & ;;
    across) one across --stand 40.5680,-111.7600,12,3 --eye 12 --fov 45 "$@" & ;;
    wall) one wall --stand 40.57454,-111.75736,323,0 --eye 49 --fov 50 "$@" & ;;
    close) one close --stand 40.574807,-111.757604,323,0 --eye 30 --fov 50 "$@" & ;;
    foot) one foot --stand 40.5733,-111.7590,15,12 --eye 1.7 --fov 55 "$@" & ;;
    mouth) one mouth --stand 40.5725,-111.7980,85,5 --eye 40 --fov 45 "$@" & ;;
    oct2008) one oct2008 --stand 40.572354,-111.78121,35,12 --eye 14 --fov 40 "$@" & ;;
    *) echo "unknown view $v" ;;
  esac
done
wait
