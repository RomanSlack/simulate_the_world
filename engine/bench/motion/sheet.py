#!/usr/bin/env python3
"""Consecutive frames of one clip as a contact sheet, for the blind critic (/data/stw/swarm/review.py).
  sheet.py CLIP.mp4 OUT.jpg FIRST COUNT [X Y W H]      frames FIRST.. in recording order, crop in 1920 x 1080 pixels"""
import subprocess, sys
import numpy as np
from PIL import Image, ImageDraw
clip, out, first, count = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
x, y, w, h = map(int, sys.argv[5:9]) if len(sys.argv) > 8 else (0, 0, 1920, 1080)
tw, cols = 640, 3; th = tw * h // w
raw = subprocess.run(["ffmpeg", "-loglevel", "error", "-i", clip, "-vf", f"select='between(n,{first},{first + count - 1})',scale=1920:1080,crop={w}:{h}:{x}:{y},scale={tw}:{th}",
                      "-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], check=True, capture_output=True).stdout
F = np.frombuffer(raw, np.uint8).reshape(-1, th, tw, 3); assert len(F) == count, len(F)
im = Image.new("RGB", (cols * (tw + 4), -(-count // cols) * (th + 4)))
for k, f in enumerate(F):
    p = (k % cols * (tw + 4), k // cols * (th + 4)); im.paste(Image.fromarray(f), p); ImageDraw.Draw(im).text((p[0] + 6, p[1] + 4), f"{k + 1}", fill=(255, 255, 0))
im.save(out, quality=90)
