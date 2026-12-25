"""End-to-end landform test, step 1: draws the windows and hides the survey.

    python prep.py V4_DIR COP_DIR NLCD.tif OUT_DIR

The rule below was fixed before any result was seen. No window is dropped afterwards.
- Candidates: 1 km UTM squares of the v4 lidar area with (E_km + N_km) % 3 == 0 (the "test" squares of
  landform_stats.py), window 16 x 16 level-18 cells (about 550 m) in the middle, moved by up to 100 m by hash,
  level-23 pages (1.1 m, made from 1 m lidar) under all of it and 4 cells around.
- Zones by the mean height and slope of the level-18 means: front 1300 to 1650 m and 2 degrees or more,
  foothills 1650 to 2300 m and 8 degrees or more, high 2300 m and more.
- In each zone the 4 candidates with the smallest sha256 of "SEED:E:N".
Start A: the lidar's level-18 means (about 34 m). Start B: Copernicus GLO-30 as build_pages.py samples it.
Both as heights on level 19 (17 m) over all the ground the drainage needs.
"""
import hashlib
import json
import os
import sys
from pathlib import Path

import numpy as np
import tifffile
from scipy import ndimage

SEED, PER_ZONE = 20261225, 4
SPLIT = os.environ.get("E2E_SPLIT", "test")  # "fit": squares to choose on, never the headline
W18, PAD18 = 16, 4  # window and margin, level-18 cells
FACE, SEA = 4, -17.1  # SEA: fields.rs' geoid


def uv_to_st(u): return np.where(u >= 0, 0.5 * np.sqrt(1 + 3 * np.abs(u)), 1 - 0.5 * np.sqrt(1 + 3 * np.abs(u)))
def st_to_uv(s): return np.where(s >= .5, (4 * s * s - 1) / 3, (1 - 4 * (1 - s) ** 2) / 3)


def cell_latlon(level, i, j):
    n = float(1 << level)
    u, v = st_to_uv((np.asarray(i, float) + .5) / n), st_to_uv((np.asarray(j, float) + .5) / n)
    x, y, z = v, -np.ones_like(u), -u
    return np.degrees(np.arctan2(z, np.hypot(x, y))), np.degrees(np.arctan2(y, x))


def latlon_to_cell(level, lat, lon):
    la, lo = np.radians(lat), np.radians(lon)
    x, y, z = np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)
    return uv_to_st(z / y) * (1 << level), uv_to_st(-x / y) * (1 << level)


def utm_to_latlon(e, n):
    """UTM zone 12 N, GRS80, Krueger's series (under a millimetre)."""
    f = 1 / 298.257222101
    t = f / (2 - f)
    a = 6378137 / (1 + t) * (1 + t * t / 4 + t ** 4 / 64)
    b = [t / 2 - 2 * t**2 / 3 + 37 * t**3 / 96, t**2 / 48 + t**3 / 15, 17 * t**3 / 480]
    d = [2 * t - 2 * t**2 / 3 - 2 * t**3, 7 * t**2 / 3 - 8 * t**3 / 5, 56 * t**3 / 15]
    xi, et = n / (.9996 * a), (e - 5e5) / (.9996 * a)
    x = xi - sum(b[k] * np.sin(2 * (k + 1) * xi) * np.cosh(2 * (k + 1) * et) for k in range(3))
    y = et - sum(b[k] * np.cos(2 * (k + 1) * xi) * np.sinh(2 * (k + 1) * et) for k in range(3))
    c = np.arcsin(np.sin(x) / np.cosh(y))
    return np.degrees(c + sum(d[k] * np.sin(2 * (k + 1) * c) for k in range(3))), -111 + np.degrees(np.arctan2(np.sinh(y), np.cos(x)))


def albers(lat, lon):
    """EPSG:5070, the grid of the land cover map."""
    e2 = 0.00669438002290
    e = np.sqrt(e2)
    q = lambda p: (1 - e2) * (np.sin(p) / (1 - e2 * np.sin(p) ** 2) - np.log((1 - e * np.sin(p)) / (1 + e * np.sin(p))) / (2 * e))
    m = lambda p: np.cos(p) / np.sqrt(1 - e2 * np.sin(p) ** 2)
    p1, p2, p0 = np.radians([29.5, 45.5, 23.0])
    k = (m(p1) ** 2 - m(p2) ** 2) / (q(p2) - q(p1))
    c = m(p1) ** 2 + k * q(p1)
    r = lambda p: 6378137 * np.sqrt(c - k * q(p)) / k
    th = k * np.radians(lon + 96)
    return r(np.radians(lat)) * np.sin(th), r(p0) - r(np.radians(lat)) * np.cos(th)


