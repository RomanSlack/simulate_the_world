#!/usr/bin/env python3
"""Contact sheet: images in a grid with captions. sheet.py OUT.jpg COLS "caption=path" ..."""
import sys
from PIL import Image, ImageDraw, ImageFont

out, cols = sys.argv[1], int(sys.argv[2])
items = [a.split("=", 1) for a in sys.argv[3:]]
W = 960
ims = []
for cap, p in items:
    im = Image.open(p).convert("RGB")
    im = im.resize((W, int(im.height * W / im.width)), Image.LANCZOS)
    ims.append((cap, im))
H = max(im.height for _, im in ims)
rows = (len(ims) + cols - 1) // cols
sheet = Image.new("RGB", (cols * W, rows * (H + 30)), (20, 20, 20))
d = ImageDraw.Draw(sheet)
try:
    font = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 18)
except OSError:
    font = ImageFont.load_default()
for k, (cap, im) in enumerate(ims):
    x, y = (k % cols) * W, (k // cols) * (H + 30)
    sheet.paste(im, (x, y + 30))
    d.text((x + 8, y + 5), cap, fill=(235, 235, 235), font=font)
q = 88
while True:
    sheet.save(out, quality=q)
    import os
    if os.path.getsize(out) < 950_000 or q < 50:
        break
    q -= 8
