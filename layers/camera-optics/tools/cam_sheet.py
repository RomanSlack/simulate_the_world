#!/usr/bin/env python3
"""Contact sheet: rows of images with labels and frame L*/chroma, saved as JPG under 1 MB.

    python3 -I cam_sheet.py OUT.jpg "ROW1_IMG1=label|ROW1_IMG2=label" "ROW2_..." [--width 640]
"""
import os
import sys

from PIL import Image, ImageDraw

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from frame_stats import image_stats  # noqa: E402

out = sys.argv[1]
w = int(sys.argv[sys.argv.index("--width") + 1]) if "--width" in sys.argv else 640
rows = [r for r in sys.argv[2:] if not r.startswith("--") and not r.isdigit()]
tiles = []
for r in rows:
    row = []
    for cell in r.split("|"):
        path, label = cell.split("=", 1)
        im = Image.open(path).convert("RGB")
        im = im.resize((w, round(im.height * w / im.width)), Image.LANCZOS)
        st = image_stats(path)["frame"]
        d = ImageDraw.Draw(im)
        txt = f"{label}  L* {st['L_mean']:.0f} (p5 {st['L_p5']:.0f}, p95 {st['L_p95']:.0f})  C* {st['C_mean']:.0f}"
        d.rectangle([0, 0, w, 18], fill=(0, 0, 0))
        d.text((4, 3), txt, fill=(255, 255, 255))
        row.append(im)
    tiles.append(row)
cols = max(len(r) for r in tiles)
hs = [max(im.height for im in r) for r in tiles]
sheet = Image.new("RGB", (cols * w, sum(hs)), (20, 20, 20))
y = 0
for r, h in zip(tiles, hs):
    for i, im in enumerate(r):
        sheet.paste(im, (i * w, y))
    y += h
q = 88
while True:
    sheet.save(out, quality=q)
    if os.path.getsize(out) < 950_000 or q < 50:
        break
    q -= 6
print(out, sheet.size, os.path.getsize(out))
