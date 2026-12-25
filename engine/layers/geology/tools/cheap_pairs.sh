#!/bin/bash
# The same poses with and without the skipped rock work (STW_ROCK_CHEAP), from one binary: stills, their
# difference against the noise of two equal runs, and per-pass p50 (shared GPU: indicative).
# Pod: STW_REMOTE_WT=/root/wt tools/remote layers/geology/tools/cheap_pairs.sh OUT "air vv014 near mid"
set -uo pipefail
OUT=$(realpath -m "$1"); BIN=$CARGO_TARGET_DIR/release/stw
. bench/swarm_pose.sh
FULL="--trees --grass --shrubs --rock --forest --materials analytic" # no clouds: they differ between runs
at() {
  case $1 in
    near) echo "--stand 40.6566,-111.7722,95,-10 --eye 20 --fov 50 --utc 2012-06-26T00:30";;
    mid) echo "--stand 40.6575,-111.7765,100,5 --eye 120 --fov 45 --utc 2012-06-26T00:30";;
    snow) echo "--stand 40.6575,-111.7765,100,5 --eye 120 --fov 45 --utc 2013-02-01T18:30 --snow";;
    air) pose olympus-air;;
    *) pose "$1";;
  esac
}
for v in $2; do
  for k in a:0:4 a2:0:4 b:1:0; do
    IFS=: read -r n cheap dbg <<< "$k"; d=$OUT/$n/$v; mkdir -p "$d"
    while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done
    # shellcheck disable=SC2046
    tools/gpu-lock --shared timeout 400 env STW_ROCK_CHEAP=$cheap STW_MAT_DEBUG="${dbg:-0}" ${DUMP:+STW_DUMP_LIGHT=1} "$BIN" --headless --no-hud --size 1920x1080 \
      --shots 0 --shots-dir "$d" --warm "${WARM:-250}" --per-pass --stats "$d/stats.jsonl" $(at "$v") $FULL --exif 8,0.0025,100 > "$d/log.txt" 2>&1 \
      || echo "FAIL $n $v: $(tail -2 "$d/log.txt" | cut -c1-300)" &
  done
done
wait
python3 - "$OUT" <<'P'
import json, statistics as st, sys
from pathlib import Path
import numpy as np
from PIL import Image
out = Path(sys.argv[1])
rd = lambda k, v: np.asarray(Image.open(out / k / v / "shot-00000.ppm").convert("RGB")).astype(np.int16)
ps = ("geology.rock", "geology.rock_material", "materials.detail")
for v in sorted(p.name for p in (out / "a").iterdir()):
    try:
        a = rd("a", v)
        for k in ("a2", "b"):
            e = np.abs(rd(k, v) - a).max(2)
            print(f"{v:9} a against {k:2}: mean {e.mean():.4f} p99.9 {np.percentile(e, 99.9):.0f} max {e.max()} over 2: {100 * (e > 2).mean():.3f} %")
    except FileNotFoundError as x:
        print(v, "missing", x)
    for k in ("a", "a2", "b"):
        f = out / k / v / "stats.jsonl"
        if f.exists():
            g = [r for r in map(json.loads, open(f)) if r["type"] == "gpu"][-100:]
            print(f"{v:9} {k:2} p50 ms " + "  ".join(f"{p} {st.median(r['passes'].get(p, 0) for r in g):.3f}" for p in ps) + f"  all {st.median(r['gpu_ms_total'] for r in g):.2f}")
P
