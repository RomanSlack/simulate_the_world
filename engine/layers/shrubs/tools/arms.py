"""One crop of several plant_sun.sh arms in a grid of two columns: arms.py DIR OUT.jpg POSE x,y,w,h ARMS"""
import sys
from PIL import Image
d, out, n = sys.argv[1:4]
x, y, w, h = map(int, sys.argv[4].split(","))
arms = sys.argv[5].split(",")
W = Image.new("RGB", (2 * w + 6, (len(arms) + 1) // 2 * (h + 6)))
for i, a in enumerate(arms):
    W.paste(Image.open(f"{d}/{n}-{a}.jpg").crop((x, y, x + w, y + h)), ((i % 2) * (w + 6), i // 2 * (h + 6)))
W.save(out, quality=88)
