"""Contrast and colour against distance (ADR 0184): photo beside the live renders of
`bench/haze.sh one OUT VIEW NAME ..`, in three equal shares of the view's mountain pixels by
distance. Linear light through the inverse DoRF curve (haze_split.linear).
  python3 bench/haze_contrast.py OUT vv014 [more views]   (STW_DATA: photos and DEM distances)"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

args, sys.argv = sys.argv, sys.argv[:2]  # haze_split runs its views from argv; import it with none
from haze_split import DATA, HERE, REC709, linear  # noqa: E402

out = Path(args[1])
for v in args[2:]:
    view = json.loads((HERE / "mountains/views.json").read_text())[v]
    im = {"photo": linear(DATA / view["photo"])}
    im |= {k: linear(out / f"{v}-{k}.jpg") for k in ("old", "stirred", "layer") if (out / f"{v}-{k}.jpg").exists()}
    dist = np.load(DATA / f"derived/bench/mountains/{v}_dist.npy")
    mask = Image.new("L", dist.shape[::-1], 0)
    ImageDraw.Draw(mask).polygon([tuple(p) for p in view["region"]], fill=255)
    for poly in view.get("exclude", []):
        ImageDraw.Draw(mask).polygon([tuple(p) for p in poly], fill=0)
    m = (np.asarray(mask) > 0) & np.isfinite(dist)
    edges = np.percentile(dist[m], [0, 33.3, 66.7, 100])
    for a, b in zip(edges[:-1], edges[1:]):
        s = m & (dist >= a) & (dist <= b)
        row = []
        for k, x in im.items():
            y = x[s] @ REC709
            lo, hi = np.percentile(y, [5, 95])
            dark = x[s][y <= np.percentile(y, 25)].mean(0)
            row.append(f"{k} {hi / lo:.2f} (dark b/g {dark[2] / dark[1]:.2f})")
        print(f"{v} {np.median(dist[s]) / 1e3:5.1f} km  p95/p5  " + "  ".join(row))
