#!/usr/bin/env python3
"""clouds-0015: captioned contact sheet.  sheet.py OUT.jpg COLS TITLE  IMG|CAPTION ...  (cell 480 x 270)"""
import sys

from PIL import Image, ImageDraw, ImageFont

out, cols, title = sys.argv[1], int(sys.argv[2]), sys.argv[3]
items = [a.split("|", 1) for a in sys.argv[4:]]
W, H, CAP, TOP = 480, 270, 34, 30
rows = (len(items) + cols - 1) // cols
sheet = Image.new("RGB", (cols * W, TOP + rows * (H + CAP)), (16, 16, 16))
d = ImageDraw.Draw(sheet)
try:
    font = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 13)
    tfont = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 15)
except OSError:
    font = tfont = ImageFont.load_default()
d.text((8, 7), title, fill=(235, 235, 235), font=tfont)
for i, (path, cap) in enumerate(items):
    im = Image.open(path).convert("RGB")
    s = max(W / im.width, H / im.height)  # cover, centre crop
    im = im.resize((round(im.width * s), round(im.height * s)), Image.LANCZOS)
    x0, y0 = (im.width - W) // 2, (im.height - H) // 2
    im = im.crop((x0, y0, x0 + W, y0 + H))
    cx, cy = (i % cols) * W, TOP + (i // cols) * (H + CAP)
    sheet.paste(im, (cx, cy))
    lines = cap.split("\\n")
    for k, ln in enumerate(lines[:2]):
        d.text((cx + 6, cy + H + 2 + 15 * k), ln, fill=(220, 220, 220), font=font)
sheet.save(out, quality=88)
print(out, sheet.size)
