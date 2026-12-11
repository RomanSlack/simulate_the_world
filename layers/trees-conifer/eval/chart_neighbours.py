"""Captured-neighbour chart (trees-conifer-0010): python chart_neighbours.py <out.png> <nbprofile dir>

Left: centre-tree segments error vs the 5x5 grow-stand for the growth@3 cone (918 mm per
voxel, farthest-node radius) and the k09 candidate, per stand address (numbers from
experiments.jsonl k01, k09). Right: neighbour foliage by height decile in the grow-stands
at 80 years (ring 1, `conifer-eval nbprofile`) against the uniform cone from 0.1 h.
"""

import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

# (spacing m, address): (cone918, k09) segments error %, from experiments.jsonl k01/k09.
ERR = {
    (2.5, 7): (6.4, 20.1), (2.5, 11): (13.1, 3.8), (2.5, 13): (6.2, 31.0), (2.5, 17): (21.0, 12.5),
    (3.0, 7): (-19.8, 1.1),
    (3.5, 7): (-34.6, -14.3), (3.5, 11): (-33.6, -0.5), (3.5, 13): (-42.3, -16.0), (3.5, 17): (-34.0, -10.5),
}


def main():
    out, d = sys.argv[1], Path(sys.argv[2])
    fig, ax = plt.subplots(1, 2, figsize=(11, 4.4))
    a = ax[0]
    a.axhspan(-10, 10, color="0.92", zorder=0)
    a.axhline(0, color="0.5", lw=0.8)
    for k, (lab, col, off) in enumerate([("growth@3 cone (918/voxel, farthest node)", "#b5523b", -0.04), ("k09 candidate (mass from outline area, open-grown radius curve, receding base, 1.2x spread)", "#2f6f8f", 0.04)]):
        xs = [s + off for (s, _) in ERR]
        ys = [v[k] for v in ERR.values()]
        a.scatter(xs, ys, color=col, s=22, label=lab, zorder=3)
        for s in (2.5, 3.0, 3.5):
            m = np.mean([v[k] for (sp, _), v in ERR.items() if sp == s])
            a.plot([s + off - 0.06, s + off + 0.06], [m, m], color=col, lw=2.5, zorder=4)
    a.set_xticks([2.5, 3.0, 3.5])
    a.set_xlabel("stand spacing, m (dots: stand addresses; bars: mean)")
    a.set_ylabel("centre tree segments vs grow-stand, %")
    a.set_title("Captured neighbours, 80 years (grey: +-10%)", fontsize=10)
    a.legend(fontsize=7, loc="upper right")
    a.set_ylim(-48, 45)
    b = ax[1]
    z = np.linspace(0, 1, 100001)
    r = np.where(z >= 0.1, 1 - (z - 0.1) / 0.9, 0) ** 2
    cone = np.array([r[(z >= i / 10) & (z < (i + 1) / 10)].sum() for i in range(10)])
    yc = (np.arange(10) + 0.5) / 10
    b.plot(cone / cone.sum(), yc, color="#b5523b", lw=2, label="uniform cone from 0.1 h")
    for s, col in ((2500, "#2f6f8f"), (3500, "#7aa95c")):
        rows = [json.loads(x) for x in open(d / f"nbprofile-{s}.jsonl")]
        g = [x for x in rows if x["year"] == 80 and x["ring"] == 1]
        v = np.sum([x["vert_dec"] for x in g], 0)
        b.plot(v / v.sum(), yc, color=col, lw=2, label=f"grow-stand {s / 1000} m, ring 1, 80 yr")
    b.set_xlabel("share of neighbour foliage")
    b.set_ylabel("height / tree height")
    b.set_title("Where neighbour foliage sits", fontsize=10)
    b.legend(fontsize=8)
    fig.tight_layout()
    fig.savefig(out, dpi=110)
    print("wrote", out)


if __name__ == "__main__":
    main()
