"""Gallery charts for procgen-core-0009 (normal kink across cube edges).

Reads out/procgen-core/ (written by the examples `seam_kink_options -- render`
and `consistency_report`) and writes to gallery/2026-12-10/:

  250-procgen-seam-hillshade-before-after.jpg  shaded terrain across a cube edge, 2D face noise vs 3D noise
  251-procgen-seam-kink-histogram.png          kink per edge point for every option
  252-procgen-consistency-2d-vs-3d.png         S7 height bias per level, 2D vs 3D

Run: python3 layers/procgen-core/tools/plot_seam_kink.py
"""
import pathlib
import re

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

ROOT = pathlib.Path(__file__).resolve().parents[3]
OUT = ROOT / "out" / "procgen-core"
GAL = ROOT / "gallery" / "2026-12-10"
GAL.mkdir(parents=True, exist_ok=True)
PX = 512

# 250: hillshade across the face 4 west edge, 40 km from a cube corner.
fig, axs = plt.subplots(1, 2, figsize=(12, 6.4), dpi=100)
for ax, (name, title) in zip(
    axs,
    [
        ("0-face2d", "before: 2D face-lattice noise (0007)\nnormal kink up to 43 deg along the edge"),
        ("1-ecef3d", "after: 3D planet-fixed noise (0009)\nkink 0 (max 1.9e-6 deg)"),
    ],
):
    img = np.fromfile(OUT / f"edge_{name}.f32", dtype="<f4").reshape(PX, PX)
    ax.imshow(img, cmap="gray", vmin=0, vmax=1, extent=[-12, 12, -12, 12])
    ax.plot([0, 0], [-12, -10.5], color="#d33", lw=2)
    ax.plot([0, 0], [10.5, 12], color="#d33", lw=2)
    ax.set_title(title, fontsize=11)
    ax.set_xlabel("km across the cube edge (left: face 2, right: face 4)")
    ax.set_ylabel("km along the edge (centre about 40 km from a cube corner)")
fig.suptitle(
    "True geometry (tangent-plane view). Same terrain recipe: 11 plain octaves, 8.6 km to 8 m, 600 m halving. "
    "Red ticks mark the cube edge.",
    fontsize=10,
)
fig.tight_layout()
fig.savefig(GAL / "250-procgen-seam-hillshade-before-after.jpg", dpi=100, pil_kwargs={"quality": 85})
plt.close(fig)

# 251: kink histogram.
fig, ax = plt.subplots(figsize=(9, 4.8), dpi=100)
bins = np.logspace(-7, 2.2, 60)
for name, label, color in [
    ("0-face2d", "0: 2D face noise (baseline)", "#c0392b"),
    ("3-warp", "2/3: blend or shear-aware warp (all identical at the edge)", "#e69f00"),
    ("1-ecef3d", "1: 3D planet-fixed noise", "#0072b2"),
]:
    k = np.loadtxt(OUT / f"kink_{name}.txt")
    k = np.maximum(k, 1.1e-7)
    ax.hist(k, bins=bins, histtype="step", lw=2, color=color,
            label=f"{label}: median {np.median(np.loadtxt(OUT / f'kink_{name}.txt')):.2g}, max {k.max():.3g} deg")
ax.axvline(1.0, color="k", ls="--", lw=1)
ax.text(1.1, ax.get_ylim()[1] * 0.5, "target 1 deg", fontsize=9)
ax.set_xscale("log")
ax.set_xlabel("normal kink across the cube edge (deg); values below 1e-7 drawn at 1e-7")
ax.set_ylabel("edge points (of 24,000)")
ax.set_title("procgen-core-0009: normal kink at 24,000 random points on the 12 cube edges")
ax.legend(fontsize=8, loc="upper center")
fig.tight_layout()
fig.savefig(GAL / "251-procgen-seam-kink-histogram.png", dpi=100)
plt.close(fig)

# 252: consistency bias per level.
rows = []
for line in (OUT / "consistency_report.txt").read_text().splitlines():
    m = re.match(r"\s*(\d+) \|\s*([\d.]+) \|\s*([+-][\d.]+) \|\s*([+-][\d.]+) \| \(([\d.]+), ([\d.]+)\)", line)
    if m:
        rows.append([float(x) for x in m.groups()])
r = np.array(rows)
fig, ax = plt.subplots(figsize=(8, 4.2), dpi=100)
ax.errorbar(r[:, 0], r[:, 2], yerr=2 * r[:, 4], fmt="o-", color="#c0392b", label="2D face noise (lattice aligned with the mesh)")
ax.errorbar(r[:, 0], r[:, 3], yerr=2 * r[:, 5], fmt="s-", color="#0072b2", label="3D planet-fixed noise")
ax.axhline(0, color="k", lw=0.6)
for g in (1, -1):
    ax.axhline(g, color="k", ls="--", lw=0.8)
ax.set_ylim(-1.1, 0.4)
ax.set_xlabel("parent node level")
ax.set_ylabel("children minus parent mean height\n(% of parent cell; error bars 2 s.e.)")
ax.set_title("S7 consistency metric on cube-sphere nodes, 2,000 nodes per level (gate +-1%)")
ax.legend(fontsize=8, loc="lower right")
fig.tight_layout()
fig.savefig(GAL / "252-procgen-consistency-2d-vs-3d.png", dpi=100)
plt.close(fig)
for f in sorted(GAL.glob("25[0-2]-*")):
    print(f.name, f.stat().st_size)
