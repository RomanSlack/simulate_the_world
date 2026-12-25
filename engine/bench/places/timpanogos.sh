#!/bin/bash
# Mount Timpanogos, the cirques on its north-east side, morning in late July (a transfer test:
# the engine was tuned 35 km north of here). Runs on a pod through tools/remote:
#   tools/remote bench/places/timpanogos.sh OUT_DIR [extra stw flags...]
# VIEWS="basin wall" picks views, BIN=path another build, WARM=400 for finals, JOBS=1 or 2.
# basin: the pose of "Mount Timpanogos, UT.jpg" (Wikimedia Commons, Brian Smith, CC BY-SA 3.0),
# solved from its skyline against the USGS 10 m elevation model (mean error 0.25 degrees); 42 mm
# equivalent lens from its EXIF. wall: the GPS spot of "Mount Timpanogos Trail - panoramio
# (8).jpg" (photophat, CC BY 3.0). The engine never reads the photos.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
UTC=${UTC:-2012-07-25T15:30}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
one() { # name, flags...
  local n=$1; shift; mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" --utc "$UTC" "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -2 "$OUT/raw/$n/log.txt" | tr '\n' ' ' | cut -c1-300)"; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=90)" && echo "ok $n"
}
view() {
  case $1 in
    basin) one basin --stand 40.40360,-111.64400,193,7.55 --eye 1.7 --fov 31.9 --size 1280x853 $FULL "${@:2}" ;;
    ground) one ground --stand 40.40360,-111.64400,193,-14 --eye 1.7 --fov 45 --size 1280x853 $FULL "${@:2}" ;;
    wall) one wall --stand 40.39516,-111.63474,243,20 --eye 1.7 --fov 15 --size 1280x960 $FULL "${@:2}" ;;
    air) one air --stand 40.4060,-111.6290,232,-12 --eye 500 --fov 45 --size 1280x853 $FULL "${@:2}" ;;
    *) echo "no view $1" ;;
  esac
}
for v in ${VIEWS:-basin ground wall air}; do
  while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-2}" ]; do wait -n; done
  view "$v" "$@" &
done
wait
