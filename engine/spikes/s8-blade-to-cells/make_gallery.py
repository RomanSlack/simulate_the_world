#!/usr/bin/env python3
"""Copy S8 visuals into gallery/2026-12-10 as 140-s8-<name>.jpg/png (each under 1 MB)."""
import os, shutil
from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "../../out/s8")
GAL = os.path.join(HERE, "../../gallery/2026-12-10")
LABELS = ["1 m", "32 cm", "10 cm", "32 mm", "10 mm", "3.2 mm", "1 mm", "320 um", "100 um", "32 um", "10 um"]


def label(im, text):
    d = ImageDraw.Draw(im)
    d.rectangle([6, 6, 12 + 7 * len(text), 22], fill=(0, 0, 0))
    d.text((9, 8), text, fill=(255, 255, 255))


def save_jpg(im, name, q=88):
    p = os.path.join(GAL, f"140-s8-{name}.jpg")
    while True:
        im.convert("RGB").save(p, quality=q)
        if os.path.getsize(p) < 1_000_000 or q < 50:
            break
        q -= 8
    print(p, os.path.getsize(p))


def main():
    os.makedirs(GAL, exist_ok=True)
    tw, th = 480, 270
    tiles = [(f"zoom-base_d{k:02}.png", LABELS[k]) for k in range(11)]
    tiles.append(("zoom-micro_d10.png", "10 um, microscope look"))
    sheet = Image.new("RGB", (tw * 4, th * 3))
    for i, (f, lab) in enumerate(tiles):
        im = Image.open(os.path.join(OUT, f)).convert("RGB").resize((tw, th), Image.LANCZOS)
        label(im, lab)
        sheet.paste(im, ((i % 4) * tw, (i // 4) * th))
    save_jpg(sheet, "contact-sheet")
    for name in ["stoma-sunlit", "stoma-microscope", "cells-microscope", "cells-500um", "prickle", "pore-10um", "ribs-5mm"]:
        im = Image.open(os.path.join(OUT, f"closeup_{name}.png")).convert("RGB").resize((1280, 720), Image.LANCZOS)
        save_jpg(im, name)
    # handoff strips: invisible at 25 mm, visible at 4 mm
    w3, h3 = 640, 360
    strip = Image.new("RGB", (w3 * 3, h3 * 2))
    for row, (tag, d) in enumerate([("250", "25 mm"), ("40", "4 mm")]):
        for col, kind in enumerate(["shaded", "relief", "diff8"]):
            im = Image.open(os.path.join(OUT, f"handoff_{tag}_{kind}.png")).convert("RGB").resize((w3, h3), Image.LANCZOS)
            label(im, f"{d}: " + {"shaded": "mesh + shading", "relief": "relief march", "diff8": "difference x8"}[kind])
            strip.paste(im, (col * w3, row * h3))
    save_jpg(strip, "handoff")
    for c in ["cost", "handoff", "pop"]:
        src = os.path.join(OUT, f"chart-{c}.png")
        if os.path.exists(src):
            shutil.copy(src, os.path.join(GAL, f"140-s8-chart-{c}.png"))
    mp4 = os.path.join(OUT, "zoom-video.mp4")
    if os.path.exists(mp4):
        shutil.copy(mp4, os.path.join(GAL, "140-s8-zoom.mp4"))


if __name__ == "__main__":
    main()
