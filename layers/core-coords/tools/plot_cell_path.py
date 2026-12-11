#!/usr/bin/env python3
"""Chart for core-coords-0004 (GPU-driven camera-cell path).

Reads out/coords-cell-path/{lc_sweep.json, frames.jsonl, debug_frame_*.json}
(written by `cargo run --release -p stw-core-coords --example coords-cell-path`
with --lc-sweep, the default flight, and --dump-at 2500) and writes one PNG:
(a) worst error vs camera height for each camera-cell level Lc,
(b) per-frame worst error and face-edge seam along the 447 m/s flight,
(c) the clusters the GPU selected in one frame, coloured by cube face, with the
    face anchors.

Usage: python3 layers/core-coords/tools/plot_cell_path.py [OUT.png]
"""
import glob
import json
import math
import sys
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.collections import PolyCollection

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / "out/coords-cell-path"
dest = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "gallery/2026-12-10/330-camera-cell-path.png"

sweep = json.loads((OUT / "lc_sweep.json").read_text())
frames = [json.loads(l) for l in (OUT / "frames.jsonl").read_text().splitlines()]
dbg = json.loads(Path(sorted(glob.glob(str(OUT / "debug_frame_*.json")))[0]).read_text())

fig = plt.figure(figsize=(15, 5.2), dpi=100)
ax1 = fig.add_subplot(1, 3, 1)
lcs = sorted({r["lc"] for r in sweep["rows"]})
heights = sorted({r["height_m"] for r in sweep["rows"]})
cmap = plt.get_cmap("viridis")
for k, lc in enumerate(lcs):
    ys = [max(r["max_px"] for r in sweep["rows"] if r["lc"] == lc and r["height_m"] == h) for h in heights]
    ax1.plot(heights, ys, "o-", color=cmap(k / max(1, len(lcs) - 1)), label=f"Lc = {lc}")
ax1.axhline(0.01, color="red", ls="--", lw=1)
ax1.text(heights[-1], 0.012, "target 0.01 px", color="red", ha="right", fontsize=8)
ax1.set_xscale("log")
ax1.set_yscale("log")
ax1.set_xlabel("camera height above the surface (m)")
ax1.set_ylabel("worst vertex error (px, 1920x1080)")
ax1.set_title("(a) camera cell level Lc: worst of valley,\nface edge and cube corner", fontsize=10)
ax1.legend(fontsize=8)
ax1.grid(alpha=0.3, which="both")

ax2 = fig.add_subplot(1, 3, 2)
t = [f["t_s"] for f in frames]
ax2.plot(t, [f["max_px"] for f in frames], lw=0.8, label="worst vertex vs f64 truth")
seam_t = [f["t_s"] for f in frames if f["seam_pairs_face"] > 0]
seam_v = [f["seam_face_px"] for f in frames if f["seam_pairs_face"] > 0]
ax2.plot(seam_t, seam_v, lw=0.8, label="same vertex from two faces' anchors")
ax2.axvline(30.0, color="gray", ls=":", lw=1)
ax2.text(30.3, 0.0011, "face 4 / face 2\nedge crossed", fontsize=8, color="gray")
ax2.set_ylim(0, 0.0013)
ax2.set_xlabel("flight time (s), 447 m/s at 100 m, Lc = 30")
ax2.set_ylabel("px")
ax2.set_title(f"(b) GPU-driven coords-lateral-447: {len(frames)} frames,\n"
              f"worst {max(f['max_px'] for f in frames):.1e} px, seam {max(seam_v):.1e} px", fontsize=10)
ax2.legend(fontsize=8, loc="lower left")
ax2.grid(alpha=0.3)

ax3 = fig.add_subplot(1, 3, 3)
lat0, lon0 = dbg["camera_latlon"]
k_lat = 111_132.0
k_lon = 111_320.0 * math.cos(math.radians(lat0))


def xy(ll):
    return ((ll[1] - lon0) * k_lon / 1000.0, (ll[0] - lat0) * k_lat / 1000.0)


colors = {4: (0.20, 0.45, 0.80), 2: (0.90, 0.50, 0.10)}
polys, fc = [], []
lvmin = min(c["level"] for c in dbg["clusters"])
lvmax = max(c["level"] for c in dbg["clusters"])
for c in dbg["clusters"]:
    polys.append([xy(p) for p in c["corners"]])
    base = colors.get(c["face"], (0.5, 0.5, 0.5))
    a = 0.25 + 0.75 * (c["level"] - lvmin) / max(1, lvmax - lvmin)
    fc.append((*base, a))
ax3.add_collection(PolyCollection(polys, facecolors=fc, edgecolors=(0, 0, 0, 0.25), linewidths=0.15))
for a in dbg["anchors"]:
    if not a["valid"]:
        continue
    x, y = xy(a["latlon"])
    if abs(x) < 6 and -1 < y < 10:
        ax3.plot(x, y, "k^" if a["face"] != 4 else "r*", ms=9)
        ax3.annotate(f"face {a['face']} anchor\n|in_cell| {a['in_cell_m']:.0f} m", (x, y),
                     xytext=(8, -18 if a["face"] == 4 else 6), textcoords="offset points", fontsize=8)
ax3.set_xlim(-6, 6)
ax3.set_ylim(-1, 10)
ax3.set_aspect("equal")
ax3.set_xlabel("east (km from camera)")
ax3.set_ylabel("north (km)")
ax3.set_title(f"(c) GPU-selected clusters, t = {dbg['frame'] / 100:.0f} s: {len(dbg['clusters'])} clusters,\n"
              f"levels {lvmin} to {lvmax} (darker = finer); blue face 4, orange face 2\n"
              "(the colour boundary is the cube edge; camera at 0, 0, looking north)", fontsize=9)
fig.tight_layout()
dest.parent.mkdir(parents=True, exist_ok=True)
fig.savefig(dest, dpi=100)
print("wrote", dest, dest.stat().st_size, "bytes")
