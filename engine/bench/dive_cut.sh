#!/bin/bash
# Which passes run along the Dive without painting? Every layer on; each still again with one pass
# cut (STW_CUT), compared with the noise of two equal runs. Runs on the pod:
# bench/dive_cut.sh OUT_DIR "FRAMES" "pass pass+pass ..." [extra stw flags...]
set -uo pipefail
OUT=$(realpath -m "$1"); FRAMES=$2; CUTS=$3; shift 3
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
for f in $FRAMES; do
  for k in off off2 $CUTS; do
    d=$OUT/$f/$k; mkdir -p "$d"; [[ $k = off* ]] && c= || c=${k//+/,}
    tools/gpu-lock --shared env STW_CUT="$c" STW_NEEDLES_LOG=1 STW_TALUS_LOG=1 timeout 170 "$BIN" --headless --no-hud --size 1920x1080 \
      --shots-dir "$d" --warm "${WARM:-250}" --exif 8,0.0025,100 --per-pass --stats "$d/stats.jsonl" --path dive-orbit-to-summit --shots "$f" $FULL "$@" > "$d/log.txt" 2>&1 \
      || echo "FAIL $f $k: $(tail -1 "$d/log.txt" | cut -c1-200)"
  done
  python3 - "$OUT/$f" $CUTS <<'P'
import json, sys
from pathlib import Path
import numpy as np
from PIL import Image
d = Path(sys.argv[1])
def im(k):
    p = sorted((d / k).glob("*.ppm"))
    return np.asarray(Image.open(p[0]).convert("RGB")).astype(np.int16) if p else None
rows = [r for r in map(json.loads, (d / "off/stats.jsonl").read_text().splitlines()) if r["type"] == "gpu"][-40:]
base = im("off")
for k in ["off2", *sys.argv[2:]]:
    x = im(k)
    if x is None or base is None:
        print(f"{d.name:>5} {k:40} missing"); continue
    e = np.abs(x - base).max(2)
    ms = sum(float(np.median([r["passes"].get(n, 0.0) for r in rows])) for n in k.split("+"))
    print(f"{d.name:>5} {k:46} {ms:5.2f} ms  mean {e.mean():.4f} max {e.max():3d} over8 {(e > 8).sum():7d} px")
P
done
