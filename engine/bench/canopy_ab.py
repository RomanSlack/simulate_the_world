"""TEMP. Table for canopy_ab.sh."""
import json, os, sys, statistics as st, numpy as np
from PIL import Image
out, views = sys.argv[1], sys.argv[2:]
C = [int(x) for x in os.environ.get("CYCLE", "0,256,1,2,4,8,16,32,64,128,512,767").split(",")]
for v in views:
    try:
        rows = [json.loads(l) for l in open(f"{out}/{v}-time.jsonl")]
        g = [r for r in rows if r["type"] == "gpu"][-880:]
        for pas in ("grass.canopy", "grass.draw"):
            t = np.array([r["passes"].get(pas, 0) for r in g]); f = np.array([r["graph_frame"] for r in g]); n = len(C)
            off = min(range(n), key=lambda o: np.median(np.array([r["passes"].get("grass.canopy", 0) for r in g])[(f + o) % n == C.index(256)]))
            print(v, pas, " ".join(f"{c}:{np.median(t[(f + off) % n == i]):.3f}/{np.percentile(t[(f + off) % n == i], 10):.3f}" for i, c in enumerate(C)), f"({len(t) // n} frames each, p50/p10 ms)")
    except Exception as e: print(v, "time", repr(e))
    try:
        im = {k: np.asarray(Image.open(f"{out}/{v}-{k}/shot-00000.ppm")).astype(float) for k in ("a", "b", "new", "blades", "trees")}
        for x, y in (("a", "b"), ("a", "new"), ("b", "new")):
            d = np.abs(im[x] - im[y]); print(v, x, y, f"mean {d.mean():.3f} p99.9 {np.percentile(d, 99.9):.0f} max {d.max():.0f}, signed {(im[y]-im[x]).mean((0,1)).round(3)}")
        for k in ("blades", "trees"):
            m = im[k].max(2); print(v, k, "share", round(float((m > m.max() / 2).mean()), 4), "max", m.max(), "lower half", round(float((m[540:] > m.max() / 2).mean()), 4))
        for k in ("a", "new"): Image.fromarray(im[k].astype("uint8")).save(f"{out}/{v}-{k}.jpg", quality=92)
    except Exception as e: print(v, "image", repr(e))
