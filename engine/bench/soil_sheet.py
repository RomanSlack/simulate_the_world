"""Stack crops of the same view from several folders, and print their mean linear colour.
python3 bench/soil_sheet.py OUT.jpg VIEW x0,y0,x1,y1 DIR..."""
import sys
import numpy as np
from PIL import Image
out, view, box, dirs = sys.argv[1], sys.argv[2], tuple(map(int, sys.argv[3].split(","))), sys.argv[4:]
ims = [Image.open(f"{d}/{view}.jpg").convert("RGB").crop(box) for d in dirs]
s = Image.new("RGB", (ims[0].width, sum(i.height + 6 for i in ims)))
y = 0
for d, i in zip(dirs, ims):
    s.paste(i, (0, y)); y += i.height + 6
    print(view, d, ((np.asarray(i, float) / 255) ** 2.2).mean((0, 1)).round(4))
s.save(out, quality=90)
