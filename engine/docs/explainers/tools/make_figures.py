"""Figures for docs/explainers/massive-vegetation.md (generated, no assets).

Writes docs/explainers/img/lod-ladder.png and img/cost-vs-budget.png.
Every number is copied from the spike READMEs cited in the explainer.
Run: python3 docs/explainers/tools/make_figures.py
"""
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

OUT = Path(__file__).resolve().parents[1] / "img"
OUT.mkdir(exist_ok=True)

INK = "#191919"
INK2 = "#666666"
GRID = "#e6e6e6"
# Categorical slots 1 to 4 (validated: dataviz reference palette, light mode).
C_EXPLICIT, C_SIMPLE, C_AGG, C_FAR = "#257de0", "#f47230", "#00b894", "#f2a600"

plt.rcParams.update(
    {
        "font.family": "DejaVu Sans",
        "font.size": 9,
        "axes.edgecolor": INK2,
        "axes.labelcolor": INK,
        "xtick.color": INK2,
        "ytick.color": INK2,
        "axes.spines.top": False,
        "axes.spines.right": False,
    }
)


def lod_ladder():
    # (label, [(start m, end m, kind, level name)])
    rows = [
        (
            "Conifer forest\nspike S12 (measured)",
            [
                (0.01, 1.3, C_EXPLICIT, "G0"),
                (1.3, 21, C_SIMPLE, "G1, G2"),
                (21, 3200, C_AGG, "V: voxel volume per tree"),
                (3200, 20000, C_FAR, "F"),
            ],
        ),
        (
            "Conifer forest\nS12b (in progress)",
            [
                (0.01, 1.3, C_EXPLICIT, "G0"),
                (1.3, 21, C_SIMPLE, "G1, G2"),
                (21, 750, C_AGG, "V"),
                (750, 20000, C_FAR, "F: stand material"),
            ],
        ),
        (
            "Conifer layer spec\n(plan, not built)",
            [
                (0.01, 25, C_EXPLICIT, "needles"),
                (25, 100, C_AGG, "shoot vol."),
                (100, 1500, C_SIMPLE, "branches + spray vol."),
                (1500, 10000, C_AGG, "crown"),
                (10000, 20000, C_FAR, ""),
            ],
        ),
        (
            "Mountain meadow\nspike S13 (measured)",
            [
                (0.01, 0.04, C_EXPLICIT, ""),
                (0.04, 3.4, C_EXPLICIT, "E0 all blades"),
                (3.4, 100, C_SIMPLE, "E0 thinned"),
                (100, 10000, C_AGG, "E1: canopy-layer material"),
                (10000, 20000, C_FAR, ""),
            ],
        ),
        (
            "Shrubland\nspike S14 (measured)",
            [
                (0.01, 9.2, C_EXPLICIT, "L0 every leaf"),
                (9.2, 112, C_SIMPLE, "L1"),
                (112, 877, C_AGG, "L2 crown"),
                (877, 20000, C_FAR, "L3: stand material"),
            ],
        ),
    ]
    fig, ax = plt.subplots(figsize=(7.6, 3.8), dpi=200)
    for i, (name, segs) in enumerate(rows):
        y = len(rows) - 1 - i
        for a, b, col, lab in segs:
            ax.barh(y, b - a, left=a, height=0.62, color=col, edgecolor="white", linewidth=2)
            if lab:
                import math

                xm = math.sqrt(a * b)
                ax.text(xm, y, lab, ha="center", va="center", fontsize=7.2, color=INK)
        ax.text(0.0075, y, name, ha="right", va="center", fontsize=7.6, color=INK)
    ax.set_xscale("log")
    ax.set_xlim(0.01, 20000)
    ax.set_ylim(-0.6, len(rows) - 0.2)
    ax.set_yticks([])
    ax.spines["left"].set_visible(False)
    ticks = [0.01, 0.1, 1, 10, 100, 1000, 10000]
    ax.set_xticks(ticks)
    ax.set_xticklabels(["1 cm", "10 cm", "1 m", "10 m", "100 m", "1 km", "10 km"])
    ax.set_xlabel("distance from the camera (log scale)")
    ax.grid(axis="x", color=GRID, linewidth=0.6)
    ax.set_axisbelow(True)
    # Where things reach one pixel (1080p, 60 deg field; layer READMEs, computed).
    marks = [
        (2.8, "grass blade\n3 mm wide"),
        (23, "fir needle\n25 mm long"),
        (935, "sagebrush\n1 m"),
        (13000, "whole\n14 m fir"),
    ]
    top = len(rows) - 0.25
    for x, lab in marks:
        ax.plot([x, x], [-0.5, top], color=INK2, linewidth=0.8, linestyle=(0, (2, 2)))
        ax.text(x, top + 0.05, lab, ha="center", va="bottom", fontsize=6.8, color=INK2)
    ax.text(
        0.01,
        top + 0.05,
        "dashed: distance where the thing\nshrinks to 1 pixel",
        ha="left",
        va="bottom",
        fontsize=6.8,
        color=INK2,
    )
    from matplotlib.patches import Patch

    handles = [
        Patch(color=C_EXPLICIT, label="full geometry"),
        Patch(color=C_SIMPLE, label="pruned or simplified geometry"),
        Patch(color=C_AGG, label="aggregate (volume, crown, canopy layer)"),
        Patch(color=C_FAR, label="far-field material on the ground"),
    ]
    ax.legend(
        handles=handles,
        loc="upper center",
        bbox_to_anchor=(0.5, -0.2),
        ncol=2,
        frameon=False,
        fontsize=7,
        handlelength=1.2,
    )
    fig.subplots_adjust(left=0.2, right=0.98, top=0.86, bottom=0.3)
    fig.savefig(OUT / "lod-ladder.png")
    plt.close(fig)


