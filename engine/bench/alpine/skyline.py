"""Photo skyline for the alpine basin bench (bench/alpine): per column, the first row from the top
below which RUN consecutive pixels are not sky. Sky is blue (B over R by 12 and G+B over 250 on
0-255) or white cloud (min channel over 190 and max - min under 40). bench/mountains' brightness-drop
finder stops at the bottom of a cumulus (white to blue is a drop), so it is not used here.
Columns whose skyline is within 4 rows of the top (the frame cuts the ridge) are dropped.
"""
import numpy as np
from PIL import Image
from scipy import ndimage

RUN = 12


def sky_mask(img):
    r, g, b = (img[..., k].astype(np.float32) for k in range(3))
    mx, mn = img.max(-1).astype(np.float32), img.min(-1).astype(np.float32)
    blue = (b > r + 12) & (g + b > 250)
    cloud = (mn > 190) & (mx - mn < 40)
    return ndimage.binary_opening(blue | cloud, np.ones((3, 3)))


def skyline(path, c0=0, c1=None, max_row=None):
    img = np.asarray(Image.open(path).convert("RGB"))
    H, W = img.shape[:2]
    c1 = W if c1 is None else min(c1, W)
    max_row = H if max_row is None else max_row
    sky = sky_mask(img)
    ns = ~sky
    # run length of non-sky downward from each row
    run = np.zeros_like(ns, dtype=np.int32)
    acc = np.zeros(W, np.int32)
    for y in range(H - 1, -1, -1):
        acc = np.where(ns[y], acc + 1, 0); run[y] = acc
    cols, rows = [], []
    for x in range(c0, c1):
        ys = np.nonzero(run[:, x] >= RUN)[0]
        if len(ys) and 4 < ys[0] < max_row:
            cols.append(x + 0.5); rows.append(float(ys[0]))
    return W, H, np.array(cols), np.array(rows), sky
