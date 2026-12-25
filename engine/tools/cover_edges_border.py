"""80 to 20% width of the borders of each cover class, with scout-coverpattern's own border().
  cd DIR_WITH_PACKS; python cover_edges_border.py
"""
import sys; sys.path.insert(0, ".")
from lib import *
for w in ("olympus", "redbutte"):
    o = load(w); v = o.ok & (o.l18 > 45); bare = o.n18 < 0.10; rock = bare & (o.rough > 0.25)
    med = lambda m: N.median_filter(m.astype("u1"), 3) > 0
    for n, m in (("bare", bare), ("rough bare", rock), ):
        print(w, n, flush=True) or print( round(float(m[v].mean()), 3), border(med(m), v, n=2500), "strip 1 m:", border(med(m), v, n=2500, strip=0))
