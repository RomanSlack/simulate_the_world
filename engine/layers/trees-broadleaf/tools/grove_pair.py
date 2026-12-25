"""Labelled before/after JPG and mean colours of a grove pair. Run on the pod (Pillow, numpy).

  grove_pair.py OUT.jpg OLD.jpg NEW.jpg [x,y,w,h] [scale]
"""
import sys
import numpy as np
from PIL import Image, ImageDraw

out, old, new = sys.argv[1:4]
crop = [int(v) for v in sys.argv[4].split(",")] if len(sys.argv) > 4 else None
scale = int(sys.argv[5]) if len(sys.argv) > 5 else 1
ims = []
for path, name in ((old, "before: instanced far aspens (ADR 0113)"), (new, "after: grove canopy (ADR 0189)")):
    im = Image.open(path).convert("RGB")
    if crop:
        x, y, w, h = crop
        im = im.crop((x, y, x + w, y + h)).resize((w * scale, h * scale), Image.LANCZOS)
    a = np.asarray(im, float) / 255
    print(name, "mean linear rgb", (a**2.2).mean((0, 1)).round(4), "std", (a**2.2).std((0, 1)).round(4))
    ImageDraw.Draw(im).text((10, 8), name, fill=(255, 255, 0))
    ims.append(im)
w, h = ims[0].size
sheet = Image.new("RGB", (w, 2 * h) if w > h else (2 * w, h))
sheet.paste(ims[0], (0, 0))
sheet.paste(ims[1], (0, h) if w > h else (w, 0))
q = 88
while True:
    sheet.save(out, quality=q)
    import os
    if os.path.getsize(out) < 1_000_000 or q <= 50:
        break
    q -= 8
