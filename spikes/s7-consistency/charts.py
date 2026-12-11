"""S7 charts and before/after sheets. Usage: python3 charts.py (after ./run.sh)."""
import json
import pathlib
import sys

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from PIL import Image, ImageDraw

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT = ROOT / "out" / "s7"
GAL = ROOT / "gallery" / "2026-12-10"
Q = "-quick" if "--quick" in sys.argv else ""
VARIANTS = ["s1", "zm", "morph", "zm-morph"]
COL = {"s1": "#c0392b", "zm": "#2b7bd9", "morph": "#d9a02b", "zm-morph": "#27ae60"}
LABEL = {"s1": "S1 (before)", "zm": "zero-mean octaves", "morph": "geomorph only", "zm-morph": "zero-mean + geomorph (after)"}


def rows(p):
    return [json.loads(l) for l in open(p)]


def run(path, v):
    d = OUT / f"{path}-{v}{Q}-px4"
    return d, json.load(open(d / "summary.json")), rows(d / "frames.jsonl")


con = json.load(open(OUT / f"contract{Q}.json"))

# ---------------------------------------------------------------- contract chart
fig, ax = plt.subplots(2, 2, figsize=(14, 9), dpi=100)
L = [r["level"] for r in con["s1"]["levels"]]
for v in ("s1", "zm"):
    lv = con[v]["levels"]
    c = COL[v]
    lab = "S1 ridged octaves (before)" if v == "s1" else "zero-mean ridged octaves (after)"
    a = ax[0, 0]
    a.plot(L, [100 * r["dh_cell_frac"] for r in lv], "o-", color=c, label=lab)
    a = ax[0, 1]
    a.plot(L, [r["dluma_8bit"]["mean"] for r in lv], "o-", color=c, label=lab + ", CPU contract")
    a = ax[1, 0]
    a.plot(L, np.cumsum([r["dluma_8bit"]["mean"] for r in lv]), "o-", color=c, label=lab)
    a = ax[1, 1]
    a.plot(L, [r["dnormal_deg_per_node"]["p95_abs"] for r in lv], "o-", color=c, label=lab + ": mean normal, p95 over nodes (deg)")
lv = con["s1"]["levels"]
ax[1, 1].plot(L, [r["parent"]["slope_rms"] for r in lv], "s--", color="#555", label="RMS slope of the parent surface (both)")
# GPU-measured per-pixel luma change at splits (signed mean), both zooms.
for v, mk in (("s1", "x"), ("zm", "+")):
    for path in ("orbit", "dive"):
        try:
            _, s, _ = run(path, v)
        except FileNotFoundError:
            continue
        pl = [e for e in s["per_level_splits"] if e["px"] > 2000]
        ax[0, 1].plot([e["level"] - 1 for e in pl], [e["dY_mean"] for e in pl], mk, color=COL[v], ms=9,
                      label=f"{'S1' if v == 's1' else 'zero-mean'}, GPU {path} zoom (fog on)")
a = ax[0, 0]
a.axhspan(-1, 1, color="#2ecc71", alpha=0.12, label="proposed gate: |bias| <= 1% of parent cell")
a.set_ylabel("mean height change, children minus parent\n(% of parent cell size)")
a.set_title("Height bias per split (10,000 nodes per level; all nodes at levels 0 to 6)")
a.annotate("+314 m on the 16 km root cell", (0, 100 * lv[0]["dh_cell_frac"]), (2.5, 1.75), arrowprops=dict(arrowstyle="->"), fontsize=9)
a = ax[0, 1]
a.axhspan(-0.5, 0.5, color="#2ecc71", alpha=0.12, label="proposed gate: |bias| <= 0.5 per level")
a.set_ylabel("mean luma change per split (8-bit sRGB levels)")
a.set_title("Shaded brightness bias per split (fixed sun, S1 shading)")
a = ax[1, 0]
a.axhspan(-2, 2, color="#f1c40f", alpha=0.15, label="proposed tracked target: |drift| <= 2 over the Dive")
a.set_ylabel("cumulative luma drift from level 0 (8-bit levels)")
a.set_title("Accumulated appearance drift while zooming in")
a = ax[1, 1]
a.axhline(1.0, color="#2ecc71", ls=":", label="terrain README gate: mean normal <= 1 deg")
a.set_title("Normal distribution: mean normal is stable, roughness keeps growing")
for a in ax.flat:
    a.set_xlabel("parent level (child = level + 1)")
    a.grid(alpha=0.3)
    a.legend(fontsize=8)
fig.suptitle("Spike S7: consistency contract per level on the S1/S1b terrain, before vs after the zero-mean octave fix", fontsize=13)
fig.tight_layout()
fig.savefig(GAL / "130-s7-contract-chart.png")
print("wrote 130")

