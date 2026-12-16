"""Gallery chart for trees-conifer-0013: python chart_crown_shape.py <crown_evidence.json> <out.png>

Left: crown shape (radius / its own maximum) by relative crown height: Ferrarese et al.
2015's beta profile for Abies lasiocarpa (terrestrial lidar, 27 trees), the median of the
6 whole clean AF crown photos (silhouette width by height decile, numbers only), and
growth@4 (95th percentile radius of foliated shoot ends, 16-tree climb set, plus the
seed-set-1 render silhouette). Right: radius / crown length in the paper's units
(growth@4 vs the stand-grown beta curve). No photo pixels are drawn.
"""

import json
import math
import os
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

ev = json.load(open(sys.argv[1]))
key = [k for k in ev if k.endswith("climb16.jsonl")][0]
r = ev[key]
data = os.environ.get("STW_DATA", "/data/stw")
rows = [x for x in json.load(open(f"{data}/bench/refs/heldout/trees-conifer/refstats-tc0012.json")) if x["species"] == "Abies lasiocarpa" and x["crown_wh"] is not None]
ph = np.median([np.array(x["width_profile"]) / max(x["width_profile"]) for x in rows], axis=0)
sc = json.load(open(f"{data}/trees-conifer/measure/r01-g4-s1/score-refstats-tc0012.json"))
ren = np.array(sc["tune"]["metrics"]["width_profile"]["value"])
ren = ren / ren.max()

a, b, c = 1.1250, 1.6973, 0.0718
B = math.gamma(a) * math.gamma(b) / math.gamma(a + b)
zz = np.linspace(0.005, 0.995, 200)
beta = c * zz ** (a - 1) * (1 - zz) ** (b - 1) / B
zd = (np.arange(10) + 0.5) / 10

fig, (p, q) = plt.subplots(1, 2, figsize=(11, 5.2))
p.plot(beta / beta.max(), zz, "-", color="#333333", lw=2, label="Ferrarese et al. 2015, AF beta (lidar, 27 trees)")
p.plot(ph, zd, "s-", color="#2a7f62", label="6 whole clean AF crown photos, median")
p.plot(r["shape_by_z_decile_sim"], zd, "o-", color="#c8553d", label="growth@4, 3D r95 (16 trees)")
p.plot(ren, zd, "^--", color="#e39b4c", label="growth@4, render silhouette (seed set 1)")
p.axhspan(0, 0.4, color="#dddddd", alpha=0.4, lw=0)
p.text(0.02, 0.36, "lower crown (gap_lower bins)", fontsize=8, color="#555555")
p.set_xlabel("radius / own maximum")
p.set_ylabel("relative height in crown (crown to the ground: of tree height)")
p.set_xlim(0, 1.05)
p.set_ylim(0, 1)
p.legend(fontsize=7.5, loc="upper right")
p.set_title(f"Shape: growth@4 is a cone, AF is a bullet (shape score {r['score_shape']}, lower {r['score_shape_lower_0_4']})", fontsize=9)
q.plot(beta, zz, "-", color="#333333", lw=2, label="AF beta (stand-grown)")
q.plot([x[0] for x in r["x_by_z_decile_sim_vs_beta"]], zd, "o-", color="#c8553d", label="growth@4 (16 trees)")
q.set_xlabel("radius / crown length")
q.set_ylim(0, 1)
q.legend(fontsize=8)
q.set_title("Paper units: growth@4 1.8x wider (open vs stand grown)", fontsize=9)
fig.suptitle("trees-conifer-0013: lower-crown evidence from measured crown profiles", fontsize=10)
fig.tight_layout()
fig.savefig(sys.argv[2], dpi=110)
