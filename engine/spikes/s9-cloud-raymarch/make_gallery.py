#!/usr/bin/env python3
"""Copy S9 visuals into gallery/2026-12-10 as 220-s9-<name>.jpg/png (each under 1 MB)."""
import json, os, shutil
from PIL import Image, ImageDraw

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "../../out/s9")
GAL = os.path.join(HERE, "../../gallery/2026-12-10")


def label(im, text):
    d = ImageDraw.Draw(im)
    d.rectangle([6, 6, 12 + 6 * len(text), 22], fill=(0, 0, 0))
    d.text((9, 8), text, fill=(255, 255, 255))


def save_jpg(im, name, q=88):
    p = os.path.join(GAL, f"220-s9-{name}.jpg")
    while True:
        im.convert("RGB").save(p, quality=q)
        if os.path.getsize(p) < 1_000_000 or q < 50:
            break
        q -= 8
    print(p, os.path.getsize(p))


def save_png(src, name):
    im = Image.open(src)
    p = os.path.join(GAL, f"220-s9-{name}.png")
    im.save(p, optimize=True)
    if os.path.getsize(p) >= 1_000_000:
        os.remove(p)
        save_jpg(im, name)
    else:
        print(p, os.path.getsize(p))


def contact_sheet():
    meta = json.load(open(os.path.join(OUT, "stills.json")))
    tw, th = 640, 360
    sheet = Image.new("RGB", (tw * 3, th * 3))
    for m in sorted(meta, key=lambda m: m["k"]):
        im = Image.open(os.path.join(OUT, f"still_{m['k']:02}.png")).convert("RGB").resize((tw, th), Image.LANCZOS)
        label(im, m["label"])
        sheet.paste(im, ((m["k"] % 3) * tw, (m["k"] // 3) * th))
    save_jpg(sheet, "contact-sheet")


def strips():
    for tag, name in [("d", "strip-447"), ("e", "strip-13k")]:
        if not os.path.exists(os.path.join(OUT, f"strip_{tag}0_t.png")):
            continue
        tw, th = 480, 270
        sheet = Image.new("RGB", (tw * 4, th * 3))
        for row, (kind, lab) in enumerate([("t", "temporal reuse"), ("r", "converged reference"), ("n", "no reuse")]):
            for k in range(4):
                im = Image.open(os.path.join(OUT, f"strip_{tag}{k}_{kind}.png")).convert("RGB").resize((tw, th), Image.LANCZOS)
                label(im, f"{lab}, frame +{k}")
                sheet.paste(im, (k * tw, row * th))
        save_jpg(sheet, name)


def slab_chart():
    p = os.path.join(OUT, "slab.json")
    if not os.path.exists(p):
        return
    s = json.load(open(p))
    taus, szas = [1, 4, 16, 64], [0, 60]
    views = ["R nadir", "R 60", "T nadir", "T 60"]
    fig, axs = plt.subplots(1, 4, figsize=(14, 3.8), sharey=True)
    cfg = [("default_lightmarch_N3", "textbook (0.5, 0.5, 0.5)", "#999"),
           ("fitted_a_le_b_N3", "best fit with a <= b", "#2a6f97"),
           ("fitted_unconstrained_N3", "best fit, a > b allowed (used for renders)", "#b5651d"),
           ("fitted_unconstrained_N8", "best fit, 8 octaves", "#6a994e")]
    for v in range(4):
        ax = axs[v]
        for name, lab, c in cfg:
            e = s[name]["rel_err"]
            for z, ls in [(0, "-"), (1, "--")]:
                ax.plot(taus, [100 * e[2 * i + z][v] for i in range(4)], ls, marker="o", ms=3, color=c,
                        label=f"{lab}" if (v == 0 and z == 0) else None)
        ax.axhspan(-10, 10, color="#6a994e", alpha=0.12)
        ax.set_xscale("log")
        ax.set_xticks(taus)
        ax.set_xticklabels(taus)
        ax.set_title(views[v], fontsize=9)
        ax.set_xlabel("slab optical depth")
        ax.set_ylim(-100, 200)
        ax.grid(alpha=0.3)
    axs[0].set_ylabel("error vs Monte Carlo (%)\nsolid sun overhead, dashed sun 60 deg")
    axs[0].legend(fontsize=7, loc="upper right")
    fig.suptitle("S9: Wrenninge multiple-scattering octaves vs Monte Carlo slabs (HG g = 0.85); green band = +-10% target", fontsize=10)
    fig.tight_layout()
    fig.savefig(os.path.join(OUT, "chart-slab.png"), dpi=100)
    save_png(os.path.join(OUT, "chart-slab.png"), "chart-slab")


def main():
    os.makedirs(GAL, exist_ok=True)
    contact_sheet()
    strips()
    slab_chart()
    for src, name in [("chart-frametime-base.png", "chart-frametime"), ("chart-flicker.png", "chart-flicker"), ("chart-fallbacks.png", "chart-fallbacks")]:
        if os.path.exists(os.path.join(OUT, src)):
            save_png(os.path.join(OUT, src), name)
    mp4 = os.path.join(OUT, "flight.mp4")
    if os.path.exists(mp4):
        shutil.copy(mp4, os.path.join(GAL, "220-s9-flight.mp4"))
        print("video", os.path.getsize(mp4))


if __name__ == "__main__":
    main()
