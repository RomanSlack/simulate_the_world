#!/bin/bash
# clouds-0021: GPU time of the `clouds` group along the default Dive (1920x1080, exclusive lock,
# nvidia-smi clocks logged), main's code path (ica=0, slab_near=0) and the branch default, one
# lock hold each. Prints p50 / p99 of the clouds group per run.
#   dive_timing.sh OUT [FRAMES=600:3000]
set -uo pipefail
OUT=$1 FR=${2:-600:3000}
CARGO_BUILD_JOBS=24 nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished"
BIN=$CARGO_TARGET_DIR/release/stw
mkdir -p $OUT
for run in main:ica=0,slab_near=0 branch:ica=1000; do
  n=${run%%:*} st=${run#*:}
  nvidia-smi --query-gpu=clocks.gr --format=csv,noheader,nounits -lms 100 > $OUT/$n.clocks.csv &
  SMI=$!
  STW_CLOUDS_SETTINGS=$st tools/gpu-lock timeout -k 10 280 $BIN --headless --no-hud --clouds --size 1920x1080 \
    --frames $FR --stats $OUT/$n.stats.jsonl > $OUT/$n.log 2>&1 || echo "$n failed"
  kill $SMI
done
python3 -I - $OUT <<'PY'
import json, sys
d = sys.argv[1]
for n in ["main", "branch"]:
    v = []
    for line in open(f"{d}/{n}.stats.jsonl"):
        r = json.loads(line)
        if r.get("type") == "gpu" and "clouds" in r["passes"]:
            v.append(r["passes"]["clouds"])
    v = sorted(v[30:])
    q = lambda p: v[min(len(v) - 1, int(p * len(v)))]
    c = sorted(int(l) for l in open(f"{d}/{n}.clocks.csv") if l.strip().isdigit())
    print(f"{n:7s} clouds n {len(v)} p50 {q(.5):.3f} p99 {q(.99):.3f} ms; clocks MHz median {c[len(c)//2]} min {c[0]}")
PY
