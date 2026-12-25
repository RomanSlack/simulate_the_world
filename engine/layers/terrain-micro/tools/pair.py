# pair.py OLD NEW OUT [x,y,w,h]: walks above, deposit below (runs on the pod)
import sys
from PIL import Image
i, j = (Image.open(p) for p in sys.argv[1:3])
if len(sys.argv) > 4:
    x, y, w, h = map(int, sys.argv[4].split(","))
    i, j = i.crop((x, y, x + w, y + h)), j.crop((x, y, x + w, y + h))
s = Image.new("RGB", (i.width, i.height * 2 + 6))
s.paste(i, (0, 0))
s.paste(j, (0, i.height + 6))
s.save(sys.argv[3], quality=88)
