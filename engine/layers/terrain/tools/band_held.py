"""How much of each wavelength the finest height page already holds, measured (band-30-10).

    python band_held.py V4_PAGES_DIR UGRC_0P5M_DIR [threads]

Each quarter (500 m) of a 1 km tile of 0.5 m lidar is compared with the engine's surface there: the finest page, read
with the engine's Catmull-Rom. Power spectra (plane removed, Hann window) give per half octave of
wavelength:
  share    page power over lidar power (what is already drawn)
  coh      squared coherence (how much of it is the real thing and not noise or trees)
  lacks    sqrt(1 - share), clipped: the amplitude invented relief may have there
"""
import json
import struct
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

from landform_stats import load

SIDE, CELLS, BORDER = 68, 64, 2


def pages(path):
    head = np.fromfile(path, "<u4", 5)
    level, count = int(head[2]), int(head[3])
    d = np.fromfile(path, np.dtype([("k", "<u4", 3), ("off", "<f4"), ("scale", "<f4"), ("r", "<f4", 2)]), count, offset=20)
    q = np.memmap(path, "<u2", "r", 20 + 28 * count, (count, SIDE, SIDE))
    return level, {(int(a), int(b)): n for n, (f, a, b) in enumerate(d["k"]) if f == 4}, d, q


def utm_to_latlon(e, n):
    """UTM zone 12 north on GRS80 (Krueger series, better than a millimetre here)."""
    a, f = 6378137.0, 1 / 298.257222101
    t = f / (2 - f)
    big = a / (1 + t) * (1 + t**2 / 4 + t**4 / 64)
    b = [t / 2 - 2 * t**2 / 3 + 37 * t**3 / 96, t**2 / 48 + t**3 / 15, 17 * t**3 / 480]
    g = [2 * t - 2 * t**2 / 3 - 2 * t**3, 7 * t**2 / 3 - 8 * t**3 / 5, 56 * t**3 / 15]
    x, y = n / (0.9996 * big), (e - 500000.0) / (0.9996 * big)
    xp = x - sum(b[k] * np.sin(2 * (k + 1) * x) * np.cosh(2 * (k + 1) * y) for k in range(3))
    yp = y - sum(b[k] * np.cos(2 * (k + 1) * x) * np.sinh(2 * (k + 1) * y) for k in range(3))
    c = np.arcsin(np.sin(xp) / np.cosh(yp))
    return c + sum(g[k] * np.sin(2 * (k + 1) * c) for k in range(3)), np.radians(-111.0) + np.arctan2(np.sinh(yp), np.cos(xp))


def to_cell(level, lat, lon):
    x, y, z = np.cos(lat) * np.cos(lon), np.cos(lat) * np.sin(lon), np.sin(lat)
    st = lambda u: np.where(u >= 0, 0.5 * np.sqrt(1 + 3 * np.abs(u)), 1 - 0.5 * np.sqrt(1 + 3 * np.abs(u)))
    return st(z / y) * 2.0**level, st(-x / y) * 2.0**level


