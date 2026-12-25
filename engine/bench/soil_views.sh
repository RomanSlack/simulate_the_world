#!/bin/bash
# Soil share views (ADR 0172): olympus-air, vv014, and vv001 / vv009 as the no-loss check.
# Usage on the pod: bench/soil_views.sh OUT_DIR "air vv014" [stw flags...]; STW_SOIL_SHARES=0 is the old ground.
set -uo pipefail
OUT=$(realpath -m "$1"); V=$2; shift 2; mkdir -p "$OUT"
[ "${BUILD:-1}" = 1 ] && { cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8; [ "${PIPESTATUS[0]}" = 0 ] || exit 1; }
BIN=$CARGO_TARGET_DIR/release/stw
one() {
  local n=$1; shift; mkdir -p "$OUT/raw-$n"
  tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw-$n" --warm "${WARM:-120}" "$@" > "$OUT/raw-$n/log.txt" 2>&1 || { echo "FAIL $n"; tail -5 "$OUT/raw-$n/log.txt"; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw-$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$OUT/raw-$n/"*.ppm && echo "ok $n"
}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
for v in $V; do
  while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done
  case $v in
    air) one air --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 $FULL "$@" & ;;
    near) one near --stand 40.6560,-111.7830,95,-12 --eye 60 --fov 50 --utc 2012-06-26T00:30 $FULL "$@" & ;;
    *) one "$v" $(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$v'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))") --materials analytic --trees --forest --rock --shrubs "$@" & ;;
  esac
done
wait
