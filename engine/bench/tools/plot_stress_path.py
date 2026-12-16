#!/usr/bin/env python3
"""Chart for flight-camera-0004: the baked stress path over a GLO-30 hillshade,
with its height profile, AGL, speed and v/d as measured by the engine-side
check (`cargo run --release -p stw-flight-camera --example stress-agl`, which
writes out/flight-camera/stress-agl.csv).

Usage: /data/stw/.venv/bin/python -I bench/tools/plot_stress_path.py [OUT.png]
"""
import csv
import os
import sys
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
import rasterio
from rasterio.windows import from_bounds

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
REPO = Path(__file__).resolve().parents[2]
TILE = STW / "raw/copernicus_glo30/Copernicus_DSM_COG_10_N40_00_W112_00_DEM.tif"
dest = Path(sys.argv[1]) if len(sys.argv) > 1 else REPO / "gallery/2026-12-10/330-stress-path-glo30.png"

rows = list(csv.DictReader(open(REPO / "out/flight-camera/stress-agl.csv")))
f = lambda k, seg=None: np.array([float(r[k]) for r in rows if seg is None or r["segment"] in seg])
st = ("stress",)
t, lat, lon = f("t_s", st), f("lat_deg", st), f("lon_deg", st)
h, terr, agl = f("h_m", st), f("terrain_h_m", st), f("agl_m", st)
speed, vod, near = f("speed_m_s", st), f("v_over_d", st), f("nearest_m", st)
ex = ("exit",)
lat_x, h_x, terr_x, agl_x = f("lat_deg", ex), f("h_m", ex), f("terrain_h_m", ex), f("agl_m", ex)

W, E, S, N = -112.02, -111.90, 40.62, 40.74
with rasterio.open(TILE) as ds:
    win = from_bounds(W, S, E, N, ds.transform)
    z = ds.read(1, window=win).astype(float)
dy = 30.87
dx = 30.87 * np.cos(np.radians(40.68))
gy, gx = np.gradient(z, dy, dx)
slope = np.arctan(np.hypot(gx, gy))
aspect = np.arctan2(-gx, gy)
az, alt = np.radians(315.0), np.radians(45.0)
shade = np.sin(alt) * np.cos(slope) + np.cos(alt) * np.sin(slope) * np.cos(az - aspect)

fig = plt.figure(figsize=(15, 6.2), dpi=90)
ax = fig.add_subplot(1, 3, 1)
ax.imshow(shade, cmap="gray", extent=(W, E, S, N), aspect=1 / np.cos(np.radians(40.68)), vmin=0, vmax=1)
im = ax.imshow(z, cmap="terrain", alpha=0.35, extent=(W, E, S, N), aspect=1 / np.cos(np.radians(40.68)),
               vmin=1250, vmax=1700)
ax.plot(lon, lat, "r-", lw=2.5, label="stress (10 s, 4.46 km)")
ax.plot(f("lon_deg", ex), lat_x, "c-", lw=2.5, label="exit (3 s, to 2 m AGL)")
ax.plot(lon[0], lat[0], "wo", ms=6, mec="k")
ax.annotate("start 40.700 N\n111.960 W", (lon[0], lat[0]), xytext=(8, 4), textcoords="offset points",
            fontsize=8, color="w")
ax.set_xlabel("longitude (deg)")
ax.set_ylabel("latitude (deg)")
ax.set_title("(a) Copernicus GLO-30 surface model (roofs and trees\nincluded), Salt Lake Valley floor; heading south",
             fontsize=10)
ax.legend(fontsize=8, loc="upper right")
fig.colorbar(im, ax=ax, fraction=0.04, label="EGM2008 height (m)")

ax2 = fig.add_subplot(1, 3, 2)
dist = (lat[0] - lat) * 111_032.0 / 1000.0
ax2.plot(dist, terr, color="saddlebrown", lw=0.8, label="terrain (GLO-30 + EGM2008, ellipsoidal)")
ax2.plot(dist, h, "r-", lw=1.2, label="camera (terrain low-passed, sigma 100 m, + 100 m)")
ax2.set_xlabel("distance along track (km)")
ax2.set_ylabel("ellipsoidal height (m)")
ax2b = ax2.twinx()
ax2b.plot(dist, agl, "b-", lw=0.7, label="AGL (right axis)")
ax2b.axhspan(90, 110, color="b", alpha=0.06)
ax2b.set_ylim(60, 120)
ax2b.set_ylabel("AGL (m); band = 100 +/- 10 m", color="b")
ax2.set_ylim(1240, 1470)
ax2.legend(fontsize=8, loc="upper left")
ax2.set_title(f"(b) height profile: AGL {agl.min():.1f} to {agl.max():.1f} m\n"
              f"(true nearest distance down to {np.nanmin(near):.1f} m)", fontsize=10)
ax2.grid(alpha=0.3)

ax3 = fig.add_subplot(1, 3, 3)
ax3.plot(t - t[0], speed, "k-", lw=0.8, label="speed (m/s, left)")
ax3.axhline(447.04, color="gray", ls=":", lw=1)
ax3.set_ylim(400, 500)
ax3.set_xlabel("time in stress segment (s)")
ax3.set_ylabel("speed (m/s); dotted = 1000 mph")
ax3b = ax3.twinx()
ax3b.plot(t - t[0], vod, "r-", lw=0.8, label="v/d (1/s, right)")
ax3b.axhspan(4.47 * 0.98, 4.47 * 1.02, color="r", alpha=0.08)
ax3b.set_ylim(4.2, 4.75)
ax3b.set_ylabel("v / AGL (1/s); band = 4.47 +/- 2%", color="r")
err = np.abs(vod / 4.47 - 1).max() * 100
ax3.set_title(f"(c) speed = R_max x AGL holds v/d at the cap:\nworst {err:.2f}% "
              f"(speed {speed.min():.0f} to {speed.max():.0f} m/s, mean {speed.mean():.1f})", fontsize=10)
h1, l1 = ax3.get_legend_handles_labels()
h2, l2 = ax3b.get_legend_handles_labels()
ax3.legend(h1 + h2, l1 + l2, fontsize=8, loc="lower right")
ax3.grid(alpha=0.3)
fig.tight_layout()
dest.parent.mkdir(parents=True, exist_ok=True)
fig.savefig(dest, dpi=90)
print("wrote", dest, dest.stat().st_size)
