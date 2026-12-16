"""Gallery figure for Two Trees slice 1 (world-state-0005).

Run: two-trees export --out DIR, then
     /data/stw/.venv/bin/python -I layers/world-state/tools/two_trees_plot.py DIR OUT.png

Side views (x-z, metres) of the two trees as replayed from the event log,
drawn in S5's style (line width = branch diameter, foliage band on shoots
younger than the needle retention age), labelled with address and hashes.
"""

import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from matplotlib.collections import LineCollection

NEEDLE_YEARS = 10
SPRAY_M = 0.05


def draw(ax, seg, px_per_m):
    depth = seg[:, 4]
    seg = seg[np.argsort(-depth)]
    lines = np.stack([seg[:, [0, 2]], seg[:, [3, 5]]], axis=1)
    pt_per_m = px_per_m * 72.0 / ax.figure.dpi
    d = seg[:, 4]
    d = (d - d.min()) / max(1e-6, d.max() - d.min())
    wood = np.stack([0.33 + 0.12 * (1 - d), 0.22 + 0.08 * (1 - d), 0.14 + 0.05 * (1 - d), np.ones_like(d)], 1)
    ax.add_collection(LineCollection(lines, linewidths=np.maximum(2 * seg[:, 6] * pt_per_m, 0.15), colors=wood, capstyle="round"))
    fol = seg[:, 8] < NEEDLE_YEARS
    g = d[fol]
    col = np.stack([0.10 + 0.10 * (1 - g), 0.25 + 0.17 * (1 - g), 0.14 + 0.08 * (1 - g), np.full_like(g, 0.9)], 1)
    w = np.clip(0.5 * np.linalg.norm(seg[fol, 3:6] - seg[fol, 0:3], axis=1), 0.015, SPRAY_M)
    ax.add_collection(LineCollection(lines[fol], linewidths=np.maximum(w * pt_per_m, 0.3), colors=col, capstyle="round"))


def main():
    src, out = Path(sys.argv[1]), Path(sys.argv[2])
    labels = json.loads((src / "labels.json").read_text())
    segs = [np.fromfile(src / f"seg-{l['name']}.bin", dtype="<f4").reshape(-1, 9) for l in labels]
    top = max(s[:, [2, 5]].max() for s in segs) * 1.05
    half = max(np.abs(s[:, [0, 3]]).max() for s in segs) * 1.1
    fig_h_in, dpi = 8.0, 110
    fig, axes = plt.subplots(1, len(segs), figsize=(5.6 * len(segs), fig_h_in), dpi=dpi)
    for ax, s, l in zip(axes, segs, labels):
        ax.set_xlim(-half, half)
        ax.set_ylim(0, top)
        ax.set_aspect("equal")
        ax.set_facecolor("#eef1f4")
        fig.canvas.draw()
        bb = ax.get_window_extent()
        draw(ax, s, bb.width / (2 * half))
        ax.set_xlabel("m (east)")
        ax.set_ylabel("m")
        nb = f", {l['neighbors']} captured neighbours" if l["neighbors"] else ", open grown"
        ax.set_title(
            f"{l['name']}: {l['years']} y{nb}\n"
            f"height {l['height_mm'] / 1000:.2f} m, crown r {l['crown_radius_mm'] / 1000:.2f} m, {l['segments']:,} segments\n"
            f"object {l['object']}\nanchor {l['anchor']}, ground {l['elev_mm'] / 1000:.1f} m\n"
            f"event {l['event'][:35]}...\nstate {l['state_hash'][:35]}\n      {l['state_hash'][35:]}",
            fontsize=8,
            family="monospace",
            loc="left",
        )
    fig.suptitle("Two Trees slice 1: two firs rebuilt from a 2-event log (trees-conifer/growth@1), identical on 1 and all threads", fontsize=10)
    fig.tight_layout()
    fig.savefig(out, dpi=dpi)
    print(out, out.stat().st_size, "B")


if __name__ == "__main__":
    main()
