#!/bin/bash
# Checks of the sun rays (ADR 0163) on the pod: a 64 ray reference, flicker over four frames, a control.
# tools/remote layers/trees-broadleaf/tools/rays_check.sh ; FINE is a build with ADR 0135's fine map, COARSE one without.
set -uo pipefail
S=layers/trees-broadleaf/tools/rays_set.sh; O=out/check
FINE=${FINE:-$CARGO_TARGET_DIR/release/stw} COARSE=${COARSE:-$CARGO_TARGET_DIR/release/stw-r3}
export STATS=0
BIN=$FINE ARMS=1 STW_SUN_RAYS_N=64 WARM=400 $S $O/n64 "under foot"
BIN=$FINE WARM=404 $S $O/f404 under
BIN=$COARSE WARM=400 $S $O/own1 owner
BIN=$COARSE ARMS=0 WARM=400 $S $O/own2 owner
python3 - <<'PY'
from PIL import Image, ImageDraw, ImageFilter
import numpy as np
box = (1100, 400, 1920, 1080)
def im(p, b=None):
    i = Image.open('out/' + p).convert('RGB')
    return i.crop(b) if b else i
def lum(p, b=None, blur=0):
    i = im(p, b).convert('L')
    return np.asarray(i.filter(ImageFilter.GaussianBlur(blur)) if blur else i, float)
print('difference from 64 rays (mean of 255 levels), full detail and blurred by 4 px')
for n, b in (('under', box), ('foot', (0, 420, 1920, 1080))):
    for a in ('map', 'rays'):
        print(n, a, *[round(np.abs(lum(f'ps/{n}-{a}.jpg', b, s) - lum(f'check/n64/{n}-rays.jpg', b, s)).mean(), 2) for s in (0, 4)])
print('flicker, frame 400 to 404')
for a in ('map', 'rays'):
    print(a, round(np.abs(lum(f'ps/under-{a}.jpg', box) - lum(f'check/f404/under-{a}.jpg', box)).mean(), 2))
m, r, c = (lum('check/' + p) for p in ('own1/owner-map.jpg', 'own1/owner-rays.jpg', 'own2/owner-map.jpg'))
print('owner: rays to map', round(np.abs(r - m).mean(), 3), 'map to map', round(np.abs(c - m).mean(), 3))
names = (('r3/under-map.jpg', '25 cm sun map (merged)'), ('ps/under-map.jpg', '2.7 cm map (plant-shadows, ADR 0135)'), ('ps/under-rays.jpg', '4 rays per pixel (ADR 0163, off by default)'))
sheet = Image.new('RGB', (820 * 3, 710))
d = ImageDraw.Draw(sheet)
for k, (p, t) in enumerate(names):
    sheet.paste(im(p, box), (820 * k, 30)); d.text((820 * k + 8, 8), t, fill='white')
sheet.save('out/check/raytrace-01-crown-shadow.jpg', quality=88)
PY
