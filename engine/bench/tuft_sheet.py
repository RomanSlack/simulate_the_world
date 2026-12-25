"""Before above after at one crop, labelled (runs on the pod): tuft_sheet.py OLD NEW OUT x,y,w,h [scale]"""
import sys
from PIL import Image, ImageDraw
import numpy as np

old, new, out, box = sys.argv[1:5]
x, y, w, h = map(int, box.split(","))
k = float(sys.argv[5]) if len(sys.argv) > 5 else 1
ims = [Image.open(p).convert("RGB") for p in (old, new)]
sheet = Image.new("RGB", (int(w * k), int(2 * h * k) + 6))
for i, (im, name) in enumerate(zip(ims, ("before: single blades", "after: tussock library"))):
    c = im.crop((x, y, x + w, y + h)).resize((int(w * k), int(h * k)), Image.LANCZOS)
    ImageDraw.Draw(c).text((8, 6), name, fill="white", stroke_width=2, stroke_fill="black")
    sheet.paste(c, (0, i * (int(h * k) + 6)))
sheet.save(out, quality=88)
# mean colour by rows (linear), to look for a level change
for im, name in zip(ims, ("old", "new")):
    a = (np.asarray(im) / 255.0) ** 2.2
    n = a.shape[0]
    print(name, " ".join("%d:(%s)" % (r, ",".join("%.3f" % v for v in a[r : r + n // 18].mean((0, 1)))) for r in range(n // 2, n, n // 18)))
