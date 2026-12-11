"""Gallery chart for trees-conifer-0014: python chart_bullet.py <summaries dir> <out.png>

<summaries dir> holds the climb_summary.py lines of the climb (out/tc0014/<tag>.json).
Left: crown shape (radius / own maximum) by relative crown height: Ferrarese et al. 2015's
AF beta profile, the median of the 6 whole clean AF crown photos (numbers only, no photo
pixels), growth@4, growth@5 and the bullet frontier run c03 (16-tree climb set, 3D 95th
percentile radius). Right: every climb-set run, shape score against held-out realism;
the gate is growth@4's held-out score minus the 4-tree noise.
"""

import glob
import json
import math
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

d = sys.argv[1]
S = {}
for f in glob.glob(f"{d}/*.json"):
    if ".score." in f:
        continue
    x = json.load(open(f))
    S[x["tag"]] = x

a, b, c = 1.1250, 1.6973, 0.0718
B = math.gamma(a) * math.gamma(b) / math.gamma(a + b)
zz = np.linspace(0.005, 0.995, 200)
beta = c * zz ** (a - 1) * (1 - zz) ** (b - 1) / B
zd = (np.arange(10) + 0.5) / 10
photos = np.array([0.926, 0.91, 0.96, 0.926, 0.841, 0.634, 0.657, 0.4, 0.297, 0.159])  # crown_evidence.py, refstats-tc0012

fig, (p, q) = plt.subplots(1, 2, figsize=(12, 5.4))
p.plot(beta / beta.max(), zz, "-", color="#333333", lw=2, label="Ferrarese et al. 2015, AF beta (lidar, 27 trees)")
p.plot(photos / photos.max(), zd, "s-", color="#2a7f62", label="6 whole clean AF crown photos, median")
for tag, col, lab in [("u00-g4-base", "#c8553d", "growth@4"), ("fc-g5", "#1f5fa8", "growth@5"), ("c03-t2k-r22", "#8c6bb1", "bullet frontier c03 (not adopted)")]:
    x = S[tag]
    p.plot(x["shape_sim"], zd, "o-" if tag != "c03-t2k-r22" else "^--", color=col, label=f"{lab}: shape {x['score_shape']}, held out {x['score_holdout']}")
p.axhspan(0, 0.4, color="#dddddd", alpha=0.4, lw=0)
p.set_xlabel("crown radius / own maximum (3D, 95th percentile, 16 trees)")
p.set_ylabel("relative height in crown")
p.set_xlim(0, 1.05)
p.set_ylim(0, 1)
p.legend(fontsize=7.5, loc="upper right")
p.set_title("Shape: growth@4 cone, growth@5 columnar lower crown", fontsize=9)

xs, ys, cs = [], [], []
for tag, x in S.items():
    if tag.startswith(("n2-", "s1-", "s2-", "f1-", "f2-")):
        continue
    xs.append(x["score_holdout"])
    ys.append(x["score_shape"])
    cs.append(x["score_tune"])
sc = q.scatter(xs, ys, c=cs, cmap="viridis", s=22)
fig.colorbar(sc, ax=q, label="tune score")
for tag, lab in [("u00-g4-base", "growth@4"), ("fc-g5", "growth@5"), ("c03-t2k-r22", "c03"), ("u03-top2k", "u03 (all orders capped)"), ("w01-top2k-o1", "w01")]:
    x = S[tag]
    q.annotate(lab, (x["score_holdout"], x["score_shape"]), fontsize=8, xytext=(4, 4), textcoords="offset points")
g4 = S["u00-g4-base"]["score_holdout"]
q.axvspan(g4 - 0.5, 80, color="#cfe8cf", alpha=0.5, lw=0)
q.axhline(70, color="#999999", ls=":", lw=1)
q.text(g4 - 0.4, 71, "task target 70", fontsize=7, color="#666666")
q.set_xlabel("held-out realism, S5c photos (16-tree climb set)")
q.set_ylabel("crown shape score vs beta")
q.set_title(f"{len(xs)} climb runs: shape vs held out (green: within 0.5 of growth@4)", fontsize=9)
fig.suptitle("trees-conifer-0014: growth@5 crown profile (limb-axis depth rule + limiting reach)", fontsize=10)
fig.tight_layout()
fig.savefig(sys.argv[2], dpi=100)
