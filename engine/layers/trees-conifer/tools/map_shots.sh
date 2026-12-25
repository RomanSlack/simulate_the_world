#!/bin/bash
# Conifer review poses: tools/remote layers/trees-conifer/tools/map_shots.sh OUT WARM vv014 air draw seam rain mid owner vv001
set -uo pipefail
OUT=$(realpath -m "$1"); WARM=$2; shift 2; mkdir -p "$OUT"
RAW=${RAW:-$OUT/raw} # full frames stay here; nothing is deleted
BIN=$CARGO_TARGET_DIR/release/stw
export STW_TERRAIN_PAGES=${STW_TERRAIN_PAGES:-$STW_DATA/derived/terrain/v4}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
one() { local n=$1; shift; mkdir -p "$RAW/$n"
  tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$RAW/$n" --warm $WARM "$@" > "$RAW/$n/log.txt" 2>&1 || { echo "FAIL $n: $(tail -4 "$RAW/$n/log.txt" | cut -c1-600)"; return; }
  python3 -c "from PIL import Image; Image.open('$RAW/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=93)" && echo "ok $n"; }
pose() { case $1 in
 vv014) one vv014 --stand 40.684627,-111.797970,145.63,14.64 --eye 5 --fov 16.2 --size 1920x1285 --utc 2008-06-12T00:52 --aod 0.07 --materials analytic --trees --forest --rock --shrubs;;
 air) one air --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 $FULL;;
 draw) one draw --stand 40.6700,-111.7900,135,8 --eye 60 --fov 30 --utc 2008-06-12T00:52 $FULL;;
 # Across the instances' handover to the traced spires (300 to 420 m).
 seam) one seam --stand 40.6659,-111.7854,140,-4 --eye 60 --fov 45 --utc 2008-06-12T00:52 $FULL;;
 # The same in rain: traced trees and instances must darken alike.
 rain) STW_START_RAIN=1 one rain --stand 40.6659,-111.7854,140,-4 --eye 60 --fov 45 --utc 2008-06-12T00:52 $FULL;;
 mid) one mid --stand 40.6700,-111.7900,135,2 --eye 250 --fov 20 --utc 2012-06-25T21:00 $FULL;;
 owner) one owner --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 $FULL;;
 vv001) V=$(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['vv001'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))"); one vv001 $V --materials analytic --trees --forest --rock --shrubs;;
 esac; }
for n in "$@"; do while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-3}" ]; do wait -n; done; pose $n & done; wait
