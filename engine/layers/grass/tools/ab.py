#!/usr/bin/env python3
"""Crops of A over B at 100 % for a look: ab.py A B OUT x0,y0,x1,y1 (evaluation only)"""
import sys
from PIL import Image
a, b, o, c = sys.argv[1:5]; c = tuple(map(int, c.split(",")))
i, j = (Image.open(p).convert("RGB").crop(c) for p in (a, b))
w = Image.new("RGB", (i.width, i.height * 2 + 8)); w.paste(i, (0, 0)); w.paste(j, (0, i.height + 8)); w.save(o, quality=92)
