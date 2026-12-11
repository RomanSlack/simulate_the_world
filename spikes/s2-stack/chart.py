"""Spike S2 chart: GPU ms per shader path, and CPU/GPU ms for 2,000 dispatches.

Usage: /data/stw/.venv/bin/python chart.py   (reads ../../out/s2/*.json)
"""

import json
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

OUT = Path(__file__).resolve().parent / "../../out/s2"
BLUE, ORANGE = "#257de0", "#f47230"
TEXT, TEXT2, GRID = "#191919", "#666666", "#e6e6e6"

terrain = json.loads((OUT / "terrain.json").read_text())
cpu = json.loads((OUT / "cpu.json").read_text())

plt.rcParams.update({"font.size": 9, "text.color": TEXT, "axes.labelcolor": TEXT2,
                     "xtick.color": TEXT2, "ytick.color": TEXT})
fig, (ax1, ax2) = plt.subplots(2, 1, figsize=(8, 7.2), dpi=110,
                               gridspec_kw={"height_ratios": [7, 6], "hspace": 0.55})

# Panel 1: terrain kernel, GPU ms p50 (bar) with p95 (tick).
paths = list(reversed(terrain["paths"]))
labels = [f"({p['path']}) {p['desc']}" for p in paths]
p50 = [p["gpu_ms"]["p50"] for p in paths]
p95 = [p["gpu_ms"]["p95"] for p in paths]
y = range(len(paths))
ax1.barh(y, p50, height=0.6, color=BLUE, edgecolor="white", linewidth=2)
ax1.scatter(p95, y, marker="|", s=160, color=TEXT2, zorder=3, label="p95")
for yi, a, b in zip(y, p50, p95):
    ax1.text(b + 0.02, yi, f"p50 {a:.3f}  p95 {b:.2f}", va="center", color=TEXT, fontsize=8)
ax1.set_yticks(list(y), labels)
ax1.set_xlim(0, 1.6)
ax1.set_xlabel("GPU ms per dispatch (bar = p50 of 300 warm runs, tick = p95)")
ax1.set_title("Same 8-octave fBm heightfield (4096 x 4096), eight shader paths", loc="left",
              fontsize=10, color=TEXT)
ax1.text(0, -0.30, "All eight outputs are bit-identical. RTX 4070 SUPER, driver 580.178.04, P0 at ~2.7 GHz.",
         transform=ax1.transAxes, color=TEXT2, fontsize=8)

# Panel 2: 2,000 small dispatches, CPU vs GPU ms (p50).
sc = list(reversed(cpu["scenarios"]))
names = [f"({s['scenario']}) {s['desc']}" for s in sc]
cpu_ms = [s["cpu_total_ms"]["p50"] for s in sc]
gpu_ms = [s["gpu_ms"]["p50"] for s in sc]
y2 = [i * 1.0 for i in range(len(sc))]
h = 0.36
ax2.barh([v + h / 2 + 0.02 for v in y2], cpu_ms, height=h, color=ORANGE, label="CPU encode + submit (p50)")
ax2.barh([v - h / 2 - 0.02 for v in y2], gpu_ms, height=h, color=BLUE, label="GPU time (p50)")
for v, c, g in zip(y2, cpu_ms, gpu_ms):
    ax2.text(c + 0.06, v + h / 2 + 0.02, f"{c:.2f}", va="center", fontsize=8)
    ax2.text(g + 0.06, v - h / 2 - 0.02, f"{g:.2f}", va="center", fontsize=8)
ax2.set_yticks(y2, names)
ax2.set_xlim(0, 7)
ax2.set_xlabel("ms per frame (200 frames)")
ax2.set_title("One frame of 2,000 tiny compute dispatches in wgpu 31", loc="left", fontsize=10, color=TEXT)
ax2.legend(loc="lower right", frameon=False, fontsize=8)
ax2.text(0, -0.25, "CPU: i7-11700, release build. A, B, C pay one barrier per dispatch (same output buffer).",
         transform=ax2.transAxes, color=TEXT2, fontsize=8)

for ax in (ax1, ax2):
    ax.grid(axis="x", color=GRID, linewidth=0.8)
    ax.set_axisbelow(True)
    for s in ("top", "right", "left"):
        ax.spines[s].set_visible(False)
    ax.spines["bottom"].set_color(GRID)
    ax.tick_params(axis="y", length=0)

out = OUT / "s2_chart.png"
fig.savefig(out, bbox_inches="tight", facecolor="white")
print(out)
