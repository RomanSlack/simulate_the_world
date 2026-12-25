#!/bin/bash
# Zoom strip from the live engine (pod), one process along the --blade-zoom path:
# zoom.sh OUT "d_m d_m ..." [stw flags]. Shared GPU lock, no timing claims. Writes OUT/z<d>.jpg.
set -uo pipefail
OUT=$1; DS=$2; shift 2; mkdir -p "$OUT/raw"
FROM=0.6; TO=0.00012; SECS=9.9
# path frame at which the eased zoom passes each distance (inverse of Zoom::distance)
FRAMES=$(python3 - $FROM $TO $SECS $DS <<'P'
import sys, math
a, b, t, *d = map(float, sys.argv[1:])
out = []
for x in d:
    y = min(max(math.log(x / a) / math.log(b / a), 0), 1); lo, hi = 0.0, 1.0
    for _ in range(50):
        m = (lo + hi) / 2; lo, hi = (m, hi) if m * m * (3 - 2 * m) < y else (lo, m)
    out.append(str(round(lo * t * 100)))
print(",".join(out))
P
)
run() { tools/gpu-lock --shared timeout 280 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --shots "$FRAMES" --shots-dir "$OUT/raw" --warm "${WARM:-50}" \
  --blade-zoom "$FROM,$TO,$SECS" --stand "${STAND:-40.579995,-111.61504,200,-8}" --utc "${UTC:-2012-06-25T21:00}" --fov 40 --clouds --materials analytic --grass "$@" > "$OUT/raw/log.txt" 2>&1; }
# one retry: other lanes can fill the shared GPU's memory
run "$@" || { sleep 15; run "$@"; } || { echo FAIL; grep -v "^ *[0-9]*:" "$OUT/raw/log.txt" | tail -6 | cut -c1-400; exit 1; }
python3 - "$OUT" "$FRAMES" $DS <<'P'
import sys, os
from PIL import Image
o, f, *d = sys.argv[1:]
for f, d in zip(f.split(","), d):
    p = f"{o}/raw/shot-{int(f):05}.ppm"; Image.open(p).save(f"{o}/z{d}.jpg", quality=93); os.remove(p); print("ok", d)
P
