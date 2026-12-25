"""Choices for the band the survey loses between 4 m and 1 m (band-3-1). Needs band_handover.py beside it.

    python band_handover_fit.py PAGES_DIR ROCK_DIR LIDAR_05_DIR PART/PARTS OUT.npz

1. Hold-out: 0.5 m lidar averaged to 1.2 m cells, rebuilt with interpolating cubics of parameter a (Keys;
   a = -0.5 is Catmull-Rom): error in mm and height per half octave against the lidar it came from.
2. The real L23 pages: variance per half octave of page, lidar and each noise lattice, for the fit.
"""
import sys
from pathlib import Path

import numpy as np
from scipy import ndimage
import band_handover as bh


def keys(a, t):
    t = np.abs(t)
    return np.where(t < 1, ((a + 2) * t - (a + 3)) * t * t + 1, np.where(t < 2, a * (((t - 5) * t + 8) * t - 4), 0))


def rebuild(w, dx, cell, a):
    """Lidar to cells (area means by an integral image), then the cubic back at the lidar's points."""
    n = w.shape[0]
    m = int(n * dx / cell)
    S = np.zeros((n + 1, n + 1)); S[1:, 1:] = w.cumsum(0).cumsum(1)
    e = np.arange(m + 1) * cell / dx
    I = ndimage.map_coordinates(S, np.meshgrid(e, e, indexing="ij"), order=1)
    g = (I[1:, 1:] - I[:-1, 1:] - I[1:, :-1] + I[:-1, :-1]) / (cell / dx) ** 2
    x = (np.arange(n) + .5) * dx / cell - .5
    M = keys(a, x[:, None] - np.arange(m)[None])
    if a == 0:  # cubic spline through the samples
        return ndimage.map_coordinates(g, np.meshgrid(x, x, indexing="ij"), order=3, mode="nearest")
    return M @ g @ M.T


def main():
    pages, rock = bh.Pages(Path(sys.argv[1]) / "L23.pages"), bh.Pages(next(Path(sys.argv[2]).glob("*18.pages")), True)
    part, parts = map(int, sys.argv[4].split("/"))
    unit, rows = bh.noise_unit(), []
    waves = range(7, 12)
    for p in sorted(Path(sys.argv[3]).glob("*.tif"))[part::parts]:
        h, dx, e0, n0 = bh.load(p)
        if h.shape[0] * dx < 990:
            continue
        for q in range(9):
            e, n = e0 + 180 + 320 * (q % 3), n0 - 180 - 320 * (q // 3)
            w = bh.window(h, dx, e0, n0, e, n, 128)
            if w is None:
                continue
            w = w.astype(np.float64)
            k = w.shape[0]
            pw = lambda z: bh.bands(z, dx) ** 2
            c = slice(8, -8)
            ho = []
            for a in (-.5, -.75, -1., 0):
                r = rebuild(w, dx, 1.2, a)
                ho += [np.r_[1000 * np.std((r - w)[c, c]), pw(r[c, c]) / pw(w[c, c])]]
            E, N = np.meshgrid(e - 64 + (np.arange(k) + .5) * dx, n + 64 - (np.arange(k) + .5) * dx)
            got = bh.sample(pages, E, N)
            s, t = bh.face4(np.array([[e]]), np.array([[n]]))
            r = rock.cells(int(s[0, 0] * 2 ** 18) - 1, int(t[0, 0] * 2 ** 18) - 1, 4, 4)
            f = float(np.mean((r.astype(np.uint32) & 255) / 256)) if np.isfinite(r).all() else -1
            real = np.full((2 + len(waves), 7), np.nan)
            sl = float(np.median(np.hypot(*np.gradient(ndimage.uniform_filter(w, 8), dx))))
            if got is not None:
                z, slope, x, y, fin = got
                real[0], real[1] = pw(w), pw(z)
                for m, v in enumerate(waves):
                    real[2 + m] = pw(bh.refine(x, y, fin, slope, unit, [v]))
            split = (int(e // 1000) + int(n // 1000)) % 3 == 0
            rows.append(np.r_[split, f, sl, np.ravel(ho), real.ravel(), e, n])
    np.savez(sys.argv[5], r=np.array(rows))


if __name__ == "__main__":
    main()
