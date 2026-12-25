#!/usr/bin/env python3
"""strip.py OUT.jpg CLIP X,Y,W,H FRAMES DIR [DIR_BEFORE]: the same box in the given frames (a:b or a,b,c), one row per build, from the raw frames on the pod."""
import sys
import numpy as np
from PIL import Image, ImageDraw
from measure import Clip, font
out, clip, box, fr = sys.argv[1:5]; x, y, w, h = map(int, box.split(",")); fr = list(range(*map(int, fr.split(":")))) if ":" in fr else list(map(int, fr.split(",")))
k = max(1, min(4, 2000 // (len(fr) * w))); im = Image.new("RGB", (len(fr) * (w * k + 4), len(sys.argv[5:]) * (h * k + 22))); d = ImageDraw.Draw(im)
for r, p in enumerate(sys.argv[5:]):
    c = Clip(p, clip)
    for j, t in enumerate(fr):
        im.paste(Image.fromarray(np.array(c.C[t, y:y + h, x:x + w])).resize((w * k, h * k), Image.NEAREST), (j * (w * k + 4), r * (h * k + 22) + 18)); d.text((j * (w * k + 4) + 4, r * (h * k + 22) + 1), f"{p.rstrip('/').split('/')[-1]} {clip} frame {t} ({t / 33:.2f} s) box {box}", fill=(255, 230, 0), font=font(12))
im.save(out, quality=85)
