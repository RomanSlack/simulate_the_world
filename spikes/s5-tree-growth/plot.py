"""S5 figures. Run with /data/stw/.venv/bin/python plot.py [tag ...]

Reads out/seg-*.bin (written by `s5 grow` / `s5 bench`) and out/results.json.
Orthographic side view (x-z), line width = branch diameter in data units, foliage
(shoots younger than the needle retention age) drawn as a dark green band about as
wide as a fir spray (6 cm), wood in brown.
"""

import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from matplotlib.collections import LineCollection

HERE = Path(__file__).parent
OUT = HERE / "out"
NEEDLE_YEARS = 10
SPRAY_M = 0.05


def load(tag):
    a = np.fromfile(OUT / f"seg-{tag}.bin", dtype="<f4").reshape(-1, 9)
    return a


def draw(ax, seg, view="xz", px_per_m=None, foliage=True):
    i, j = (0, 2) if view == "xz" else (1, 2)
    # depth order: far (+y) first so near branches overdraw
    depth = seg[:, 4] if view == "xz" else seg[:, 3]
    seg = seg[np.argsort(-depth)]
    lines = np.stack([seg[:, [i, j]], seg[:, [3 + i, 3 + j]]], axis=1)
    fig = ax.figure
    if px_per_m is None:
        bb = ax.get_window_extent()
        x0, x1 = ax.get_xlim()
        px_per_m = bb.width / (x1 - x0)
    pt_per_m = px_per_m * 72.0 / fig.dpi
    r = seg[:, 6]
    age = seg[:, 8]
    fol = age < NEEDLE_YEARS
    # shade by depth for a little volume
    d = seg[:, 4] if view == "xz" else seg[:, 3]
    d = (d - d.min()) / max(1e-6, d.max() - d.min())
    wood_col = np.stack([0.33 + 0.12 * (1 - d), 0.22 + 0.08 * (1 - d), 0.14 + 0.05 * (1 - d), np.ones_like(d)], 1)
    ax.add_collection(LineCollection(lines, linewidths=np.maximum(2 * r * pt_per_m, 0.15), colors=wood_col, capstyle="round"))
    if foliage and fol.any():
        g = d[fol]
        col = np.stack([0.10 + 0.10 * (1 - g), 0.25 + 0.17 * (1 - g), 0.14 + 0.08 * (1 - g), np.full_like(g, 0.9)], 1)
        seglen = np.linalg.norm(seg[fol, 3:6] - seg[fol, 0:3], axis=1)
        # spray width: about 5 cm on vigorous shoots, narrower on short ones (shorter needles)
        w = np.clip(0.5 * seglen, 0.015, SPRAY_M)
        ax.add_collection(LineCollection(lines[fol], linewidths=np.maximum(w * pt_per_m, 0.3), colors=col, capstyle="round"))


def frame(ax, seg, pad=0.15):
    xs = np.concatenate([seg[:, 0], seg[:, 3]])
    zs = np.concatenate([seg[:, 2], seg[:, 5]])
    h = max(zs.max(), 0.05)
    cx = 0.5 * (xs.min() + xs.max())
    half = max(0.5 * (xs.max() - xs.min()), 0.35 * h) * (1 + pad)
    ax.set_xlim(cx - half, cx + half)
    ax.set_ylim(-0.03 * h, h * (1 + pad * 0.5))
    ax.set_aspect("equal")


def ages_figure(tags_ages, name):
    fig, axes = plt.subplots(1, len(tags_ages), figsize=(4.2 * len(tags_ages), 7), dpi=110)
    segs = [load(t) for t, _ in tags_ages]
    for ax, seg in zip(axes, segs):
        frame(ax, seg)
    axes[0].set_ylabel("height (m)")
    fig.suptitle(
        "S5: one subalpine fir grown year by year (open grown, orthographic side view; each panel at its own scale)",
        fontsize=11,
    )
    fig.tight_layout()
    for ax, seg, (tag, age) in zip(axes, segs, tags_ages):
        ax.set_facecolor("#eef2f5")
        ax.axhline(0, color="#8a7a63", lw=1.5)
        draw(ax, seg)
        h = max(seg[:, 5].max(), seg[:, 2].max())
        ax.set_title(f"age {age} y: {h:.2f} m tall, {len(seg):,} segments", fontsize=10)
        ax.set_xlabel("m")
        ax.tick_params(labelsize=8)
    fig.savefig(OUT / name)
    print("wrote", OUT / name)


