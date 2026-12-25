#!/bin/bash
# lane skyline: ridge lines before and after, on the pod. One process per clock time and size.
# BIN=copy/of/stw bench/skyline.sh OUT_DIR [stw flags]; VIEWS="ridges vv014 vv009 blanche", WARM (120).
# STW_SKYLINE=0 gives the "before" with the same binary. Writes OUT_DIR/<name>.jpg.
set -uo pipefail
cd "$(dirname "$0")/.."
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
P=40.701214,-111.858794
RIDGES=${RIDGES:-"r0:40.693,-111.740,140,-1:511:35;r1:40.705,-111.700,180,0:432:35;r2:40.645,-111.700,75,-2:215:35;r3:40.635,-111.650,200,1:197:35;r4:40.700,-111.780,120,2:300:35;owner:$P,156,2:1.7:50;tele:$P,140,3:1.7:12"}
one() { # name, flags: every image the process writes
  local n=$1 d=$OUT/raw-$1; shift; mkdir -p "$d"
  tools/gpu-lock --shared timeout "${LIMIT:-600}" "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-120}" "$@" > "$OUT/$n.log" 2>&1 \
    && ! grep "wgpu error" "$OUT/$n.log" || { echo "FAIL $n"; tail -5 "$OUT/$n.log" | cut -c1-300; return; }
  python3 - "$d" "$OUT" "$n" <<'PY'
import sys, glob, os
from PIL import Image
d, out, n = sys.argv[1:]
for p in glob.glob(d + "/*.ppm"):
    b = os.path.basename(p)
    m = b.split("-shot-")[0] if "-shot-" in b else n
    Image.open(p).save(f"{out}/{m}.jpg", quality=93); os.remove(p); print("ok", m)
PY
}
photo() { # solved photo pose from bench/mountains/views.json
  one "$1" $(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$1'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))") \
    --materials analytic --trees --forest --rock --shrubs "${@:2}"
}
for v in ${VIEWS:-ridges vv014 vv009 blanche}; do
  while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-3}" ]; do wait -n; done  # three renders at once per lane
  case $v in
    vv*) photo $v "$@" & ;;
    ridges) one ridges --stand $P,156,2 --utc 2012-06-25T21:00 --poses "$RIDGES" $FULL "$@" & ;;
    blanche) one blanche --scene blanche-golden $FULL "$@" & ;;
  esac
done
wait