# ---------------------------------------------------------------- popping chart
fig, ax = plt.subplots(1, 2, figsize=(14, 5), dpi=100)
for a, path in zip(ax, ("dive", "orbit")):
    base = None
    for v in VARIANTS:
        _, s, fr = run(path, v)
        x = [r["dist_m"] for r in fr[1:]]
        a.loglog(x, [max(r["pop_mad_terrain"], 1e-6) for r in fr[1:]], color=COL[v], lw=0.9,
                 label=f"{LABEL[v]}: pop, mean {s['pop_mad_terrain_mean']:.2g}")
        if v == "s1":
            base = (x, [r["motion_mad_terrain"] for r in fr[1:]])
    a.loglog(*base, color="k", ls="--", lw=0.9, label="camera motion only (S1), the baseline")
    a.invert_xaxis()
    a.set_xlabel("camera distance to the target (m), zooming in to the right")
    a.set_ylabel("mean |change in luma| over terrain pixels (8-bit)")
    a.set_title(("Dive zoom 160 km to 120 m (levels 5 to 17 split)" if path == "dive" else "Orbit zoom 5,000 to 100 km (levels 0 to 5 split)"))
    a.grid(alpha=0.3, which="both")
    a.legend(fontsize=8)
fig.suptitle("Popping: the same frame rendered with this frame's and last frame's node selection, against the frame-to-frame change from camera motion", fontsize=11)
fig.tight_layout()
fig.savefig(GAL / "132-s7-popping-chart.png")
print("wrote 132")

# ---------------------------------------------------------------- before/after frame sheet
d1, _, fr1 = run("dive", "s1")
d2, _, _ = run("dive", "zm-morph")
saved = sorted(int(p.name[1:5]) for p in d1.glob("f*-a.png"))
f = max(saved, key=lambda i: fr1[i]["pop_mad_terrain"])
def load(d, n):
    return np.asarray(Image.open(d / f"f{f:04d}-{n}.png").convert("RGB")).astype(np.float32)
def Y(im):
    return im @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
a1, b1, a2, b2 = load(d1, "a"), load(d1, "b"), load(d2, "a"), load(d2, "b")
dif1 = np.abs(Y(b1) - Y(a1))
H, W = dif1.shape
cw, ch = W // 4, H // 4
# Crop with the most pop energy in the S1 run.
ii = np.cumsum(np.cumsum(np.pad(dif1, ((1, 0), (1, 0))), 0), 1)
best, by, bx = -1, 0, 0
for y in range(0, H - ch, 16):
    for x in range(0, W - cw, 16):
        e = ii[y + ch, x + cw] - ii[y, x + cw] - ii[y + ch, x] + ii[y, x]
        if e > best:
            best, by, bx = e, y, x
def crop(im):
    return im[by:by + ch, bx:bx + cw]
def stretch(im, lo, hi):
    return np.clip((im - lo) / (hi - lo) * 255, 0, 255)
lo, hi = np.percentile(Y(crop(b1)), 1), np.percentile(Y(crop(b1)), 99)
def tile(im):
    return Image.fromarray(stretch(crop(im), lo, hi).astype(np.uint8)).resize((cw * 2 // 1, ch * 2 // 1), Image.NEAREST)
def heat(a, b):
    dd = np.abs(Y(b) - Y(a))
    return Image.fromarray(np.clip(crop(dd) * 25, 0, 255).astype(np.uint8)).convert("RGB").resize((cw * 2, ch * 2), Image.NEAREST)
tw, th = cw * 2, ch * 2
sheet = Image.new("RGB", (tw * 3, th * 2 + 60), "white")
for r, (a, b, name) in enumerate(((a1, b1, "S1, before"), (a2, b2, "zero-mean + geomorph, after"))):
    sheet.paste(tile(a), (0, 30 + r * th))
    sheet.paste(tile(b), (tw, 30 + r * th))
    sheet.paste(heat(a, b), (2 * tw, 30 + r * th))
    m = float(np.mean(np.abs(Y(crop(b)) - Y(crop(a)))))
    mx = float(np.max(np.abs(Y(crop(b)) - Y(crop(a)))))
    ImageDraw.Draw(sheet).text((2 * tw + 8, 34 + r * th), f"{name}: mean |dY| {m:.3f}, max {mx:.0f} levels", fill=(255, 255, 0))
dr = ImageDraw.Draw(sheet)
dr.text((8, 8), f"Dive zoom frame {f} (distance {fr1[f]['dist_m']:.0f} m), crop 2x. Left: last frame's nodes. Middle: this frame's nodes (same camera). Contrast stretched.", fill="black")
dr.text((2 * tw + 8, 8), "Right: |difference| x 25 (the pop)", fill="black")
dr.text((8, 30 + 2 * th + 6), "Rows: S1 (top), zero-mean octaves + geomorphing (bottom). Same camera, same frame.", fill="black")
sheet.save(GAL / "131-s7-popping-before-after.jpg", quality=88)
print("wrote 131 frame", f, "crop", bx, by)
