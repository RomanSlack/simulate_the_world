"""Pass times (p50 of the last 60 frames, shared GPU, indicative) and image means of oak_look.sh output.
Usage: oak_stats.py OUT [x0,y0,x1,y1 ...] (boxes as fractions of the image)"""
import glob, json, os, sys
import numpy as np
from PIL import Image

out, boxes = sys.argv[1], [tuple(map(float, b.split(","))) for b in sys.argv[2:]]
for f in sorted(glob.glob(out + "/*.stats.jsonl")):
    rows = [json.loads(l) for l in open(f) if l.strip()][-60:]
    name = os.path.basename(f)[:-12]
    times = {}
    for r in rows:
        for k, v in r.items():
            if isinstance(v, dict):
                for p, t in v.items():
                    if isinstance(t, (int, float)) and ("shrub" in p or "total" in p or "frame" in p):
                        times.setdefault(f"{k}.{p}", []).append(t)
    print(name, {k: round(float(np.median(v)), 3) for k, v in times.items()})
    if os.path.exists(f"{out}/{name}.jpg"):
        a = (np.asarray(Image.open(f"{out}/{name}.jpg").convert("RGB")) / 255.0) ** 2.2
        h, w, _ = a.shape
        for b in boxes:
            c = a[int(b[1] * h):int(b[3] * h), int(b[0] * w):int(b[2] * w)].reshape(-1, 3)
            y = c @ [0.2126, 0.7152, 0.0722]
            print("  box", b, "rgb", c.mean(0).round(4), "Y", y.mean().round(4), "sd/mean", (y.std() / y.mean()).round(3), "p5", np.percentile(y, 5).round(4))
