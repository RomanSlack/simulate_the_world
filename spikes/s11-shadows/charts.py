#!/usr/bin/env python3
"""S11 gallery figures: cost chart from summary-*.json, contact sheets from accuracy images.

Usage: python3 charts.py <out dir with summaries> <out dir with accuracy images> <gallery dir>
"""
import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
from PIL import Image, ImageDraw, ImageFont

timing, acc, gallery = (Path(a) for a in sys.argv[1:4])
gallery.mkdir(parents=True, exist_ok=True)
SEGS = ["landing", "grass-sun", "grass-away", "stress"]
ARMS = [("a", "A: 2 cascades + PCSS + contact"), ("a1", "A1: 1 cascade + 8 m contact"), ("a-scroll", "A scrolling cascades (proxy)"),
        ("b-nograss", "B: RT, grass by contact"), ("b-half", "B: RT half res, grass BLAS"),
        ("b-rest", "B: RT, grass rest pose"), ("b", "B: RT full res, grass BLAS")]
PARTS = {"a": [("a_cull", "tree cull"), ("a_c0", "cascade 0"), ("a_c1", "cascade 1"), ("a_eval", "PCSS + contact")],
         "b": [("b_blas", "BLAS builds"), ("b_tlas", "TLAS builds"), ("b_trace", "trace"), ("b_filter", "filter (+contact)")]}
COLORS = {"a": ["#9ecae1", "#3182bd", "#08519c", "#fd8d3c"], "b": ["#a1d99b", "#31a354", "#756bb1", "#fdae6b"]}

YMAX = 3.5
fig, axes = plt.subplots(1, len(SEGS), figsize=(16, 5.2), sharey=False)
for si, seg in enumerate(SEGS):
    ax = axes[si]
    labels, bottoms = [], []
    for ai, (arm, label) in enumerate(ARMS):
        f = timing / f"summary-{arm}.json"
        if not f.exists():
            continue
        s = json.loads(f.read_text())["segments"].get(seg)
        if not s:
            continue
        parts = PARTS["a" if arm.startswith("a") else "b"]
        b = 0.0
        fam = "a" if arm.startswith("a") else "b"
        for pi, (k, pl) in enumerate(parts):
            v = s[k]["p50"]
            ax.bar(ai, v, bottom=b, color=COLORS[fam][pi], label=pl if si == 0 and (arm in ("a", "b")) else None)
            b += v
        p99 = s["gpu_sun_total"]["p99"]
        cpu = s["cpu_sun"]["p50"]
        ax.plot([ai - 0.4, ai + 0.4], [min(p99, YMAX), min(p99, YMAX)], color="black", lw=1.5)
        ax.text(ai, min(max(p99, b), YMAX) + 0.05, f"{p99:.2f}" + ("" if cpu < 1 else f"\nCPU {cpu:.0f}"), ha="center", va="bottom", fontsize=7)
        labels.append((ai, label))
    ax.axhline(0.80, color="#C44E52", ls="--", lw=1)
    ax.set_ylim(0, YMAX + 0.6)
    ax.set_title(seg)
    ax.set_xticks([a for a, _ in labels])
    ax.set_xticklabels([l for _, l in labels], rotation=35, ha="right", fontsize=7)
    if si == 0:
        ax.set_ylabel("GPU ms")
fig.legend(*axes[0].get_legend_handles_labels(), fontsize=8, loc="lower center", ncol=8)
fig.suptitle("S11 sun visibility cost per segment, RTX 4070 SUPER : bars p50 parts, black line + label p99 total, CPU = CPU ms p50 when > 1; red dashed 0.80 ms budget; clipped at 3.5 ms")
fig.tight_layout(rect=(0, 0.06, 1, 1))
fig.savefig(gallery / "370-s11-cost-chart.png", dpi=90)
print("wrote cost chart")

# Contact sheets: per frame, row of GT | A | B | B-nograss shaded, then error maps.
font = ImageFont.load_default()
for f in sorted({p.name.split("-")[0] for p in acc.glob("f*-gt.jpg")}):
    cells = [("gt", f"{f} ground truth (256 rays/px)")]
    for arm, label in [("a", "A raster"), ("b", "B RT 1 spp + filter"), ("b-nograss", "B RT + contact")]:
        cells.append((arm, label))
    errs = [(f"{arm}-err", f"|err|>0.1 {label} (orange: too bright, blue: too dark)") for arm, label in
            [("a", "A"), ("b", "B"), ("b-nograss", "B+contact")]]
    tw, th = 480, 270
    sheet = Image.new("RGB", (tw * 4, th * 2), (20, 20, 20))
    for i, (k, lab) in enumerate(cells):
        p = acc / f"{f}-{k}.jpg"
        if p.exists():
            sheet.paste(Image.open(p).resize((tw, th)), (i * tw, 0))
            ImageDraw.Draw(sheet).text((i * tw + 6, 4), lab, fill=(255, 255, 0), font=font)
    for i, (k, lab) in enumerate(errs):
        p = acc / f"{f}-{k}.png"
        if p.exists():
            sheet.paste(Image.open(p).convert("RGB").resize((tw, th)), ((i + 1) * tw, th))
            ImageDraw.Draw(sheet).text(((i + 1) * tw + 6, th + 4), lab, fill=(255, 255, 0), font=font)
    sheet.save(gallery / f"370-s11-sheet-{f}.jpg", quality=85)
    print("wrote sheet", f)
