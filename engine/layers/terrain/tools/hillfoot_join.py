"""Is the foot of a slope sharper in the coarse height level than in 1 m lidar? (lane form-hillfoot)

    python hillfoot_join.py OUT_DIR GLO30.tif LIDAR.tif...     one JSON line per foot, profiles, a picture
    python hillfoot_join.py --summary OUT_DIR...

A foot is chosen without looking at its curvature: over 20 to 80 m up the fall the ground is steeper than
20 degrees, over 20 to 80 m down the fall gentler than 10, and the fall keeps its direction 60 m to either
side (so no gully mouths). Its swath profile (20 m wide, 180 m long) is fitted with two straight slopes
joined by a parabola of length W: W = 0 is a crease. The same positions are read from
  L19  18 m block means of the lidar, Catmull-Rom between them, as the engine draws a page of level 19
  L18  36 m block means, the same
  GLO  Copernicus GLO-30, cubic spline to 18 m cells, Catmull-Rom: what lies outside the lidar (build_pages.py)
Split as in landform_stats.py: (E_km + N_km) % 3 == 0 is "test".
"""
import json
import sys
from pathlib import Path

import numpy as np
import tifffile
from PIL import Image
from scipy import ndimage

B = 18  # metres per level-19 cell (17.6 m mean)
X = np.arange(-90, 91.0)
LAT = np.arange(-10, 11.0)
W = np.arange(0, 164, 4.0)
X0 = np.arange(-40, 41, 2.0)


def cr(g, x, y):
    """Catmull-Rom of the cell-centre samples g at cell coordinates x, y (0 = first centre)."""
    def w(t):
        return np.stack([((2 - t) * t - 1) * t / 2, ((3 * t - 5) * t * t + 2) / 2,
                         ((4 - 3 * t) * t + 1) * t / 2, (t - 1) * t * t / 2])
    i, j = np.floor(x).astype(int), np.floor(y).astype(int)
    wx, wy = w(x - i), w(y - j)
    return sum(wy[b] * wx[a] * g[j + b - 1, i + a - 1] for a in range(4) for b in range(4))


def blocks(h, b):
    k, m = h.shape[0] // b, h.shape[1] // b
    return h[:k * b, :m * b].reshape(k, b, m, b).mean((1, 3), dtype=np.float64)


def lonlat(e, n):
    """UTM 12 N to degrees (Krueger series, third order: under 1 cm here)."""
    f = 1 / 298.257222101
    m = f / (2 - f)
    A = 6378137.0 / (1 + m) * (1 + m * m / 4)
    xi, et = n / (0.9996 * A), (e - 5e5) / (0.9996 * A)
    for k, b in enumerate([m / 2 - 2 * m**2 / 3 + 37 * m**3 / 96, m**2 / 48 + m**3 / 15, 17 * m**3 / 480], 1):
        if k == 1:
            x, y = xi, et
        x = x - b * np.sin(2 * k * xi) * np.cosh(2 * k * et)
        y = y - b * np.cos(2 * k * xi) * np.sinh(2 * k * et)
    c = np.arcsin(np.sin(x) / np.cosh(y))
    lat = c + sum(d * np.sin(2 * k * c) for k, d in enumerate([2 * m - 2 * m**2 / 3 - 2 * m**3, 7 * m**2 / 3 - 8 * m**3 / 5, 56 * m**3 / 15], 1))
    return -111 + np.degrees(np.arctan2(np.sinh(y), np.cos(x))), np.degrees(lat)


def basis():
    """Unit vectors: the join of length W at X0 with offset and tilt taken out."""
    L = np.linalg.qr(np.c_[np.ones(X.size), X])[0]
    q = []
    for w in W:
        for x0 in X0:
            u = X - x0
            r = np.maximum(u, 0) if w == 0 else np.where(u > w / 2, u, np.where(u < -w / 2, 0, (u + w / 2) ** 2 / (2 * w)))
            r = r - L @ (L.T @ r)
            q.append(r / np.linalg.norm(r))
    return L, np.array(q)


L, Q = basis()


