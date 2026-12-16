#!/usr/bin/env python3
"""Chart of `optics-demo adapt` output: dark adaptation after three pre-adaptation levels.

Usage: python3 plot_adaptation.py <dark_adaptation.csv> <out.png>
"""
import csv
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

rows = list(csv.DictReader(open(sys.argv[1])))
fig, ax = plt.subplots(figsize=(8, 4.6), dpi=110)
colors = {"5000": "#1f5fa8", "300": "#3a9a5b", "30": "#c0603a"}
for pre, col in colors.items():
    r = [x for x in rows if x["pre_cd_m2"] == pre]
    t = [float(x["t_min"]) for x in r]
    ax.plot(t, [float(x["adapt_log"]) for x in r], color=col, lw=2, label=f"adaptation after {pre} cd/m2")
    ax.plot(t, [float(x["cone_limit_log"]) for x in r], color=col, lw=0.8, ls="--")
    ax.plot(t, [float(x["rod_limit_log"]) for x in r], color=col, lw=0.8, ls=":")
ax.axhline(-3.77, color="k", lw=0.6)
ax.text(30.5, -3.7, "moonless sky 1.7e-4 cd/m2", fontsize=8)
ax.axvspan(12, 13, color="#1f5fa8", alpha=0.12)
ax.text(12.1, 3.2, "Hecht 1937 break\nafter brightest light\n(12 to 13 min)", fontsize=7)
ax.axvspan(30, 40, color="grey", alpha=0.12)
ax.text(30.5, 3.2, "textbook 'complete'\n30 to 40 min", fontsize=7)
ax.set_xlabel("minutes in the dark")
ax.set_ylabel("log10 cd/m2 (adaptation level)")
ax.set_xlim(0, 40)
ax.set_ylim(-4.5, 4)
ax.set_title("camera-optics eye model: dark adaptation (solid), cone limit (dashed), rod limit (dotted)", fontsize=9)
ax.legend(fontsize=8, loc="center right")
fig.tight_layout()
fig.savefig(sys.argv[2])
