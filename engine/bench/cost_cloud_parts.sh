#!/bin/bash
# Each saving timed alone (cost_cloud_ab.sh has the views): p10 (least disturbed by other lanes), p50,
# p90 of the last 400 frames, and the image difference from the old passes. Pod only. Usage: OUT_DIR
OUT=$(realpath -m "$1"); mkdir -p "$OUT"
eval "$(sed -n '/^BIN=/p;/^\. bench/p;/^view() {/,/^}/p;/^expo()/p;/^run() {/,/^}/p' bench/cost_cloud_ab.sh)"
report() { python3 - "$OUT/$1" "$2" "$3" <<'P'
import sys, json, numpy as np
from PIL import Image
d, n, ref = sys.argv[1:]
q = lambda v, p: sorted(v)[min(len(v) - 1, int(p * len(v)))]
t = [x["passes"] for x in map(json.loads, open(f"{d}/{n}/stats.jsonl")) if x.get("type") == "gpu"][-400:]
s = [x["clouds.sky"] for x in t if x.get("clouds.sky", 0) > .02]
o = lambda k: np.asarray(Image.open(f"{d}/{k}.png").convert("RGB")).astype(float)
e = o(n) - o(ref)
print(d.split("/")[-1], n, *["| %s %.3f %.3f %.3f" % (p, *[q([x.get(p, 0) for x in t], z) for z in (.1, .5, .9)]) for p in ("clouds.shadow", "atmosphere.sky")],
      "| clouds.sky, its frames only, %.3f %.3f n %d" % (q(s, .1), q(s, .5), len(s)), "| image mean %.3f signed %.3f p99 %d" % (abs(e).mean(), e.mean(), np.percentile(abs(e), 99)), flush=True)
P
}
v=olympus-air
run $v old sky,shadow,froxel; report $v old old
run $v sky-froxel shadow; report $v sky-froxel old
STW_SHADOW=calm=1,strips=1 run $v shares sky,froxel; report $v shares old
STW_SHADOW=calm=1 run $v shares-strips sky,froxel; report $v shares-strips old
run $v shares-strips-calm sky,froxel; report $v shares-strips-calm old
v=twilight
run $v old sky,shadow,froxel; report $v old old
run $v sky-froxel shadow; report $v sky-froxel old
