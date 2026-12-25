"""CPU trial of two cures for the survey's pleats (cloth-folds): numbers only, nothing is written into pages.

    python cloth_folds_cure.py PAGES_V4 ROCK_DIR

1. wasatch_rock.py's --flatten step as it is, with wider --calm. 2. A blur of the rock along its own strike.
"""
import sys
from pathlib import Path

import numpy as np
from pyproj import Transformer
from scipy.ndimage import gaussian_filter as G
from scipy.ndimage import map_coordinates

import cloth_folds as c

c.DX = 1.016  # m, a level 23 cell here


def strike_blur(h, st, sigma, share):
    """Take `share` of the relief that changes along the strike within `sigma` metres off."""
    r, a, ws = h - G(h, 20), 0 * h, 0
    j, i = np.indices(h.shape).astype(float)
    for k in np.arange(-2.5, 2.51, .25):
        w, d = np.exp(-k * k / 2), k * sigma / c.DX
        a += w * map_coordinates(r, [j - d * st[1], i + d * st[0]], order=1, mode="nearest")
        ws += w
    return h + share * (a / ws - r)


e0, n0 = Transformer.from_crs(4326, 32612, always_xy=True).transform(c.EYE[1], c.EYE[0])
rock = c.bh.Pages(next(Path(sys.argv[2]).glob("*18.pages")), True)
for east in (0, 900):
    E, N = np.meshgrid(e0 - 60 + east + np.arange(1090) * c.DX, n0 + 420 - np.arange(830) * c.DX)
    h = c.sample(Path(sys.argv[1]), 23, E, N)[0]
    gy, gx = np.gradient(G(h, 7), c.DX)
    sl = np.hypot(gx, gy)
    rough = G(np.sqrt(G((h - G(h, 5)) ** 2, 12)) / np.hypot(1, sl), 8)  # as wasatch_rock.py
    s, t = c.bh.face4(E, N)
    i, j = np.floor(s * 2 ** 18).astype(int), np.floor(t * 2 ** 18).astype(int)
    g = rock.cells(i.min(), j.min(), int(np.ptp(i)) + 1, int(np.ptp(j)) + 1)
    m = ((np.nan_to_num(g).astype(np.uint32) & 255)[j - j.min(), i - i.min()] / 255 > .85) & (sl > .78)
    if not east:
        m &= (np.hypot(E - e0, N - n0) < 1000) & (E > e0 + 80)
    m[:40] = m[-40:] = m[:, :40] = m[:, -40:] = False
    gy, gx = np.gradient(G(h, 20), c.DX)
    q = np.hypot(gx, gy)
    st = (gy / q, gx / q, np.sqrt(1 + q * q))

    def show(name, z):
        n = c.numbers(z, c.DX, m, st)
        print(f"{east:4d} {name:24s} moved {(z - h)[m].std():.2f} m", {w: (round(100 * v["relief"], 1), round(v["streak"], 2), round(v["turn"], 1)) for w, v in n.items() if w > 1}, flush=True)

    show("pages", h)
    for calm in (.8, 1.2, 1.6, 99):
        x = np.clip((rough - calm) / .4, 0, 1)
        show(f"flatten .8, calm {calm}", h - .8 * (1 - x * x * (3 - 2 * x)) * np.clip(h - G(h, 10), -2.5, 2.5))
    for sigma in (3, 6, 12):
        show(f"strike blur {sigma} m x .8", strike_blur(h, st, sigma, .8))
