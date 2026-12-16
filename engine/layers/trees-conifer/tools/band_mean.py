"""Linear-light mean of the mountain band in two stills of one view (rule-4 check).

Usage: band_mean.py BASE.ppm TEST.ppm [ROW0 ROW1]. The band is the rows ROW0..ROW1 (default
the owner view's range, 300..570 at 1920x1080) where BASE is not sky (sky: blue clearly above
red and bright) and the two stills differ (the stand only touches the forest; unchanged pixels
are terrain the stand does not draw, counted separately)."""
import sys
import numpy as np
from PIL import Image

def lin(u8):
    c = u8 / 255.0
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)

a = np.asarray(Image.open(sys.argv[1]).convert('RGB')).astype(float)
b = np.asarray(Image.open(sys.argv[2]).convert('RGB')).astype(float)
r0, r1 = (int(sys.argv[3]), int(sys.argv[4])) if len(sys.argv) > 4 else (300, 570)
band = np.zeros(a.shape[:2], bool)
band[r0:r1] = True
sky = (a[..., 2] > a[..., 0] + 25) & (a.sum(-1) > 450)
band &= ~sky
touched = band & (np.abs(a - b).sum(-1) > 3)
la, lb = lin(a), lin(b)
for name, m in [('band', band), ('touched', touched)]:
    ma, mb = la[m].mean(0), lb[m].mean(0)
    print(f"{name}: px {m.sum()} base lin {np.round(ma, 4)} test lin {np.round(mb, 4)} ratio {np.round(mb / ma, 3)}")