def fit(p):
    """(W, X0, rms misfit) of the best concave join for profiles p (n, 181)."""
    r = p - p @ L @ L.T
    a = r @ Q.T
    a[a < 0] = 0
    k = a.argmax(1)
    e = np.maximum((r * r).sum(1) - a.max(1) ** 2, 0)
    return W[k // X0.size], X0[k % X0.size], np.sqrt(e / X.size)


def bend(p):
    """Sharpest easing of the slope over 10 m within 40 m of the middle, degrees."""
    s = np.degrees(np.arctan((p[:, 10:] - p[:, :-10]) / 10))  # slope over 10 m centred on X[5:-5]
    d = s[:, 10:] - s[:, :-10]
    return d[:, 40:-40].max(1)


def feet(h):
    b = 8
    g = blocks(h, b)
    ok = ndimage.minimum_filter(np.isfinite(g), 51, mode="constant")
    s = ndimage.gaussian_filter(np.where(np.isfinite(g), g, np.nanmean(g)), 3)
    gy, gx = np.gradient(s, b)
    m = np.hypot(gx, gy) + 1e-9
    dx, dy = -gx / m, -gy / m
    y, x = np.indices(g.shape, float)
    at = lambda f, t, u=0.0: ndimage.map_coordinates(f, [y + (t * dy + u * dx) / b, x + (t * dx - u * dy) / b], order=1, mode="nearest")
    raw = np.where(np.isfinite(g), g, 0)
    up, dn = (at(raw, -80) - at(raw, -20)) / 60, (at(raw, 20) - at(raw, 80)) / 60
    side = np.minimum(*(at(dx, 0, u) * dx + at(dy, 0, u) * dy for u in (-60, 60)))
    c = ok & (up > np.tan(np.radians(20))) & (dn < np.tan(np.radians(10))) & (dn > -0.02) & (side > 0.9)
    v, u = np.nonzero(c)
    o = np.random.default_rng(42).permutation(v.size)
    keep = np.empty((0, 2))
    for k in o:  # random order, so sharp feet are not preferred
        q = np.array([u[k], v[k]], float)
        if keep.shape[0] == 0 or ((keep - q) ** 2).sum(1).min() > (120 / b) ** 2:
            keep = np.vstack([keep, q])
        if keep.shape[0] >= 400:
            break
    i, j = keep[:, 0].astype(int), keep[:, 1].astype(int)
    return (keep + .5) * b - .5, np.c_[dx[j, i], dy[j, i]], np.degrees(np.arctan(np.c_[up[j, i], dn[j, i]]))


def swath(f, c, d):
    x = c[:, None, None, 0] + X[:, None] * d[:, None, None, 0] - LAT * d[:, None, None, 1]
    y = c[:, None, None, 1] + X[:, None] * d[:, None, None, 1] + LAT * d[:, None, None, 0]
    return f(x, y).mean(2)


def coarse(h, b):
    g = blocks(h, b)
    return lambda x, y: cr(g, (x + .5) / b - .5, (y + .5) / b - .5)


def control():
    """Ideal feet of known W, 30 degrees to 4, any direction and grid phase, through the same path."""
    rng, n = np.random.default_rng(7), 432
    yy, xx = np.indices((n, n), float)
    for w in (0, 10, 20, 40, 60, 80, 120):
        out = []
        for _ in range(24):
            a, c = rng.uniform(0, 2 * np.pi), n / 2 + rng.uniform(-18, 18, 2)
            u = (xx - c[0]) * np.cos(a) + (yy - c[1]) * np.sin(a)
            r = np.maximum(u, 0) if w == 0 else np.where(u > w / 2, u, np.where(u < -w / 2, 0, (u + w / 2) ** 2 / (2 * w)))
            h = -np.tan(np.radians(30)) * u + (np.tan(np.radians(30)) - np.tan(np.radians(4))) * r
            d = np.array([[np.cos(a), np.sin(a)]])
            t = lambda x, y: ndimage.map_coordinates(h, [y, x], order=1)
            P = [swath(f, c[None], d) for f in (t, coarse(h, B), coarse(h, 2 * B))]
            out.append([v for p in P for v in (fit(p)[0][0], bend(p)[0])])
        o = np.median(out, 0)
        print(f"control W {w:3d}: fitted W lidar/L19/L18 {o[0]:.0f}/{o[2]:.0f}/{o[4]:.0f}  bend {o[1]:.1f}/{o[3]:.1f}/{o[5]:.1f} deg", flush=True)


def shade(z):
    gy, gx = np.gradient(z)
    s = (0.5 * gx + 0.5 * gy + 0.707) / np.sqrt(1 + gx * gx + gy * gy)
    return np.uint8(255 * np.clip(s, 0, 1))


def main(out, glo, tiles):
    out = Path(out)
    control()
    with tifffile.TiffFile(glo) as t:
        p = t.pages[0]
        G, gs, gt = p.asarray().astype(np.float64), p.tags["ModelPixelScaleTag"].value, p.tags["ModelTiepointTag"].value
    rows, stack, pics = [], [], []
    for tile in tiles:
        with tifffile.TiffFile(tile) as t:
            p = t.pages[0]
            tie, h = p.tags["ModelTiepointTag"].value, p.asarray().astype(np.float32)
        h[(h < -500) | (h > 9000)] = np.nan
        c, d, s = feet(h)
        g = blocks(h, B)
        v, u = np.indices(g.shape, float)
        lon, lat = lonlat(tie[3] + (u + .5) * B - 2.1, tie[4] - (v + .5) * B - 0.6)
        gx, gy = (lon - gt[3]) / gs[0] - .5, (gt[4] - lat) / gs[1] - .5
        y0, x0 = max(int(gy.min()) - 8, 0), max(int(gx.min()) - 8, 0)
        cut = G[y0:int(gy.max()) + 9, x0:int(gx.max()) + 9]
        q = ndimage.map_coordinates(cut, [gy - y0, gx - x0], order=3, mode="nearest")
        F = [lambda x, y: ndimage.map_coordinates(h, [y, x], order=1), coarse(h, B), coarse(h, 2 * B),
             lambda x, y: cr(q, (x + .5) / B - .5, (y + .5) / B - .5)]
        P = [swath(f, c, d) for f in F]
        good = np.all([np.isfinite(p).all(1) for p in P], 0)
        P, c, d, s = [p[good] for p in P], c[good], d[good], s[good]
        fits, bends = [fit(p) for p in P], [bend(p) for p in P]
        e, n = tie[3] + c[:, 0], tie[4] - c[:, 1]
        for k in range(len(c)):
            rows.append(dict(tile=Path(tile).stem[11:17] + Path(tile).stem[-4:], e=int(e[k]), n=int(n[k]), split="test" if (int(e[k] // 1000) + int(n[k] // 1000)) % 3 == 0 else "fit",
                             up=round(s[k, 0], 1), dn=round(s[k, 1], 1), W=[int(f[0][k]) for f in fits], x0=[int(f[1][k]) for f in fits],
                             rms=[round(float(f[2][k]), 3) for f in fits], bend=[round(float(b[k]), 2) for b in bends]))
            stack.append([p[k] for p in P])
        for k in np.random.default_rng(5).permutation(len(c))[:2]:
            yy, xx = np.indices((240, 240)) - 120 + c[k][::-1, None, None]
            if min(yy.min(), xx.min()) > 80 and max(yy.max(), xx.max()) < min(h.shape) - 80:
                pics.append(np.hstack([shade(f(xx, yy)) for f in F]))
        print(Path(tile).stem, "feet", len(c), flush=True)
        with open(out / "feet.jsonl", "a") as f:
            f.writelines(json.dumps(r) + "\n" for r in rows[-len(c):] if len(c))
        np.save(out / "profiles.npy", np.array(stack, np.float32))
        Image.fromarray(np.vstack(pics)).save(out / "feet.jpg", quality=88)


def summary(dirs):
    R = [json.loads(l) for d in dirs for l in open(Path(d) / "feet.jsonl")]
    P = np.concatenate([np.load(Path(d) / "profiles.npy") for d in dirs])
    w, x0, b = (np.array([r[k] for r in R]) for k in ("W", "x0", "bend"))
    rms, sp, t = np.array([r["rms"][0] for r in R]), np.array([r["split"] for r in R]), np.array([r["tile"] for r in R])
    a = np.arange(-48, 49, 8)
    q = lambda v: "/".join(f"{u:.1f}" for u in np.quantile(v, [.25, .5, .75]))
    al, l = np.ones(len(R), bool), w[:, 0]
    sets = [("all", al)] + [(n, sp == n) for n in ("fit", "test")] + [(n, t == n) for n in np.unique(t)]
    sets += [("sharp, W < 20", l < 20), ("20 to 40", (l >= 20) & (l < 40)), ("smooth, W >= 40", l >= 40),
             ("smooth, test", (l >= 40) & (sp == "test")), ("smooth and clean (misfit < 0.3 m)", (l >= 40) & (rms < .3))]
    for n, m in sets:
        print(f"{n}: {m.sum()} feet; lidar W {q(l[m])} m, bend {q(b[m, 0])} deg")
        for k, c in ((1, "L19"), (2, "L18"), (3, "GLO")):
            # how much lower than coarse the lidar lies at its own foot, against the ground 48 m to both sides
            D = np.array([np.interp(a + o, X, u) for o, u in zip(x0[m, 0], P[m, 0] - P[m, k])])
            f = (D[:, 0] + D[:, -1]) / 2 - D[:, 5:8].mean(1)
            print(f"  {c} W {q(w[m, k])}  bend {q(b[m, k])}, ratio {np.median(b[m, k] / b[m, 0]):.2f}, sharper than lidar {np.mean(b[m, k] > b[m, 0]):.2f};"
                  f" W under half {np.mean(w[m, k] < l[m] / 2):.2f}, over double {np.mean(w[m, k] > 2 * l[m]):.2f};"
                  f" foot too high by mean {f.mean():.2f} +- {f.std() / len(f) ** .5:.2f}, median {np.median(f):.2f} m")


if __name__ == "__main__":
    if sys.argv[1] == "--summary":
        sys.exit(summary(sys.argv[2:]))
    main(sys.argv[1], sys.argv[2], sys.argv[3:])
