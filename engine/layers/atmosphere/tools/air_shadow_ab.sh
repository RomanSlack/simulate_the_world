#!/bin/bash
# ADR 0305: the live engine with and without shaded air, on the pod after a release build:
#   tools/remote bash layers/atmosphere/tools/air_shadow_ab.sh [WARM]
# Writes out/air/<view>-{off,on}.jpg, the difference x 4, and the change in 8-bit codes.
set -uo pipefail
O=out/air; mkdir -p $O; B=$CARGO_TARGET_DIR/release/stw; W=${1:-120}
P=40.701214,-111.858794
F="--trees --shrubs --rock --forest --materials analytic"
one() { # name, STW_AIR_SHADOW, flags
  local d=$O/raw/$1-$2; mkdir -p $d; rm -f $d/*
  STW_AIR_SHADOW=$2 tools/gpu-lock --shared timeout -k 10 150 $B --headless --no-hud --shots 0 --warm $W --size 1280x720 --shots-dir $d --stats $d/stats.jsonl "${@:3}" $F > $d/log.txt 2>&1 || tail -3 $d/log.txt
}
view() {
  one "$1" 0 "${@:2}"; one "$1" 1 "${@:2}"
  python3 - $O "$1" <<'PY'
import sys
from PIL import Image, ImageChops
import numpy as np
o, n = sys.argv[1:]
a, b = (Image.open(f"{o}/raw/{n}-{k}/shot-00000.ppm").convert("RGB") for k in "01")
a.save(f"{o}/{n}-off.jpg", quality=90); b.save(f"{o}/{n}-on.jpg", quality=90)
d = np.asarray(b, float) - np.asarray(a, float)
Image.fromarray(np.clip(128 + 4 * d, 0, 255).astype("uint8")).save(f"{o}/{n}-diff4.jpg", quality=90)
print(f"{n}: mean change {d.mean():.2f} codes, 1st and 99th percentile {np.percentile(d,1):.1f} {np.percentile(d,99):.1f}")
PY
  rm -f $O/raw/$1-*/*.ppm
}
view sunrise --stand $P,65,8 --fov 60 --utc 2012-06-25T12:35
view sunrise-west --stand $P,247,3 --fov 60 --utc 2012-06-25T12:35
view evening --stand $P,285,10 --fov 60 --utc 2012-06-26T01:45 --clouds
view owner --stand $P,156,2 --utc 2012-06-25T21:00 --clouds
