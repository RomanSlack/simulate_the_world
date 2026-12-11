"""Chart for the coords-depth-pairs bench scene.

Reads out/coords-depth-pairs/pairs.jsonl and writes a heatmap: camera
distance (rows) x relative separation (columns), coloured by the fraction of
pixels where the farther surface won (worst of the two draw orders).

Usage: python plot_depth_pairs.py <pairs.jsonl> <out.png>
"""

import json
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

rows = [json.loads(l) for l in open(sys.argv[1])]
dists = sorted({r["dist_m"] for r in rows}, reverse=True)
seps = sorted({r["rel_sep"] for r in rows}, reverse=True)
grid = np.zeros((len(dists), len(seps)))
for r in rows:
    i, j = dists.index(r["dist_m"]), seps.index(r["rel_sep"])
    grid[i, j] = max(r["far_wins_frac_near_first"], r["far_wins_frac_far_first"]) + (1.0 if r["uncovered_px"] else 0.0)

fig, ax = plt.subplots(figsize=(8, 6.5), dpi=110)
im = ax.imshow(grid, cmap="Reds", vmin=0, vmax=1, aspect="auto")
for i in range(len(dists)):
    for j in range(len(seps)):
        v = grid[i, j]
        ax.text(j, i, "ok" if v == 0 else f"{v:.0%}", ha="center", va="center", fontsize=7, color="#1b4332" if v == 0 else "black")
ax.set_xticks(range(len(seps)), [f"{s:.0e}" for s in seps], fontsize=8)
ax.set_yticks(range(len(dists)), [f"1e{int(round(np.log10(d))):+d} m" for d in dists], fontsize=8)
ax.axvline(seps.index(1e-5) + 0.5, color="#2a6f97", lw=1.5)
ax.set_xlabel("separation of the two surfaces / camera distance")
ax.set_ylabel("camera distance (near plane = 5% of it, clamped 1e-7 to 50 m)")
ax.set_title("coords-depth-pairs: pixels where the farther surface wins\n(reversed-Z, Depth32Float, Greater, infinite far; worst of both draw orders; blue line: target, resolve 1e-5)", fontsize=10)
fig.colorbar(im, ax=ax, shrink=0.8, label="fraction of pixels")
fig.tight_layout()
fig.savefig(sys.argv[2])
print("wrote", sys.argv[2])