def surface(lev, ci, cj):
    """Heights of the engine's surface (Catmull-Rom of one page) at cell coordinates; nan without a page."""
    _, index, d, q = lev
    pi, pj = (ci // CELLS).astype(int), (cj // CELLS).astype(int)
    out = np.full(ci.shape, np.nan)
    w = lambda t: (.5 * (-t**3 + 2 * t * t - t), .5 * (3 * t**3 - 5 * t * t + 2), .5 * (-3 * t**3 + 4 * t * t + t), .5 * (t**3 - t * t))
    key = (pi * 2**32 + pj).ravel()
    order = np.argsort(key, kind="stable")
    ks, start = np.unique(key[order], return_index=True)
    ci, cj, flat = ci.ravel(), cj.ravel(), out.ravel()
    for k, m in zip(ks, np.split(order, start[1:])):
        a, b = int(k // 2**32), int(k % 2**32)
        n = index.get((a, b))
        if n is None:
            continue
        h = d["off"][n] + d["scale"][n] * q[n].astype(np.float64)
        x, y = ci[m] - a * CELLS + BORDER - .5, cj[m] - b * CELLS + BORDER - .5
        x0, y0 = np.floor(x).astype(int), np.floor(y).astype(int)
        wx, wy = w(x - x0), w(y - y0)
        flat[m] = sum(wy[j] * wx[i] * h[np.clip(y0 - 1 + j, 0, 67), np.clip(x0 - 1 + i, 0, 67)] for j in range(4) for i in range(4))
    return out


def spectra(h, p, dx):
    n = h.shape[0]
    y, x = (np.indices(h.shape) - (n - 1) / 2) / n
    han = np.outer(np.hanning(n), np.hanning(n))
    g = np.c_[x.ravel()[::7], y.ravel()[::7], np.ones(x.size)[::7]]
    f = []
    for z in (h, p):
        z = z - z.mean()
        c = np.linalg.lstsq(g, z.ravel()[::7], rcond=None)[0]
        f.append(np.fft.rfft2((z - c[0] * x - c[1] * y - c[2]) * han))
    k = np.hypot(np.fft.fftfreq(n, dx)[:, None], np.fft.rfftfreq(n, dx)[None])
    # the survey datums differ by about a metre: line the two up before asking for coherence
    cross = f[0] * np.conj(f[1])
    corr = np.fft.irfft2(np.where((k > 1 / 200) & (k < 1 / 8), cross / (np.abs(cross) + 1e-9), 0), s=h.shape)
    r, c = np.unravel_index(np.argmax(corr), corr.shape)
    r, c = (r + n // 2) % n - n // 2, (c + n // 2) % n - n // 2
    if max(abs(r), abs(c)) * dx < 12:
        cross = cross * np.exp(2j * np.pi * (np.fft.fftfreq(n)[:, None] * r + np.fft.rfftfreq(n)[None] * c))
    rows = []
    for o in np.arange(1.0, 8.01, .5):  # wavelength 2 to 256 m
        m = (k > 2 ** -(o + .25)) & (k <= 2 ** -(o - .25))
        hh, pp, hp = (np.abs(f[0][m]) ** 2).sum(), (np.abs(f[1][m]) ** 2).sum(), abs(cross[m].sum())
        rows.append((pp / hh, hp * hp / (hh * pp)))
    return np.array(rows), (r * dx, c * dx)


def one(args):
    """The four quarters of a tile. The split is landform_stats': by the 1 km square."""
    path, levels = args
    full, dx, e0, n0 = load(path)
    out, n = [], min(full.shape) // 4 * 2
    split = "test" if (int((e0 + 500) // 1000) + int((n0 - 500) // 1000)) % 3 == 0 else "fit"
    for r in (0, n):
        for c in (0, n):
            h = full[r:r + n, c:c + n]
            if h.shape != (n, n) or np.isnan(h).any():
                continue
            e, nn = np.meshgrid(e0 + (c + np.arange(n) + .5) * dx, n0 - (r + np.arange(n) + .5) * dx)
            lat, lon = utm_to_latlon(e, nn)
            finest = None
            for lev in levels:
                ci, cj = to_cell(lev[0], lat, lon)
                p = surface(lev, ci, cj)
                if not np.isfinite(p).all():
                    if np.isfinite(p).any():
                        break  # on the survey's rim
                    continue
                finest = finest or lev[0]
                area = abs((ci[0, 1] - ci[0, 0]) * (cj[1, 0] - cj[0, 0]) - (ci[1, 0] - ci[0, 0]) * (cj[0, 1] - cj[0, 0]))
                s, _ = spectra(h.astype(np.float64), p, dx)
                out.append(dict(tile=path.stem, at=[r, c], split=split, finest=finest, level=lev[0], cell=round(float(dx / np.sqrt(area)), 3),
                                share=[round(float(v), 4) for v in s[:, 0]], coh=[round(float(v), 4) for v in s[:, 1]]))
                if finest == 19:
                    break  # below the finest page nothing is left to learn
    return out


if __name__ == "__main__":
    root = Path(sys.argv[1])
    levels = [pages(root / f"L{v}.pages") for v in (23, 22, 21, 19)]
    tiles = [p for p in sorted(Path(sys.argv[2]).glob("*.tif")) if "quarry" not in p.name]
    rows = []
    with ThreadPoolExecutor(int(sys.argv[3]) if len(sys.argv) > 3 else 4) as pool:
        for out in pool.map(one, [(t, levels) for t in tiles]):
            for r in out:
                print(json.dumps(r), flush=True)
                rows.append(r)
    lam = 2 ** np.arange(1.0, 8.01, .5)
    print("wavelength m      " + " ".join(f"{v:5.1f}" for v in lam))
    for f, v in ((23, 23), (23, 22), (23, 21), (23, 19), (19, 19)):
        for what in ("fit", "test", "steep", "foothill", "fan", "valley"):
            sel = [r for r in rows if (r["finest"], r["level"]) == (f, v) and (what == r["split"] or what in r["tile"])]
            if not sel:
                continue
            print(f"finest L{f}, read L{v}, {what}: {len(sel)} windows of {len({r['tile'] for r in sel})} tiles, cell {np.mean([r['cell'] for r in sel]):.2f} m")
            for k in ("share", "coh"):
                print(f"  {k:15s} " + " ".join(f"{x:5.3f}" for x in np.median([r[k] for r in sel], 0)))
