#!/usr/bin/env python3
"""Crop a photo to 16:9 with the band centred at fraction CY of its height. crop169.py IN OUT CY"""
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB")
w, h = im.size
cy = float(sys.argv[3])
ch = int(w * 9 / 16)
if ch > h:
    cw = int(h * 16 / 9); x = (w - cw) // 2; im = im.crop((x, 0, x + cw, h))
else:
    y = min(max(int(cy * h - ch / 2), 0), h - ch); im = im.crop((0, y, w, y + ch))
im.save(sys.argv[2])
