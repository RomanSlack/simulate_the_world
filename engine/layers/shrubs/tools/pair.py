"""Before and after crops of plant_sun.sh images on the pod: pair.py DIR OUT.jpg pose:x,y,w,h ..."""
import sys
from PIL import Image
d, out, rows = sys.argv[1], sys.argv[2], []
for a in sys.argv[3:]:
    n, b = a.split(":"); x, y, w, h = map(int, b.split(","))
    ims = [Image.open(f"{d}/{n}-{k}.jpg").crop((x, y, x + w, y + h)) for k in (0, 1)]
    r = Image.new("RGB", (2 * w + 6, h)); r.paste(ims[0], (0, 0)); r.paste(ims[1], (w + 6, 0)); rows.append(r)
W = Image.new("RGB", (max(r.width for r in rows), sum(r.height + 6 for r in rows))); y = 0
for r in rows: W.paste(r, (0, y)); y += r.height + 6
W.save(out, quality=88)
