"""Figure: the snow-ice field for one instant against the measured MODIS map.

    /data/stw/.venv/bin/python -I layers/snow-ice/tools/field_figure.py 20261207T2030 OUT.png
"""
import json
import os
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
key, out = sys.argv[1], sys.argv[2]
d = STW / "derived/snow-ice/field/v1" / key
meta = json.loads((d / "meta.json").read_text())
r = np.frombuffer((d / "region.rgba8").read_bytes(), np.uint8).reshape(480, 540, 4) / 255.0
f, v, dep = r[..., 0], r[..., 1], (r[..., 2] ** 2) * 4.0
m = np.load(STW / "derived/snow-ice/modis10a1/v1" / f"MYD_{key[:8]}.npz")
fsc = np.where(m["valid"] > 0.9, m["fsc"], np.nan)
vis = f * v
ext = [-114, -109.5, 38, 42]
fig, ax = plt.subplots(2, 3, figsize=(16, 9.5), dpi=90)
panels = [
    (dep, "SNODAS depth (m), interpolated to " + meta["instant_utc"], "Blues", 0, 1.0),
    (f, "f_ground: snow-covered ground fraction (model)", "Greys_r", 0, 1),
    (vis, "f_vis = f_ground (1 - k canopy): what the engine paints", "Greys_r", 0, 1),
    (fsc, "MODIS Aqua MYD10A1 FSC (measured; orange = cloud or no data)", "Greys_r", 0, 1),
    (vis - fsc, "f_vis - MODIS (red: model too snowy)", "RdBu_r", -1, 1),
    (1 - v, "canopy hiding k * canopy (ecology placeholder cover)", "Greens", 0, 0.4),
]
for a, (img, t, cm, lo, hi) in zip(ax.flat, panels):
    cmap = plt.get_cmap(cm).copy()
    cmap.set_bad("#e8a33d")  # orange: no clear MODIS view (cloud, night, missing)
    im = a.imshow(img, extent=ext, cmap=cmap, vmin=lo, vmax=hi, interpolation="nearest")
    a.set_title(t, fontsize=9)
    a.plot([-112.3, -111.4, -111.4, -112.3, -112.3], [40.3, 40.3, 41.0, 41.0, 40.3], "r-", lw=0.8)
    fig.colorbar(im, ax=a, shrink=0.8)
mt = meta["metrics"]
h = mt[[k for k in mt if k.endswith("heldout_half")][0]]
fig.suptitle(f"snow-ice field {meta['instant_utc']} (red box: the Dive). Held-out half vs MODIS: MAE {h['mae']}, bias {h['bias']:+}, binary agreement {h['binary_agree']}; fit {mt['fit_params']}", fontsize=10)
fig.tight_layout()
fig.savefig(out)
print("wrote", out)
