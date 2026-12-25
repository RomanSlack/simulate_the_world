#!/bin/bash
# lane hour-sum, on the pod: views before (STW_SLOPE_SKY=0) and after ADR 0300, one binary, one
# render at a time. hour_sum_views.sh OUT [names...]
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"; WANT=" ${*:-vv014 vv009 owner owner-lowsun valley-trees olympus-0800 olympus-air blanche} "
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
one() { # name, flags...
  local n=$1; shift; case "$WANT" in *" $n "*) ;; *) return ;; esac
  for s in 0 1; do
    local d=$OUT/$n-$s; mkdir -p "$d"
    STW_SLOPE_SKY=$s tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-400}" "$@" > "$d/log.txt" 2>&1 \
      || { echo "FAIL $n $s: $(tail -2 "$d/log.txt" | tr '\n' ' ' | cut -c1-300)"; continue; }
    grep -o '"ev100": *[0-9.-]*' "$d/log.txt" | tail -1
  done
  python3 - "$OUT" "$n" <<'PY'
import sys, numpy as np
from PIL import Image
o, n = sys.argv[1:]
a, b = [Image.open(f"{o}/{n}-{s}/shot-00000.ppm").convert("RGB") for s in (0, 1)]
f = lambda i: np.asarray(i, float)
m = lambda x: np.round([x.mean((0, 1)), np.median(x, (0, 1))], 1).tolist()
print("ok", n, "mean, median rgb before", m(f(a)), "after", m(f(b)), "mean abs diff", round(abs(f(a) - f(b)).mean(), 2))
for i, s in ((a, "before"), (b, "after")): i.save(f"{o}/{n}-{s}.jpg", quality=88)
w = min(a.width, 1200); h = a.height * w // a.width; p = Image.new("RGB", (w, 2 * h + 6))
p.paste(a.resize((w, h)), (0, 0)); p.paste(b.resize((w, h)), (0, h + 6)); p.save(f"{o}/{n}-pair.jpg", quality=85)
PY
  rm -f "$OUT/$n-0/"*.ppm "$OUT/$n-1/"*.ppm
}
photo() { python3 -c "
import json; v = json.load(open('bench/mountains/views.json'))['$1']; p = v['pose']; W, H = v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s' % (p['lat'], p['lon'], p['heading_true'], p['pitch'], p['hag'], p['fov_v_deg'], W, H, v['utc']) + (' --aod %s' % v['aod550'] if 'aod550' in v else ''))"; }
P=40.701214,-111.858794; A="--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45"
for v in vv014 vv009; do one $v $(photo $v) --materials analytic --trees --forest --rock --shrubs; done
one owner-lowsun --stand $P,120,4 --utc 2012-06-26T01:45 --clouds $FULL
one olympus-0800 $A --utc 2026-07-15T14:00 $FULL
one olympus-1300 $A --utc 2026-07-15T19:00 $FULL
one owner --stand $P,156,2 --utc 2012-06-25T21:00 --clouds $FULL
one valley-trees --stand $P,200,1 --fov 15 --utc 2012-06-25T21:00 --clouds $FULL
one olympus-air $A --utc 2012-06-26T00:30 --clouds $FULL
one blanche --scene blanche-golden --clouds $FULL