class Level:
    def __init__(self, path):
        head = np.fromfile(path, "<u4", 5)
        self.level, n = int(head[2]), int(head[3])
        self.dir = np.fromfile(path, np.dtype([("f", "<u4"), ("i", "<u4"), ("j", "<u4"), ("o", "<f4"), ("s", "<f4"), ("lo", "<f4"), ("hi", "<f4")]), n, offset=20)
        self.at = {(int(d["i"]), int(d["j"])): k for k, d in enumerate(self.dir) if d["f"] == FACE}
        self.q = np.memmap(path, "<u2", "r", offset=20 + 28 * n, shape=(n, 68, 68))

    def grid(self, i0, j0, ni, nj):
        """Cell heights, rows along j; NaN where there is no page."""
        out = np.full((nj, ni), np.nan, np.float32)
        for pj in range(j0 // 64, (j0 + nj - 1) // 64 + 1):
            for pi in range(i0 // 64, (i0 + ni - 1) // 64 + 1):
                k = self.at.get((pi, pj))
                if k is None:
                    continue
                d = self.dir[k]
                p = np.asarray(self.q[k, 2:66, 2:66]).astype(np.float64) * float(d["s"]) + float(d["o"])
                a0, b0 = max(pi * 64, i0), max(pj * 64, j0)
                a1, b1 = min(pi * 64 + 64, i0 + ni), min(pj * 64 + 64, j0 + nj)
                out[b0 - j0:b1 - j0, a0 - i0:a1 - i0] = p[b0 - pj * 64:b1 - pj * 64, a0 - pi * 64:a1 - pi * 64]
        return out


def up2(c):
    """Level-18 cells (one more on every side than wanted) to level 19 by Catmull-Rom."""
    def w(t): return .5 * np.array([-t**3 + 2 * t * t - t, 3 * t**3 - 5 * t * t + 2, -3 * t**3 + 4 * t * t + t, t**3 - t * t])
    for _ in range(2):
        n = c.shape[0] - 4
        o = np.empty((2 * n, c.shape[1]), np.float64)
        o[0::2] = sum(w(.75)[k] * c[k:k + n] for k in range(4))
        o[1::2] = sum(w(.25)[k] * c[k + 1:k + 1 + n] for k in range(4))
        c = o.T
    return c


def metric18(i, j):
    (a0, a1), (b0, b1) = cell_latlon(18, np.array([i - .5, i + .5]), j), cell_latlon(18, i, np.array([j - .5, j + .5]))
    my, mx = 111050.0, 111320.0 * np.cos(np.radians(a0[0])) * 1.0014
    return np.array([[(a1[1] - a1[0]) * mx, (a0[1] - a0[0]) * my], [(b1[1] - b1[0]) * mx, (b0[1] - b0[0]) * my]])


def main():
    v4, cop, nlcd, out = map(Path, sys.argv[1:5])
    out.mkdir(parents=True, exist_ok=True)
    l18, l19, l23 = (Level(v4 / f"L{k}.pages") for k in (18, 19, 23))
    zones = {"front": [], "foothills": [], "high": []}
    for e in range(390, 450):
        for n in range(4470, 4530):
            if ((e + n) % 3 == 0) != (SPLIT == "test"):
                continue
            h = hashlib.sha256(f"{SEED}:{e}:{n}".encode()).hexdigest()
            jit = [(int(h[k:k + 4], 16) / 65535 - .5) * 200 for k in (0, 4)]
            i, j = latlon_to_cell(18, *utm_to_latlon(e * 1000 + 500 + jit[0], n * 1000 + 500 + jit[1]))
            i, j = int(i) - W18 // 2, int(j) - W18 // 2
            a, b, m = i - PAD18, j - PAD18, W18 + 2 * PAD18
            if not all((p, q) in l23.at for p in range(a // 2, (a + m - 1) // 2 + 1) for q in range(b // 2, (b + m - 1) // 2 + 1)):
                continue
            z = l18.grid(i, j, W18, W18).astype(float)
            g = np.gradient(z)
            inv = np.linalg.inv(metric18(i + W18 / 2, j + W18 / 2))
            ge, gn = inv[0, 0] * g[1] + inv[0, 1] * g[0], inv[1, 0] * g[1] + inv[1, 1] * g[0]
            sl, el = np.degrees(np.arctan(np.hypot(ge, gn))).mean(), z.mean() - SEA
            zone = "high" if el >= 2300 else "foothills" if el >= 1650 and sl >= 8 else "front" if 1300 <= el < 1650 and sl >= 2 else None
            if zone:
                zones[zone].append(dict(key=h, zone=zone, e=e, n=n, i=i, j=j, elev=round(el, 1), slope=round(float(sl), 1)))
    print({k: len(v) for k, v in zones.items()}, "candidates")
    first = [sorted(z, key=lambda w: w["key"])[:PER_ZONE] for z in zones.values()]
    wins = [w for turn in zip(*first) for w in turn]  # zone by zone in turn, so an unfinished run covers all three

    # level-19 ground for all drainage tiles the windows touch, on whole level-18 cells
    lo = [min(w[k] for w in wins) * 2 - 1100 & ~1 for k in "ij"]
    hi = [(max(w[k] for w in wins) + W18) * 2 + 1101 & ~1 for k in "ij"]
    # whole tiles: fields.rs routes tiles of 512 cells with 512 around, and blends over 32
    lo = [min(l, (min(w[k] for w in wins) * 2 - 48) // 512 * 512 - 512) & ~1 for l, k in zip(lo, "ij")]
    hi = [max(h, ((max(w[k] for w in wins) + W18) * 2 + 48) // 512 * 512 + 1024) for h, k in zip(hi, "ij")]
    ni, nj = hi[0] - lo[0], hi[1] - lo[1]
    print("level-19 raster", ni, nj)
    c = l18.grid(lo[0] // 2 - 2, lo[1] // 2 - 2, ni // 2 + 4, nj // 2 + 4).astype(np.float64)
    assert np.isfinite(c).all(), "level-18 pages missing"
    a = up2(c).astype("<f4")
    assert a.shape == (nj, ni)
    mos = np.vstack([np.hstack([tifffile.imread(cop / f"cop_N{la}_00_W{lo_}.tif") for lo_ in (113, 112)]) for la in (41, 40)]).astype(np.float32)
    coef = ndimage.spline_filter(mos, 3, np.float32)
    b = np.empty((nj, ni), "<f4")
    for r in range(0, nj, 256):
        ii, jj = np.meshgrid(np.arange(lo[0], hi[0]), np.arange(lo[1] + r, min(lo[1] + r + 256, hi[1])))
        lat, lon = cell_latlon(19, ii, jj)
        rr = (42 - (lat - .6 / 110950)) * 3600
        cc = (lon - 2.1 / (111320 * np.cos(np.radians(lat))) + 113) * 3600
        h = ndimage.map_coordinates(coef, [rr, cc], order=3, prefilter=False, mode="nearest") - 1.2 + SEA
        ok = (rr >= 0) & (rr < 7200) & (cc >= 0) & (cc < 7200)
        b[r:r + 256] = np.where(ok, h, a[r:r + 256])
    a.tofile(out / "startA.f32")
    b.tofile(out / "startB.f32")

    lc = tifffile.imread(nlcd)
    n23 = (W18 + 2 * PAD18) * 32
    truth = np.empty((len(wins), n23, n23), "<f4")
    for k, w in enumerate(wins):
        truth[k] = l23.grid((w["i"] - PAD18) * 32, (w["j"] - PAD18) * 32, n23, n23)
        ii, jj = np.meshgrid(w["i"] + np.arange(W18), w["j"] + np.arange(W18))
        x, y = albers(*cell_latlon(18, ii, jj))
        r, q = ((2098095 - y) / 30).astype(int), ((x + 1360425) / 30).astype(int)
        ok = (r >= 0) & (r < lc.shape[0]) & (q >= 0) & (q < lc.shape[1])
        cls = np.where(ok, lc[np.clip(r, 0, lc.shape[0] - 1), np.clip(q, 0, lc.shape[1] - 1)], 0)
        w["forest"], w["built"] = (round(float(v.mean()), 2) for v in (np.isin(cls, (41, 42, 43)), np.isin(cls, (21, 22, 23, 24))))
        w["metric"] = metric18(w["i"] + W18 / 2, w["j"] + W18 / 2).tolist()
        np.isin(cls, (41, 42, 43)).astype("u1").tofile(out / f"forest{k}.u1")
        w.pop("key")
        print(k, w)
    assert np.isfinite(truth).all()
    truth.tofile(out / "truth.f32")
    json.dump(dict(seed=SEED, lo=lo, ni=ni, nj=nj, w18=W18, pad18=PAD18, windows=wins), open(out / "windows.json", "w"), indent=1)
    with open(out / "windows.txt", "w") as f:
        f.write(f"{lo[0]} {lo[1]} {ni} {nj} {W18} {PAD18}\n" + "".join(f"{w['i']} {w['j']}\n" for w in wins))


main()