def cost_vs_budget():
    fig, axes = plt.subplots(1, 3, figsize=(7.6, 3.6), dpi=200, sharey=True)
    # Forest: S12 p99 (spikes/s12-forest/README.md), S12b medians b04
    # (.claude worktree s12b-forest experiments.jsonl, approximate clocks).
    forest_d = [16000, 4000, 1000, 200, 30, 3, 0.3]
    s12 = [0.17, 139, 206, 353, 407, 144, 104]
    s12b_d = [4000, 1000, 200, 30, 3, 0.3]
    s12b = [11.3, 50.9, 103.6, 269.3, 76.9, 44.2]
    # Meadow: band geometric means; S13 and S13b p99, camera observer.
    mead_d = [4472, 775, 122, 15.8, 1.58, 0.22]
    s13 = [0.76, 3.29, 7.01, 8.13, 7.35, 3.60]
    s13b = [0.76, 1.50, 2.88, 4.83, 4.93, 2.56]
    # Shrubland: S14 p99, primary visibility only and with sun shadow rays.
    shr_d = [10000, 2000, 300, 50, 5, 0.3]
    s14p = [0.45, 1.83, 5.72, 20.07, 30.79, 11.54]
    s14s = [0.45, 7.26, 10.22, 37.15, 54.16, 21.21]
    panels = [
        ("Conifer forest", forest_d, s12, "S12 p99", s12b_d, s12b, "S12b median\n(in progress)", 1.0, "tree slice 1.0 ms"),
        ("Mountain meadow", mead_d, s13, "S13 p99", mead_d, s13b, "S13b p99 (best)", 2.0, "grass slice 2.0 ms\n(proposed)"),
        ("Shrubland", shr_d, s14p, "S14 p99, no\nshadow rays", shr_d, s14s, "S14 p99 with\nsun shadow rays", 1.0, "shrub slice 1.0 ms\n(proposed)"),
    ]
    for ax, (title, d1, y1, l1, d2, y2, l2, slice_ms, slab) in zip(axes, panels):
        ax.plot(d1, y1, color=C_EXPLICIT, linewidth=2, marker="o", markersize=4, label=l1)
        ax.plot(d2, y2, color=C_SIMPLE, linewidth=2, marker="s", markersize=4, label=l2)
        ax.axhline(10, color=INK, linewidth=1, linestyle=":")
        ax.axhline(slice_ms, color=INK2, linewidth=1, linestyle="--")
        above = title == "Mountain meadow"
        ax.text(0.12, 12 if above else 8.5, "whole frame 10 ms", fontsize=6.5, color=INK, va="bottom" if above else "top")
        ax.text(0.12, slice_ms * 0.62, slab, fontsize=6.5, color=INK2, va="top")
        ax.set_xscale("log")
        ax.set_yscale("log")
        ax.set_xlim(0.1, 30000)
        ax.set_ylim(0.1, 800)
        ax.set_xticks([1, 100, 10000])
        ax.set_xticklabels(["1 m", "100 m", "10 km"])
        ax.set_title(title, fontsize=9, color=INK)
        ax.grid(color=GRID, linewidth=0.6)
        ax.set_axisbelow(True)
        ax.legend(fontsize=6.5, frameon=False, loc="upper center", bbox_to_anchor=(0.5, -0.16), ncol=1)
    axes[0].set_ylabel("GPU ms per 1080p frame (log)")
    axes[0].set_yticks([0.1, 1, 10, 100])
    axes[0].set_yticklabels(["0.1", "1", "10", "100"])
    fig.subplots_adjust(left=0.08, right=0.99, top=0.9, bottom=0.33, wspace=0.08)
    fig.savefig(OUT / "cost-vs-budget.png")
    plt.close(fig)


if __name__ == "__main__":
    lod_ladder()
    cost_vs_budget()
