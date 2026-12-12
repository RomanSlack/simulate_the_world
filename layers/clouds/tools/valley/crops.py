#!/usr/bin/env python3
"""clouds-0012 judge crops. Renders (1920x1080 views at pitch 15 deg, horizon at 0.875 of
the height): two 960x640 sky tiles (top left, top right). Reference photos: the largest
centred 3:2 crop. Writes PNGs to OUT.

  crops.py render IN_DIR OUT_DIR      (shot-*.png)
  crops.py photo IN_DIR OUT_DIR       (*.jpg, *.jpeg, *.png)
"""
import os
import sys

from PIL import Image

mode, src, out = sys.argv[1:4]
os.makedirs(out, exist_ok=True)
n = 0
for f in sorted(os.listdir(src)):
    p = os.path.join(src, f)
    if mode == "render" and f.startswith("shot-") and f.endswith(".png"):
        im = Image.open(p).convert("RGB")
        for k, x0 in enumerate((0, im.width - 960)):
            im.crop((x0, 0, x0 + 960, 640)).save(os.path.join(out, f"{f[:-4]}-{k}.png"))
            n += 1
    elif mode == "photo" and f.lower().endswith((".jpg", ".jpeg", ".png")):
        im = Image.open(p).convert("RGB")
        w, h = im.size
        cw, ch = (w, int(w * 2 / 3)) if w * 2 / 3 <= h else (int(h * 1.5), h)
        x0, y0 = (w - cw) // 2, (h - ch) // 2
        im.crop((x0, y0, x0 + cw, y0 + ch)).save(os.path.join(out, os.path.splitext(f)[0] + ".png"))
        n += 1
print(f"{n} crops in {out}")
