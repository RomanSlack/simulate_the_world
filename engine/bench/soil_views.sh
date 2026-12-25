#!/bin/bash
# Soil share views (ADR 0172): olympus-air, vv014, and vv001 / vv009 as the no-loss check.
# Usage on the pod: bench/soil_views.sh OUT_DIR "air vv014" [stw flags...]; STW_SOIL_SHARES=0 is the old ground.
set -uo pipefail
OUT=$(realpath -m "$1"); V=$2; shift 2; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
one() {
  local n=$1 R; shift; R=/root/out-slopes-b2/$(basename "$OUT")-$n; mkdir -p "$R"
  tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$R" --warm "${WARM:-120}" "$@" > "$R/log.txt" 2>&1 || { echo "FAIL $n"; tail -5 "$R/log.txt"; return; }
  python3 -c "from PIL import Image; Image.open('$R/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && { grep "soil window" "$R/log.txt"; echo "ok $n"; }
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
