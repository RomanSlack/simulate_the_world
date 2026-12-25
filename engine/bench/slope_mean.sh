#!/bin/bash
# ADR 0104: does the slope cover keep the measured mean with distance? The Olympus west face through
# lenses that keep about 3 km of it in frame, cover on and off, fixed exposure, terrain alone.
#   tools/remote bench/slope_mean.sh OUT
set -uo pipefail
OUT=$(realpath -m "$1"); mkdir -p "$OUT"; BIN=$CARGO_TARGET_DIR/release/stw
LOCK="tools/gpu-lock --shared"; [ "${LOCKED:-0}" = 1 ] && LOCK=  # the caller holds the lock
one() { # name cover stand eye fov
  local r=$OUT/$1-$2; mkdir -p "$r"
  STW_SLOPE_COVER=$2 $LOCK timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$r" --warm 100 --size 960x540 \
    --stand "$3" --eye "$4" --fov "$5" --utc 2012-06-25T22:00 --exif 8,0.005,100 --look off --aod 0.02 > "$r/log.txt" 2>&1 || { echo "FAIL $1"; tail -2 "$r/log.txt"; }
}
for c in 0 1; do
  one 01km5 $c 40.6569,-111.7900,90,0 500 60 &
  one 05km $c 40.6569,-111.8300,90,2.5 600 34 &
  wait
  one 20km $c 40.6569,-112.0075,90,0.3 800 8.6 &
  one 60km $c 40.6569,-112.4810,90,-0.9 1500 2.9 &
  wait
done
python3 - "$OUT" <<'P'
import sys, numpy as np
from PIL import Image
o = sys.argv[1]
def lin(p):
    x = np.asarray(Image.open(p).convert("RGB")).astype(float) / 255
    return np.where(x <= .04045, x / 12.92, ((x + .055) / 1.055) ** 2.4)
for n in ("01km5", "05km", "20km", "60km"):
    a, b = (lin(f"{o}/{n}-{c}/shot-00000.ppm")[300:] for c in (0, 1))  # lower part of the frame: ground only
    ya, yb = (x @ np.array([.2126, .7152, .0722]) for x in (a, b))
    print(n, "Y measured %.4f cover %.4f ratio %.3f" % (ya.mean(), yb.mean(), yb.mean() / ya.mean()),
          "r/g %.3f %.3f  b/g %.3f %.3f" % tuple(v for k in (0, 2) for v in (x[..., k].mean() / x[..., 1].mean() for x in (a, b))))
P
