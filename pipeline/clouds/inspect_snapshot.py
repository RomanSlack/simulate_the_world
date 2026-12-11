"""Print summary statistics of a `stw.clouds.snapshot/1` file and one column (default: Twin Peaks)."""
import sys

import numpy as np

import arco
from build_snapshot import decode_height, decode_wp, read_snapshot

s = read_snapshot(sys.argv[1])
lat = 90 - 0.25 * np.arange(721)
w = arco.cell_area_weights(lat)[:, None] * np.ones((1, 1440))
print(s["id"], s["source"], s["attribution"][:60], "...")
for L, name in enumerate(["low", "mid", "high"]):
    d = s["layers"][L]
    f = d["cover"] / 255.0
    wp = decode_wp(d["wp"])
    th = decode_height(d["top"]) - decode_height(d["base"])
    has = f > 0
    fw = (f * w).sum()
    print(f"{name}: global cover {fw / w.sum():.3f}; cover-weighted share with wp=0: "
          f"{(f * w * (wp == 0)).sum() / fw:.4f}; median in-cloud wp {np.median(wp[has & (wp > 0)]):.1f} g/m2; "
          f"median thickness {np.median(th[has]):.0f} m; median ice {np.median(d['ice'][has]) / 255:.2f}")
la, lo = (float(sys.argv[2]), float(sys.argv[3])) if len(sys.argv) > 3 else (40.595, -111.721)
i, j = int(round((90 - la) / 0.25)), int(round((lo % 360) / 0.25)) % 1440
print(f"column {lat[i]:.2f} N {j * 0.25 - 360 if j * 0.25 > 180 else j * 0.25:.2f} E, land {s['land'][i, j] / 255:.2f}")
for L, name in enumerate(["low", "mid", "high"]):
    d = s["layers"][L]
    print(f"  {name}: cover {d['cover'][i, j] / 255:.3f} base {decode_height(d['base'][i, j]):.0f} m "
          f"top {decode_height(d['top'][i, j]):.0f} m wp {decode_wp(d['wp'][i, j]):.1f} g/m2 "
          f"ice {d['ice'][i, j] / 255:.2f} wind {float(d['wind_u'][i, j]):.1f},{float(d['wind_v'][i, j]):.1f} m/s")