def stand_figure(tag, name, title):
    seg = load(tag)
    fig, axes = plt.subplots(1, 2, figsize=(13, 6.5), dpi=110, gridspec_kw={"width_ratios": [1.6, 1]})
    ax = axes[0]
    frame(ax, seg, pad=0.05)
    ax.set_facecolor("#eef2f5")
    ax.axhline(0, color="#8a7a63", lw=1.5)
    draw(ax, seg)
    ax.set_title("side view (x-z)", fontsize=10)
    ax.set_xlabel("m")
    ax.set_ylabel("height (m)")
    ax = axes[1]
    xs = np.concatenate([seg[:, 0], seg[:, 3]])
    ys = np.concatenate([seg[:, 1], seg[:, 4]])
    half = 0.55 * max(xs.max() - xs.min(), ys.max() - ys.min())
    ax.set_xlim(-half, half)
    ax.set_ylim(-half, half)
    ax.set_aspect("equal")
    ax.set_facecolor("#eef2f5")
    # top view: draw low to high so the top of the canopy is visible
    top = seg[np.argsort(seg[:, 5])]
    lines = np.stack([top[:, [0, 1]], top[:, [3, 4]]], axis=1)
    bb = ax.get_window_extent()
    pt_per_m = bb.width / (2 * half) * 72.0 / fig.dpi
    z = top[:, 5] / top[:, 5].max()
    fol = top[:, 8] < NEEDLE_YEARS
    col = np.stack([0.08 + 0.2 * z, 0.18 + 0.35 * z, 0.10 + 0.15 * z, np.full_like(z, 0.9)], 1)
    ax.add_collection(LineCollection(lines[fol], linewidths=max(SPRAY_M * pt_per_m, 0.3), colors=col[fol]))
    ax.set_title("top view (x-y), lighter = higher", fontsize=10)
    ax.set_xlabel("m")
    fig.suptitle(title, fontsize=11)
    fig.tight_layout()
    fig.savefig(OUT / name)
    print("wrote", OUT / name)


def cost_figure(name):
    r = json.loads((OUT / "results.json").read_text())
    py = r["per_year"]
    fig, axes = plt.subplots(1, 2, figsize=(12, 4.6), dpi=110)
    ax = axes[0]
    styles = {
        "single_t1": ("1 tree, 1 thread", "#1f77b4", "-"),
        "single_tmax": (f"1 tree, {py['single_tmax']['threads']} threads", "#1f77b4", "--"),
        "stand5_t1": ("5x5 stand, 1 thread", "#d62728", "-"),
        "stand5_tmax": (f"5x5 stand, {py['stand5_tmax']['threads']} threads", "#d62728", "--"),
    }
    for k, (lab, c, ls) in styles.items():
        if k not in py:
            continue
        ms = np.array(py[k]["ms"])
        ax.plot(np.arange(1, len(ms) + 1), np.cumsum(ms) / 1000, color=c, ls=ls, label=lab)
    ax.set_yscale("log")
    ax.set_xlabel("age (years)")
    ax.set_ylabel("cumulative wall time to grow to this age (s)")
    ax.set_title("cost to grow from seed", fontsize=10)
    ax.grid(alpha=0.3, which="both")
    ax.legend(fontsize=8)
    ax = axes[1]
    for k, (lab, c, ls) in styles.items():
        if k not in py or not k.endswith("t1"):
            continue
        n = np.array(py[k]["nodes"]) / py[k]["trees"]
        ax.plot(np.arange(1, len(n) + 1), n, color=c, ls=ls, label=lab.replace(", 1 thread", "") + " (per tree)")
    ax.set_yscale("log")
    ax.set_xlabel("age (years)")
    ax.set_ylabel("branch segments per tree")
    ax.set_title("grown structure size", fontsize=10)
    ax.grid(alpha=0.3, which="both")
    ax.legend(fontsize=8)
    fig.suptitle(f"S5 cost vs age (load average at start {r['loadavg_start'].split()[0]}, 16 logical cores)", fontsize=11)
    fig.tight_layout()
    fig.savefig(OUT / name)
    print("wrote", OUT / name)


if __name__ == "__main__":
    what = sys.argv[1] if len(sys.argv) > 1 else "all"
    if what in ("ages", "all"):
        ages_figure([("n1-y10", 10), ("n1-y40", 40), ("n1-y80", 80)], "120-s5-tree-ages.png")
    if what in ("stand", "all"):
        stand_figure("n5-y80", "120-s5-stand-5x5.png", "S5: 5x5 stand of subalpine fir at 80 years, 2.5 m spacing, shared light grid")
    if what in ("cost", "all"):
        cost_figure("120-s5-cost-vs-age.png")
