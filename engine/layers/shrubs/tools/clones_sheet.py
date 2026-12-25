"""Crops of clones_ab.sh stills side by side (runs on the pod): clones_sheet.py DIR VIEW x,y,w,h ARMS OUT.jpg"""
import sys
from PIL import Image

d, view, box, arms, out = sys.argv[1:6]
x, y, w, h = map(int, box.split(","))
ims = [Image.open(f"{d}/{view}-{a}.jpg").convert("RGB").crop((x, y, x + w, y + h)) for a in arms.split(",")]
sheet = Image.new("RGB", (w, h * len(ims) + 6 * (len(ims) - 1)))
for i, im in enumerate(ims):
    sheet.paste(im, (0, i * (h + 6)))
sheet.save(out, quality=88)
