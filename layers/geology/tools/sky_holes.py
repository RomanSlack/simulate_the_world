"""geology-0014: holes in the terrain (sky showing through faces or between clusters) in a
no-albedo render (`--no-albedo --no-forest --no-rock`, grey terrain): sky pixels (b - r > 40 and g - r > 18 codes; blue over red
by more than 25 codes) in connected pieces that do not touch the frame's top row, i.e. sky seen
below terrain.
  python layers/geology/tools/sky_holes.py RENDER.ppm [RENDER2.ppm ...]"""
import sys

import numpy as np
from PIL import Image
from scipy import ndimage

for p in sys.argv[1:]:
    a = np.asarray(Image.open(p).convert("RGB")).astype(int)
    sky = ((a[..., 2] - a[..., 0]) > 40) & ((a[..., 1] - a[..., 0]) > 18)  # sky b-r 52, g-r 27 at vv001; sky-lit shade b-r 29, g-r 11
    lab, n = ndimage.label(sky)
    top = set(np.unique(lab[0])) - {0}
    holes = sky & ~np.isin(lab, list(top))
    k = int(holes.sum())
    print(f"{p}: sky-through-terrain px {k} in {len(set(np.unique(lab[holes])))} pieces ({k / (~sky).sum():.6f} of terrain px)")
