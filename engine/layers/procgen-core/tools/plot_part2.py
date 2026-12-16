"""Gallery charts for procgen-core 0007 and 0008 (2026-12-10, part 2).

Reads out/procgen-core/ (written by the examples `crease_report` (run with
tags `before` on the old lattice and `after`), `seam_report` and
`placement_report`) and writes PNGs to gallery/2026-12-10/:

  170-procgen-crease-before-after.png   hillshade + crease profile, old vs dual lattice
  171-procgen-seam-continuity.png       noise unfolded across a face edge and a cube corner
  172-procgen-placement-seam-lod.png    placement across a face edge and across LODs

Run: /data/stw/.venv/bin/python layers/procgen-core/tools/plot_part2.py [170 171 172]
"""
import json
import pathlib
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

ROOT = pathlib.Path(__file__).resolve().parents[3]
OUT = ROOT / "out" / "procgen-core"
GAL = ROOT / "gallery" / "2026-12-10"
GAL.mkdir(parents=True, exist_ok=True)
WHICH = set(sys.argv[1:]) or {"170", "171", "172"}


def hillshade(h, spacing=4.0):
    gy, gx = np.gradient(h, spacing)
    az, alt = np.radians(315), np.radians(40)
    slope = np.arctan(np.hypot(gx, gy))
    aspect = np.arctan2(-gx, gy)
    return np.clip(np.sin(alt) * np.cos(slope) + np.cos(alt) * np.sin(slope) * np.cos(az - aspect), 0, 1)


if "170" in WHICH:
    fig = plt.figure(figsize=(10, 7.4), dpi=100)
    gs = fig.add_gridspec(2, 2, height_ratios=[1.35, 1])
    for col, (tag, title) in enumerate(
        [("before", "before: origin-aligned lattice"), ("after", "after: dual (half-offset) lattice")]
    ):
        ax = fig.add_subplot(gs[0, col])
        h = np.fromfile(OUT / f"hf_{tag}.f32", dtype="<f4").reshape(512, 512)
        ax.imshow(hillshade(h), cmap="gray", origin="lower")
        ax.set_title(title, fontsize=10)
        ax.set_xticks([])
        ax.set_yticks([])
    ax = fig.add_subplot(gs[1, :])
    for tag, color in [("before", "#c0392b"), ("after", "#2471a3")]:
        d = json.loads((OUT / f"crease_{tag}.json").read_text())
        k = [r["k"] for r in d["rows"]]
        m = [0.5 * (r["i"] + r["j"]) for r in d["rows"]]
        ax.plot(k, m, "o-", color=color, label=f"{tag}: max |mean| = {d['metric']:.2f}")
    ax.axhline(0, color="#777", lw=0.8)
    ax.set_xlabel("position x = odd * 2^k finest units (k)")
    ax.set_ylabel("mean curvature / rms")
    ax.set_title(
        "Mean second difference of the height on lines x = odd * 2^k (negative = ridge line)", fontsize=9
    )
    ax.legend(fontsize=8)
    fig.suptitle(
        "procgen-core-0007: 11 ridged octaves (8.6 km to 8 m), same 2 km patch of face 4 (the lattice hash changed too)",
        fontsize=10,
    )
    fig.tight_layout()
    fig.savefig(GAL / "170-procgen-crease-before-after.png")
    plt.close(fig)
    print("wrote 170")

