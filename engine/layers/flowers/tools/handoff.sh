#!/bin/bash
# Rule 4 check (pod): the same ground drawn as plants, as the far tint, and without flowers.
# The second run without flowers shows the noise: ignore the others when it is not near 0.
# handoff.sh OUT ["pose" ...] ; prints the mean display-colour change each representation makes.
set -uo pipefail
OUT=$1; shift; mkdir -p "$OUT"
[ $# -gt 0 ] || set -- "a --stand 40.5800,-111.6150,200,-35 --eye 14 --utc 2012-07-19T18:30" "b --stand 40.7000,-111.7900,90,-35 --eye 14 --utc 2012-05-15T21:00" "grazing --stand 40.701214,-111.858794,156,-23.5 --utc 2012-06-25T21:00"
for p in "$@"; do
  n=${p%% *}; f=${p#* }
  for m in none none2 near far; do
    x=""; unset STW_FLOWERS_FAR; [ ${m%2} = none ] && x=--no-flowers; [ $m = far ] && export STW_FLOWERS_FAR=1
    d=$OUT/$n-$m; mkdir -p "$d"
    for try in 1 2; do tools/gpu-lock --shared timeout 200 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --shots 0 --warm 80 --size 1280x720 --grass --materials analytic --fov 50 --shots-dir "$d" $f $x > "$d/log.txt" 2>&1 && break; sleep 10; done
  done
  python3 - "$OUT" "$n" <<'P'
import sys, numpy as np
from PIL import Image
o, n = sys.argv[1:]
g = {m: Image.open(f"{o}/{n}-{m}/shot-00000.ppm") for m in ("none", "none2", "near", "far")}
s = Image.new("RGB", (2560, 360))
for i, m in enumerate(g): s.paste(g[m].resize((640, 360)), (640 * i, 0))
s.save(f"{o}/{n}.jpg", quality=90)
a = {m: np.asarray(x).astype(float)[60:] for m, x in g.items()}  # everything here is within 34 m
for m in ("none2", "near", "far"): print(n, m, "minus none, levels:", np.round((a[m] - a["none"]).reshape(-1, 3).mean(0), 2), "| 12 to 34 m at eye height 1.7:", np.round((a[m] - a["none"])[:80].reshape(-1, 3).mean(0), 2))
P
  rm -f "$OUT/$n"-*/*.ppm
done
