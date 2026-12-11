"""S1b charts and contact sheet. Usage: python3 charts.py (after bench.sh and the S1 baseline runs)."""
import json
import pathlib
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from PIL import Image, ImageDraw

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT = ROOT / "out"
GAL = ROOT / "gallery" / "2026-12-10"


def rows(p):
    return [json.loads(l) for l in open(p)]


s1_4 = rows(OUT / "s1/base-px4/frames.jsonl")
s1_2 = rows(OUT / "s1/base-px2/frames.jsonl")
b_4 = rows(OUT / "s1b/px4/frames.jsonl")
b_2 = rows(OUT / "s1b/px2/frames.jsonl")
b_2sw = rows(OUT / "s1b/px2-sw4/frames.jsonl")
b_4r1 = rows(OUT / "s1b/px4-reps1/frames.jsonl")
b_2r1 = rows(OUT / "s1b/px2-reps1/frames.jsonl")
f = list(range(1100))

fig, ax = plt.subplots(1, 2, figsize=(14, 5.2), dpi=100)
a = ax[0]
a.semilogy(f, [r["cpu_total_ms"] for r in s1_4], color="#d9822b", lw=0.8, label="S1 CPU selection + residency, 4 px")
a.semilogy(f, [r["cpu_total_ms"] for r in s1_2], color="#a8501a", lw=0.8, label="S1 CPU selection + residency, 2 px")
a.semilogy(f, [r["cpu_frame_ms"] for r in b_4r1], color="#2b7bd9", lw=0.8, label="S1b CPU whole frame (residency + encode + submit), 4 px")
a.semilogy(f, [r["cpu_frame_ms"] for r in b_2r1], color="#1a4a8a", lw=0.8, label="S1b CPU whole frame, 2 px")
a.axhline(1.0, color="k", ls="--", lw=0.8)
a.text(5, 1.08, "target 1 ms", fontsize=8)
a.axhline(10.0, color="r", ls=":", lw=0.8)
a.text(700, 10.8, "whole frame budget 10 ms", fontsize=8, color="r")
for x in (300, 800):
    a.axvline(x, color="#999", lw=0.5)
a.set_title("CPU ms per frame (machine load average 45 to 70 on 16 threads)")
a.set_xlabel("frame (descent | 447 m/s at 100 m | landing)")
a.set_ylabel("ms (log)")
a.legend(fontsize=7, loc="upper left")

a = ax[1]
a.plot(f, [r["sel_ms"] for r in b_4], color="#2b7bd9", lw=0.9, label="GPU selection, 4 px")
a.plot(f, [r["sel_ms"] for r in b_2], color="#1a4a8a", lw=0.9, label="GPU selection, 2 px")
a.plot(f, [r["render_ms"] for r in b_2], color="#3a9a3a", lw=0.9, label="hardware raster, 2 px (10 to 15 M tris)")
a.plot(f, [r["draw_total_ms"] for r in b_2sw], color="#9a3a9a", lw=0.9, label="compute raster + resolve, 2 px")
a.plot(f, [r["render_warm_ms"] for r in s1_2], color="#a8501a", lw=0.7, alpha=0.7, label="S1 reported hardware raster, 2 px (GPU clocks low)")
a.plot(f, [r["gen_ms"] for r in b_2], color="#e0b000", lw=0.9, label="generation, 2 px")
for x in (300, 800):
    a.axvline(x, color="#999", lw=0.5)
a.set_ylim(0, 7)
a.set_title("GPU ms per frame (timestamps, warm repeats, RTX 4070 SUPER)")
a.set_xlabel("frame")
a.set_ylabel("ms")
a.legend(fontsize=7, loc="upper left")
fig.tight_layout()
fig.savefig(GAL / "71-s1b-cost-chart.png")

# Contact sheet: S1 vs S1b (hardware) vs S1b (compute raster) vs cluster ids, 2 px target.
cols = [("S1 (CPU selection)", OUT / "s1/base-px2"), ("S1b GPU selection, hardware raster", OUT / "s1b/px2"),
        ("S1b GPU selection, compute raster", OUT / "s1b/px2-sw4"), ("compute-rasterized clusters by id", OUT / "s1b/px2-sw4-ids")]
frames = ["f0300", "f0900", "f1000"]
tw, th = 480, 270
sheet = Image.new("RGB", (tw * len(cols), th * len(frames) + 20), "white")
d = ImageDraw.Draw(sheet)
for ci, (name, p) in enumerate(cols):
    d.text((ci * tw + 6, 4), name, fill="black")
    for ri, fr in enumerate(frames):
        im = Image.open(p / f"{fr}.png").convert("RGB").resize((tw, th), Image.LANCZOS)
        sheet.paste(im, (ci * tw, 20 + ri * th))
sheet.save(GAL / "70-s1b-compare-sheet.jpg", quality=88)

# Full-resolution crop of the compute-rasterized frame, to show pixel-level detail.
im = Image.open(OUT / "s1b/px2-sw4/f0900.png").convert("RGB")
im.crop((560, 300, 1360, 750)).save(GAL / "72-s1b-compute-raster-crop.jpg", quality=90)
print("ok")
