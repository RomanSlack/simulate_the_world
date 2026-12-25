# Report of bench/cost_cloud_ab.sh: pass times old and new, and image differences against the
# difference of two runs of the old passes.
import json
import sys

import numpy as np
from PIL import Image

out, views = sys.argv[1], sys.argv[2:]


def q(v, p):
    v = sorted(v)
    return v[min(len(v) - 1, int(p * len(v)))]


for v in views:
    print("==", v)
    for r in ["old", "old2", "new"]:
        rows = [json.loads(x) for x in open(f"{out}/{v}/{r}/stats.jsonl")]
        rows = [x for x in rows if x.get("type") == "gpu"][-400:]
        s = f"{r:5s} total p50 {q([x['gpu_ms_total'] for x in rows], .5):.2f} p99 {q([x['gpu_ms_total'] for x in rows], .99):.2f}"
        for p in ["clouds.shadow", "clouds.sky", "atmosphere.sky", "clouds.march"]:
            t = [x["passes"].get(p, 0) for x in rows]
            s += f" | {p} {q(t, .5):.3f} {q(t, .9):.3f} {q(t, .99):.3f}"
        print(s, "n", len(rows))
    im = {r: np.asarray(Image.open(f"{out}/{v}/{r}.png").convert("RGB")).astype(float) for r in ["old", "old2", "new"]}
    for a, b in [("old", "old2"), ("old", "new"), ("old2", "new")]:
        d = np.abs(im[a] - im[b])
        print(f"  {a}-{b}: mean {d.mean():.3f} p99 {np.percentile(d, 99):.0f} max {d.max():.0f} signed {(im[b] - im[a]).mean():+.3f}")
