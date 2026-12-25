#!/bin/bash
# Cost and pictures of the near conifers from one binary, one process per run, exposure fixed:
# tools/remote layers/trees-conifer/tools/shoots_ab.sh OUT "label=ENV=V[,ENV=V]" ...
# VIEWS="stand slope seam" (conifer-near's and scout-crowns' poses), WARM, LIMIT. Ends with the
# picture difference of each run from the first, the p50 per pass and the counts.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --materials analytic --forest --rock"
WALK="--path bench/paths/conifer-near.path.toml --planet wgs84 --utc 2012-06-26T00:45 --clouds-profile valley-view --taa on --near-shadows --sky-vis --aod 0.050 --no-vignetting"
for v in ${VIEWS:-stand slope seam}; do
  case $v in
    stand) P="$WALK --shots 0"; F=0;;
    slope) P="$WALK --shots 400"; F=400;;
    seam) P="--stand 40.6659,-111.7854,140,-4 --eye 60 --fov 45 --utc 2008-06-12T00:52 --shots 0"; F=0;;
  esac
  for r in "$@"; do
    D=$OUT/$v-${r%%=*}; mkdir -p "$D"; E=${r#*=}
    tools/gpu-lock --shared env STW_NEEDLES_LOG=1 ${E//,/ } timeout "${LIMIT:-400}" "$BIN" --headless --no-hud --shots-dir "$D" --warm "${WARM:-240}" --size 1920x1080 \
      --per-pass --stats "$D/stats.jsonl" --exif 8,0.004,100 $P $FULL > "$D/log.txt" 2>&1 || echo "FAIL $D: $(tail -4 "$D/log.txt" | cut -c1-600)"
    mv "$D/shot-$(printf %05d $F).ppm" "$D/shot.ppm"
  done
done
python3 - "$OUT" "${VIEWS:-stand slope seam}" "${@%%=*}" <<'P'
import json, sys, numpy as np
from pathlib import Path
from PIL import Image
out, views, labels = Path(sys.argv[1]), sys.argv[2].split(), sys.argv[3:]
rd = lambda p: np.asarray(Image.open(p).convert("RGB")).astype(np.int16)
for v in views:
    ref = None
    for l in labels:
        d = out / f"{v}-{l}"
        if not (d / "shot.ppm").exists(): print(v, l, "no picture"); continue
        im = rd(d / "shot.ppm"); ref = im if ref is None else ref
        e = np.abs(im - ref).max(2)
        Image.fromarray(im.astype(np.uint8)).save(out / f"{v}-{l}.jpg", quality=93)
        g = json.load(open(d / "stats.summary.json"))
        p = {k[14:]: round(x["p50"], 3) for k, x in g["groups"].items() if k.startswith("trees_conifer.")}
        log = [x for x in open(d / "log.txt") if x.startswith("shoots: ")][-2:]
        print(f"{v} {l}: diff mean {e.mean():.3f} p99 {np.percentile(e, 99):.0f} max {e.max()} bias {(im - ref).mean():+.3f} | total {g['gpu_ms_total']['p50']:.2f} {p} {g['gpu']}")
        print("   ", "    ".join(log).rstrip())
P
