"""GLO-30 as the engine samples it against lidar averaged to the same level-19 cells (19 m).

    python glo_vs_lidar.py PAGES_DIR GLO30_N40_W112.tif OUT.npz

Truth: the v4 L19 pages that have L20 children, so pure lidar means (exact to 0.3%, band.py).
"""
import json, sys
import numpy as np, tifffile
from scipy import ndimage
from band import Pages, cells

PAGE = 64


def st_to_uv(s):
    return np.where(s >= .5, (4 * s * s - 1) / 3, (1 - 4 * (1 - s) ** 2) / 3)


def latlon(i, j, level=19):
    n = 2.0 ** level
    u, v = st_to_uv((np.asarray(i, float) + .5) / n), st_to_uv((np.asarray(j, float) + .5) / n)
    x, y, z = v, -np.ones_like(u), -u
    return np.degrees(np.arctan2(z, np.hypot(x, y))), np.degrees(np.arctan2(y, x))


def main(root, tif, out):
    P, F = Pages(root, 19), Pages(root, 20)
    full = {k for k in P.at if all((2 * k[0] + a, 2 * k[1] + b) in F.at for a in (0, 1) for b in (0, 1))}
    H = tifffile.imread(tif).astype(np.float32)
    coef = ndimage.spline_filter(H, order=3, output=np.float32)
    keys, T, G, ll = [], [], [], []
    for k in sorted(full):
        ii, jj = np.meshgrid(k[0] * PAGE + np.arange(PAGE), k[1] * PAGE + np.arange(PAGE))
        la, lo = latlon(ii, jj)
        r = (41.0 - (la - .6 / 110950)) * 3600
        c = (lo - 2.1 / (111320 * np.cos(np.radians(la))) + 112) * 3600
        if r.min() < 4 or c.min() < 4 or r.max() > 3595 or c.max() > 3595:
            continue
        n = P.at[k]
        T.append(P.dir["o"][n] + P.dir["s"][n] * P.q[n][2:-2, 2:-2].astype(np.float64))
        G.append(ndimage.map_coordinates(coef, [r, c], order=3, prefilter=False)); keys.append(k); ll.append((la.mean(), lo.mean()))
    np.savez(out, keys=np.array(keys), truth=np.array(T, np.float32), glo=np.array(G, np.float32), latlon=np.array(ll))
    print(len(keys), "pages")


if __name__ == "__main__":
    main(*sys.argv[1:])
