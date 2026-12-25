#!/bin/bash
# Which of the savings changes the picture (cost_cloud_ab.sh has the views; OUT_DIR must hold its
# <view>/old.png). Usage: OUT_DIR VIEW...
OUT=$(realpath -m "$1"); shift
eval "$(sed -n '/^BIN=/p;/^\. bench/p;/^view() {/,/^}/p;/^expo()/p;/^run() {/,/^}/p' bench/cost_cloud_ab.sh)"
for v in "$@"; do
  STW_SHADOW=calm=1 run "$v" shares-64 sky,froxel
  STW_SHADOW=calm=1,strips=1 run "$v" shares-64-nostrip sky,froxel
  run "$v" sky-froxel shadow
  python3 - "$OUT/$v" <<'P'
import sys, json, numpy as np
from PIL import Image
o = lambda n: np.asarray(Image.open(f"{sys.argv[1]}/{n}.png").convert("RGB")).astype(float)
q = lambda v, p: sorted(v)[min(len(v) - 1, int(p * len(v)))]
a = o("old")
for n in ["shares-64", "shares-64-nostrip", "sky-froxel"]:
    d = o(n) - a
    s = [json.loads(x) for x in open(f"{sys.argv[1]}/{n}/stats.jsonl")]
    t = [x["passes"] for x in s if x.get("type") == "gpu"][-400:]
    print(sys.argv[1].split("/")[-1], n, "mean abs %.3f signed %.3f p99 %d max %d" % (abs(d).mean(), d.mean(), np.percentile(abs(d), 99), abs(d).max()),
          *["| %s %.3f %.3f %.3f" % (p, *[q([x.get(p, 0) for x in t], z) for z in (.5, .9, .99)]) for p in ("clouds.shadow", "clouds.sky", "atmosphere.sky")])
P
done
