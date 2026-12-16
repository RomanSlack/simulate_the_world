"""Gallery chart for trees-conifer-0009: python chart_trunk.py <out.png> <growth2_tag> <growth3_tag>

Left: per tree (seed set 1), the DBH window the two published trunk checks allow
(height/FVS >= 0.75 caps DBH; Kaufmann et al. 1982 TLA/DBH^2 <= 0.45 floors it), with
leaf area from the old 0.05 m^2/m and from the measured 0.0334 m^2/m, plus the DBH
growth@2 and growth@3 actually grow. Right: tune and held-out score of every
trees-conifer-0009 attempt on seed set 1 (tags d*). Renders and numbers only.
"""

import json
import math
import os
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

HERE = Path(__file__).parent
OUT = Path(os.environ.get("TC_MEASURE", Path(os.environ.get("STW_DATA", "/data/stw")) / "trees-conifer" / "measure"))


def fvs_m(dbh_cm):
    return (4.5 + math.exp(4.4717 - 6.7387 / (dbh_cm / 2.54 + 1.0))) * 0.3048


def dbh_cap(h):
    lo, hi = 1.0, 200.0
    for _ in range(60):
        m = (lo + hi) / 2
        lo, hi = (m, hi) if h / fvs_m(m) >= 0.75 else (lo, m)
    return lo


g2 = json.loads((OUT / sys.argv[2] / "arch.json").read_text())["trees"]
g3 = json.loads((OUT / sys.argv[3] / "arch.json").read_text())["trees"]
fig, (a, b) = plt.subplots(1, 2, figsize=(13, 4.8), gridspec_kw={"width_ratios": [1.2, 1]})
for k, t in enumerate(g2):
    h = t["height_m"]
    cap = dbh_cap(h)
    for off, na, col, lab in [(-0.12, 0.05, "#c8553d", "0.05 m$^2$/m (unsourced)"), (0.12, 0.0334, "#1f5f8b", "0.0334 m$^2$/m (measured)")]:
        floor = math.sqrt(t["foliated_len_m"] * na * 3.21 / 0.45)
        a.plot([k + off, k + off], [floor, 70], color=col, lw=6, alpha=0.35, label=f"Kaufmann 1982 allows, {lab}" if k == 0 else None)
    a.plot([k - 0.25, k + 0.25], [cap, cap], "k-", lw=2, label="FVS height/DBH cap (ratio 0.75)" if k == 0 else None)
    a.plot(k - 0.05, t["dbh_cm"], "o", color="#888888", label="growth@2 DBH" if k == 0 else None)
    a.plot(k + 0.05, g3[k]["dbh_cm"], "D", color="#2e7d32", label="growth@3 DBH" if k == 0 else None)
a.set_xticks(range(len(g2)))
a.set_xticklabels([f"tree {k}\n{t['height_m']:.1f} m" for k, t in enumerate(g2)])
a.set_ylim(15, 60)
a.set_ylabel("DBH (cm)")
a.set_title("Trunk checks: both satisfied below the cap and inside a bar")
a.legend(fontsize=7, loc="upper left")
a.grid(axis="y", alpha=0.3)

rows = [json.loads(line) for line in (HERE.parent / "experiments.jsonl").read_text().splitlines() if line.strip()]
rows = [r for r in rows if r["tag"].startswith("d") and r.get("seeds", "1") == "1"]
x = range(len(rows))
b.plot(x, [r["score_tune"] for r in rows], "o-", color="#1f5f8b", label="tune (8 photos)")
b.plot(x, [r["score_holdout"] for r in rows], "s--", color="#c8553d", label="held out (6 photos)")
for i, r in enumerate(rows):
    if r["verdict"] in ("kept", "baseline", "pending-seed2", "confirm"):
        b.axvspan(i - 0.4, i + 0.4, color="#dddddd" if r["verdict"] == "baseline" else "#9bc49b", alpha=0.35, lw=0)
b.set_xticks(list(x))
b.set_xticklabels([r["tag"] for r in rows], rotation=40, ha="right", fontsize=8)
b.set_ylabel("tree realism score (0 to 100)")
b.set_title("trees-conifer-0009 attempts, seed set 1 (green = kept)")
b.legend(fontsize=8, loc="lower left")
b.grid(axis="y", alpha=0.3)
fig.tight_layout()
fig.savefig(sys.argv[1], dpi=110)
print("wrote", sys.argv[1])
