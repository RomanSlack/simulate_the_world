"""Pictures and pass times of bench/halfres_ab.sh: half against full, and full against full again (the noise)."""
import json, statistics, sys
import numpy as np
from PIL import Image

out, n = sys.argv[1:3]
im = {v: np.asarray(Image.open(f"{out}/{n}-{v}/shot-00000.ppm")).astype("f4") for v in ("full", "again", "half")}
ms = {}
for v in im:
    rows = [json.loads(l) for l in open(f"{out}/{n}-{v}/stats.jsonl")]
    g = [r["passes"].get("lighting.local", 0) for r in rows if r.get("type") == "gpu"][-60:]
    ms[v] = statistics.median(g)
for a, b in (("full", "again"), ("full", "half")):
    d = im[b] - im[a]
    m = abs(d).max(-1)
    box = abs(d[: d.shape[0] // 8 * 8, : d.shape[1] // 8 * 8].reshape(d.shape[0] // 8, 8, d.shape[1] // 8, 8, 3).mean((1, 3)))
    print(f"{n:13} {a}/{b:6} mean {abs(d).mean():.3f} bias {d.mean():+.3f} p99 {np.percentile(m, 99):.1f} max {m.max():.0f} >8: {100 * (m > 8).mean():.2f}% | 8x8 means: mean {box.mean():.3f} max {box.max():.1f} | lighting.local p50 {ms[a]:.3f} {ms[b]:.3f} ms")
h, w, _ = im["full"].shape
y, x = h * 5 // 8, w // 3
Image.fromarray(np.concatenate([im[v][y : y + 360, x : x + 640] for v in ("full", "half")], 1).astype("u1")).save(f"{out}/{n}-full-half.jpg", quality=92)
