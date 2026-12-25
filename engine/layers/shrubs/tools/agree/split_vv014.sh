#!/bin/bash
# vv014 with the ground's light times 0, 1/2, 1, 2 at one fixed exposure: 0 is the air alone; the four give the camera curve.
# Needs STW_GROUND_GAIN in apps/stw (diagnostic). Usage (engine/, after a build): split_vv014.sh OUT
set -uo pipefail
O=$(realpath -m "$1"); mkdir -p "$O"; shift
V=($(python3 -c "
import json; v=json.load(open('bench/mountains/views.json'))['vv014']; p=v['pose']; W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s --aod %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'],v['aod550']))"))
one() { local n=$1 g=$2; shift 2; mkdir -p "$O/$n"
  STW_GROUND_GAIN=$g tools/gpu-lock --shared timeout 200 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --shots 0 --shots-dir "$O/$n" --warm "${WARM:-120}" --trees --forest --rock --shrubs --materials analytic "${V[@]}" "$@" > "$O/$n/log.txt" 2>&1 || { echo "FAIL $n"; tail -3 "$O/$n/log.txt"; }; }
one auto 1
for g in 0 0.5 1 2; do one "g$g" $g --exif "${EXIF:-8,0.004,100}"; done
for d in 2 5; do STW_SHRUBS_DEBUG=$d one "dbg$d" 1 --exif "${EXIF:-8,0.004,100}"; done
STW_SHRUBS_OFF=1 one off 1 --exif "${EXIF:-8,0.004,100}"
STW_GROUND_GAIN=1 one nosun 1 --exif "${EXIF:-8,0.004,100}" --no-sun-vis
grep -hiE 'exposure|e_sky|sun_el|settings|iso' "$O/auto/log.txt" | head
python3 - "$O" <<'P'
import sys, glob, os
from PIL import Image
import numpy as np
O = sys.argv[1]; b = (1000, 1080, 1700, 1230); r = {}
for n in ['auto', 'g0', 'g0.5', 'g1', 'g2', 'dbg2', 'dbg5', 'off', 'nosun']:
    f = glob.glob(f'{O}/{n}/shot-*.ppm')
    if f:
        im = Image.open(f[0]).convert('RGB'); a = np.asarray(im.crop(b), float); r[n] = a
        im.save(f'{O}/{n}.jpg', quality=92); print(n, a.mean((0, 1)).round(1), 'p5/50/95 G', np.percentile(a[..., 1], [5, 50, 95]).round())
if 'dbg5' in r and 'g1' in r:
    d = r['dbg5']; crown = (d[..., 0] > 1.5 * d[..., 1]) ; shadow = d[..., 1] > 1.5 * d[..., 0]
    for n in ['g0', 'g0.5', 'g1', 'g2', 'off']:
        if n in r: print(n, 'crown', crown.mean().round(2), r[n][crown].mean(0).round(1) if crown.any() else None, 'shadow', shadow.mean().round(2), r[n][shadow].mean(0).round(1) if shadow.any() else None)
P
