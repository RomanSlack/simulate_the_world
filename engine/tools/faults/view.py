"""Lidar, coarse, zero-mean and full scarp side by side, and slope quantiles near the traces.   python view.py OUT.jpg DIR [DIR ...]"""
import sys

import numpy as np
from PIL import Image

from shade import shade

rows = []
for d in sys.argv[2:]:
    H = {k: np.fromfile(f"{d}/{k}.f32", np.float32) for k in ("truth", "coarse", "zero", "full", "near")}
    n = int(len(H["near"]) ** .5)
    H = {k: v.reshape(n, n) for k, v in H.items()}
    m = (H["near"] > .9) & np.isfinite(H["truth"]) & np.isfinite(H["coarse"])
    print(d, "ground near traces", m.mean().round(2))
    im = []
    for k in ("truth", "coarse", "zero", "full"):
        gy, gx = np.gradient(H[k])
        a = np.degrees(np.arctan(np.hypot(gx, gy)))
        r = H[k] - H["truth"]
        print("  %-7s slope q10..q99 %s  rms to lidar %.2f" % (k, np.nanquantile(a[m], [.1, .25, .5, .75, .9, .99]).round(1).tolist(), np.nanstd(r[m])))
        if k == "full":
            a, b = (H[k] - H["coarse"])[m], (H["truth"] - H["coarse"])[m]
            print("  added relief against what the page lacks: correlation %.2f, best gain %.2f, RMS %.2f of %.2f m" % (np.corrcoef(a, b)[0, 1], a @ b / (a @ a), a.std(), b.std()))
        im.append(np.asarray(Image.fromarray(shade(np.nan_to_num(H[k][::-1]))).resize((480, 480))))
        im.append(np.full((480, 6), 255, np.uint8))
    rows += [np.hstack(im), np.full((6, 4 * 486), 255, np.uint8)]
Image.fromarray(np.vstack(rows)).save(sys.argv[1], quality=80)
