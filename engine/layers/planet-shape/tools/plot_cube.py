"""Charts for planet-shape-0002/0003 from `planet-shape-report` output.

Reads out/planet-shape/{report.json,distortion_level7.json} and
tests/fixtures/geodetic_wgs84.csv, writes two PNGs, and prints the WGS84
geodesic distance (pyproj Geod) from Twin Peaks to the nearest face edge as an
independent check of the report's chord-based estimate.

Usage: python plot_cube.py <out/planet-shape dir> <cube.png> <geodetic.png>
"""

import csv
import json
import math
import os
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
import pyproj

src, cube_png, geo_png = sys.argv[1], sys.argv[2], sys.argv[3]
here = os.path.dirname(os.path.abspath(__file__))
rep = json.load(open(os.path.join(src, "report.json")))
dm = json.load(open(os.path.join(src, "distortion_level7.json")))
n = dm["n"]

# ---- cube-sphere distortion map -------------------------------------------
areas = np.array([f["area_m2"] for f in dm["faces"]]).reshape(6, n, n)
angles = np.array([f["axis_angle_deg"] for f in dm["faces"]]).reshape(6, n, n)
rel = areas / areas.mean()
shear = np.abs(angles - 90.0)

dive = rep["dive"]


def uv_to_st(u):
    return 0.5 * math.sqrt(1 + 3 * u) if u >= 0 else 1 - 0.5 * math.sqrt(1 - 3 * u)


tp_s, tp_t = uv_to_st(dive["u"]), uv_to_st(dive["v"])
names = ["0 (+x)", "1 (+y)", "2 (+z, north)", "3 (-x)", "4 (-y, Utah)", "5 (-z, south)"]
fig, axes = plt.subplots(2, 6, figsize=(15, 5.6), dpi=90)
for f in range(6):
    a = axes[0, f]
    im0 = a.imshow(rel[f], origin="lower", extent=(0, 1, 0, 1), cmap="viridis", vmin=rel.min(), vmax=rel.max())
    a.set_title(f"face {names[f]}", fontsize=9)
    b = axes[1, f]
    im1 = b.imshow(shear[f], origin="lower", extent=(0, 1, 0, 1), cmap="magma", vmin=0, vmax=shear.max())
    for ax in (a, b):
        ax.set_xticks([0, 1])
        ax.set_yticks([0, 1])
        ax.tick_params(labelsize=7)
    if f == 4:
        for ax in (a, b):
            ax.plot([tp_s], [tp_t], marker="*", color="white", markersize=11, markeredgecolor="black")
axes[0, 0].set_ylabel("cell area / mean\n(j, t up)", fontsize=9)
axes[1, 0].set_ylabel("|axis angle - 90| (deg)", fontsize=9)
for ax in axes[1]:
    ax.set_xlabel("s (i right)", fontsize=8)
fig.colorbar(im0, ax=axes[0].tolist(), shrink=0.85, pad=0.01)
fig.colorbar(im1, ax=axes[1].tolist(), shrink=0.85, pad=0.01)
c10 = rep["cells_level10"]
fig.suptitle(
    f"S2 quadratic cube-sphere on WGS84 (geodetic-normal mapping), level 7 cells. Level 10: area ratio "
    f"{c10['area_ratio_ellipsoid']:.3f} (unit sphere {c10['area_ratio_unit_sphere']:.4f}), "
    f"edge ratio {c10['edge_ratio']:.3f}, axis angle {c10['axis_angle_min_deg']:.1f} to {c10['axis_angle_max_deg']:.1f} deg. "
    "Star: Twin Peaks.",
    fontsize=9,
)
fig.savefig(cube_png, bbox_inches="tight")
print("wrote", cube_png)

# ---- geodetic error chart ---------------------------------------------------
rows = [r for r in csv.reader(l for l in open(os.path.join(here, "..", "tests", "fixtures", "geodetic_wgs84.csv")) if not l.startswith("#"))][1:]
hs, proj_err = [], []
for r in rows:
    tl, tn, th = map(float, r[6:9])
    pl, pn, ph = map(float, r[12:15])
    R = 6.4e6 + th
    e = math.hypot(math.radians(pl - tl) * R, math.radians(((pn - tn + 180) % 360) - 180) * R * math.cos(math.radians(tl)), ph - th)
    hs.append(th)
    proj_err.append(max(e, 1e-12))
bands = rep["geodetic_roundtrip_bands"]
fig, ax = plt.subplots(figsize=(9, 5), dpi=110)
hs_a = np.array(hs)
pos = hs_a > 1e-3
ax.loglog(hs_a[pos], np.array(proj_err)[pos], ".", color="#c8553d", ms=3, alpha=0.6, label="PROJ 9.8.1 cart inverse vs mpmath (h > 1 mm)")
for b in bands:
    if b["h_min_m"] < 0:
        continue  # negative heights cannot sit on a log axis; value is in the title
    ax.hlines(b["roundtrip_max_m"], b["h_min_m"], b["h_max_m"], color="#2a6f97", lw=3)
ax.hlines([], 1, 1, color="#2a6f97", lw=3, label="stw-planet-shape round trip, worst per height band (2e5 points each)")
ax.axhline(1e-6, color="#333333", lw=0.8)
ax.text(2e-3, 1.3e-6, "target 1 um", fontsize=8)
ax.set_xlabel("ellipsoidal height (m)")
ax.set_ylabel("position error (m)")
ax.set_ylim(1e-12, 10)
ax.set_xlim(1e-3, 2e8)
neg = rep["geodetic_roundtrip_bands"][0]["roundtrip_max_m"]
ax.set_title(
    f"Geodetic conversion error. Ours: worst {rep['metrics']['planet-shape/geodetic_roundtrip_err_m']:.1e} m "
    f"(-11 km to 1e7 m; -11 km to 0: {neg:.1e} m)",
    fontsize=10,
)
ax.grid(True, which="major", color="#dddddd", lw=0.5)
ax.legend(fontsize=8, loc="upper left")
fig.tight_layout()
fig.savefig(geo_png)
print("wrote", geo_png)

# ---- independent distance check -------------------------------------------
g = pyproj.Geod(ellps="WGS84")
p = dive["point"]
for e in dive["face_edges"]:
    _, _, d = g.inv(p["lon_deg"], p["lat_deg"], e["nearest_lon_deg"], e["nearest_lat_deg"])
    print(f"edge {e['edge']} -> face {e['neighbour_face']}: geodesic {d / 1000:.2f} km (report chord-based {e['approx_arc_m'] / 1000:.2f} km)")
m = dive["face4_face2_edge_on_meridian"]
_, _, d = g.inv(p["lon_deg"], p["lat_deg"], p["lon_deg"], m["lat_deg"])
print(f"face 4/2 edge on the meridian at {m['lat_deg']:.3f} N: geodesic {d / 1000:.2f} km (report {m['meridian_arc_m'] / 1000:.2f} km)")