if "171" in WHICH:
    fig, axs = plt.subplots(1, 2, figsize=(10, 5.2), dpi=100)
    for ax, (tag, title) in zip(
        axs,
        [("before", "before: each face its own lattice"), ("after", "after: shared dual lattice, 3-point corner cell")],
    ):
        v = np.fromfile(OUT / f"seam_{tag}.f32", dtype="<f4").reshape(512, 512)
        m = np.ma.masked_invalid(v)
        ax.imshow(m, cmap="terrain", origin="lower", vmin=-1.1, vmax=1.1, extent=[-1, 1, -1, 1])
        ax.contour(np.linspace(-1, 1, 512), np.linspace(-1, 1, 512), m, levels=np.linspace(-1.2, 1.2, 25),
                   colors="k", linewidths=0.4)
        ax.axvline(0, color="#c00", lw=0.6, ls=":")
        ax.axhline(0, color="#c00", lw=0.6, ls=":")
        ax.text(0.5, 0.5, "face 4", ha="center", fontsize=9)
        ax.text(-0.5, 0.5, "west neighbour", ha="center", fontsize=9)
        ax.text(0.5, -0.5, "south neighbour", ha="center", fontsize=9)
        ax.text(-0.5, -0.5, "(no face:\ncube corner)", ha="center", fontsize=9, color="#555")
        ax.set_title(title, fontsize=10)
        ax.set_xticks([])
        ax.set_yticks([])
    fig.suptitle(
        "procgen-core-0007: 9 noise octaves unfolded around a cube corner (2,300 km square); dotted = face edges",
        fontsize=10,
    )
    fig.tight_layout()
    fig.savefig(GAL / "171-procgen-seam-continuity.png")
    plt.close(fig)
    print("wrote 171")

if "172" in WHICH:
    d = json.loads((OUT / "placement.json").read_text())
    fig = plt.figure(figsize=(10, 8.6), dpi=100)
    gs = fig.add_gridspec(2, 1, height_ratios=[1, 2.6])
    ax = fig.add_subplot(gs[0])
    a = np.array(d["from_face4"])
    b = np.array(d["from_face2"])
    horizontal = d["seam_dir"] in ("N", "S")
    far = 1 if d["seam_dir"] in ("E", "N") else 0
    m_per_unit = 2.06e-3  # finest unit near this edge, about 2.1 mm

    def xy(p):
        across = (p[:, 1] if horizontal else p[:, 0]) - 2**32 * far
        along = p[:, 0] if horizontal else p[:, 1]
        return (along - along.min()) * m_per_unit, across * m_per_unit

    for pts, mk, label in [(a, "o", "gathered from face 4's cells"), (b, "+", "gathered from face 2's cells")]:
        x, y = xy(pts)
        for f, col in [(4, "#2471a3"), (2, "#c0392b")]:
            m = pts[:, 2] == f
            kw = dict(facecolors="none", edgecolors=col) if mk == "o" else dict(color=col)
            ax.scatter(x[m], y[m], s=34 if mk == "o" else 22, marker=mk, linewidths=0.8,
                       label=f"{label}, placed on face {f}", **kw)
    ax.axhline(0, color="k", lw=0.8, ls=":")
    ax.set_xlabel("metres along the edge")
    ax.set_ylabel("metres across\n(face 2 unfolded)")
    ax.set_aspect("equal")
    ax.set_title(f"Across the face 4 / face 2 edge: the same {len(a)} objects from either side ({len(b)} from face 2)", fontsize=9)
    ax.legend(fontsize=7, loc="upper left", bbox_to_anchor=(1.01, 1.0))
    ax = fig.add_subplot(gs[1])
    p = np.array(d["lod"], dtype=float)
    s = d["lod_size"] * m_per_unit
    cols = ["#1b2631", "#2e86c1", "#aed6f1"]
    labels = ["shown from keep 1/16 (coarsest view)", "added at keep 1/4", "added at keep 1 (full detail)"]
    for t in (2, 1, 0):
        m = p[:, 2] == t
        ax.scatter(p[m, 0] * m_per_unit, p[m, 1] * m_per_unit, s=4 + 7 * (2 - t), color=cols[t],
                   label=f"{labels[t]}: {m.sum()}")
    ax.set_xlim(0, s)
    ax.set_ylim(0, s)
    ax.set_aspect("equal")
    ax.set_xlabel("metres (density rises from left to right)")
    ax.set_title("Across LODs: coarser views keep the lowest hash ranks; zooming in only adds objects, none move", fontsize=9)
    ax.legend(fontsize=7, loc="upper left", bbox_to_anchor=(1.01, 1.0))
    fig.suptitle("procgen-core-0008: every object is a pure function of its ObjectKey (cell at a fixed level, candidate index)", fontsize=10)
    fig.tight_layout()
    fig.savefig(GAL / "172-procgen-placement-seam-lod.png")
    plt.close(fig)
    print("wrote 172")
