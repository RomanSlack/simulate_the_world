"""Roughness on both sides of the survey's end (L23, 1.2 m cells): what the engine draws against 0.5 m lidar.

    python band_handover.py PAGES_DIR ROCK_DIR LIDAR_05_DIR [out.jsonl [PART/PARTS]]

For 128 m windows of the 0.5 m tiles: the L23 pages through the engine's Catmull-Rom (src/height.rs), the
same plus its octaves (lattices of one data cell and down), and the lidar itself. RMS height per half
octave from a Hann-windowed 2D spectrum, wavelengths in metres. Only the noise's hash differs from the engine.
"""
import json
import struct
import sys
from pathlib import Path

import numba as nb
import numpy as np

sys.path.insert(0, str(Path(__file__).parent))
from landform_stats import load, slopes, window  # noqa: E402

EDGES = np.array([1.0, 2 ** .5, 2.0, 2 ** 1.5, 4.0, 2 ** 2.5, 8.0, 16.0])
A0, LAM0, BETA, RMS = 0.047, 1.41, 1.07, 0.305  # height.rs


def latlon(E, N, zone=12):
    """UTM to degrees (Krueger series, better than 1 mm here)."""
    f = 1 / 298.257223563
    n = f / (2 - f)
    A = 6378137 / (1 + n) * (1 + n ** 2 / 4 + n ** 4 / 64)
    b = [n / 2 - 2 * n ** 2 / 3 + 37 * n ** 3 / 96, n ** 2 / 48 + n ** 3 / 15, 17 * n ** 3 / 480]
    d = [2 * n - 2 * n ** 2 / 3 - 2 * n ** 3, 7 * n ** 2 / 3 - 8 * n ** 3 / 5, 56 * n ** 3 / 15]
    x, y = N / (0.9996 * A), (E - 5e5) / (0.9996 * A)
    xi, et = x.copy(), y.copy()
    for k, c in enumerate(b, 1):
        xi -= c * np.sin(2 * k * x) * np.cosh(2 * k * y)
        et -= c * np.cos(2 * k * x) * np.sinh(2 * k * y)
    chi = np.arcsin(np.sin(xi) / np.cosh(et))
    phi = chi + sum(c * np.sin(2 * k * chi) for k, c in enumerate(d, 1))
    return phi, np.radians(zone * 6 - 183) + np.arctan2(np.sinh(et), np.cos(xi))


def face4(E, N):
    """Fraction (0 to 1) along the axes of cube face 4."""
    la, lo = latlon(E, N)
    x, y, z = np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)
    st = lambda u: np.where(u >= 0, .5 * np.sqrt(1 + 3 * np.abs(u)), 1 - .5 * np.sqrt(1 + 3 * np.abs(u)))
    return st(z / y), st(-x / y)


class Pages:
    def __init__(self, path, rock=False):
        with open(path, "rb") as f:
            magic = f.read(8)
            self.level, n, side = struct.unpack("<III", f.read(12))
            if rock:
                k = np.frombuffer(f.read(12 * n), "<u4").reshape(n, 3)
                self.meta = None
            else:
                k = np.frombuffer(f.read(28 * n), np.dtype([("k", "<u4", 3), ("o", "<f4"), ("s", "<f4"), ("r", "V8")]))
                self.meta = np.c_[k["o"], k["s"]]
                k = k["k"]
            base = f.tell()
        self.magic, self.side = magic, side
        self.at = {(int(a), int(b)): q for q, (c, a, b) in enumerate(k) if c == 4}
        self.mm = np.memmap(path, "<u4" if rock else "<u2", "r", offset=base, shape=(n, side, side))

    def cells(self, i0, j0, w, h):
        """Array [j][i] of values from cell (i0, j0), nan where no page is."""
        out = np.full((h, w), np.nan)
        border = (self.side - 64) // 2
        for pj in range(j0 // 64, (j0 + h - 1) // 64 + 1):
            for pi in range(i0 // 64, (i0 + w - 1) // 64 + 1):
                q = self.at.get((pi, pj))
                if q is None:
                    continue
                t = np.asarray(self.mm[q][border:border + 64, border:border + 64], np.float64)
                if self.meta is not None:
                    t = self.meta[q, 0] + self.meta[q, 1] * t
                a, b = max(i0, pi * 64), max(j0, pj * 64)
                c, d = min(i0 + w, pi * 64 + 64), min(j0 + h, pj * 64 + 64)
                out[b - j0:d - j0, a - i0:c - i0] = t[b - pj * 64:d - pj * 64, a - pi * 64:c - pi * 64]
        return out


@nb.njit(cache=True)
def catmull(g, x, y, out, slope, cell):
    for q in range(x.size):
        a, b = x.flat[q] - .5, y.flat[q] - .5
        i, j = int(np.floor(a)), int(np.floor(b))
        h = dx = dy = 0.0
        w = np.empty((2, 4)); v = np.empty((2, 4))
        for k, t in enumerate((a - i, b - j)):
            t2, t3 = t * t, t * t * t
            w[k, 0], w[k, 1], w[k, 2], w[k, 3] = .5 * (-t3 + 2 * t2 - t), .5 * (3 * t3 - 5 * t2 + 2), .5 * (-3 * t3 + 4 * t2 + t), .5 * (t3 - t2)
            v[k, 0], v[k, 1], v[k, 2], v[k, 3] = .5 * (-3 * t2 + 4 * t - 1), .5 * (9 * t2 - 10 * t), .5 * (-9 * t2 + 8 * t + 1), .5 * (3 * t2 - 2 * t)
        for m in range(4):
            for n in range(4):
                z = g[j - 1 + m, i - 1 + n]
                h += w[1, m] * w[0, n] * z
                dx += w[1, m] * v[0, n] * z
                dy += v[1, m] * w[0, n] * z
        out.flat[q] = h
        slope.flat[q] = np.hypot(dx, dy) / cell


@nb.njit(cache=True)
def pcg(a, b, c):
    m = 0xffffffff
    a, b, c = (a * 1664525 + 1013904223) & m, (b * 1664525 + 1013904223) & m, (c * 1664525 + 1013904223) & m
    for r in range(2):
        a = (a + b * c) & m; b = (b + c * a) & m; c = (c + a * b) & m
        if r == 0:
            a ^= a >> 16; b ^= b >> 16; c ^= c >> 16
    return a


@nb.njit(cache=True)
def gnoise(x, y, seed, out):
    """Gradient noise on the unit lattice, scaled to the engine's RMS below."""
    for q in range(x.size):
        a, b = x.flat[q], y.flat[q]
        i, j = int(np.floor(a)), int(np.floor(b))
        u, v = a - i, b - j
        s = np.empty(4)
        for k in range(4):
            o, p = k & 1, k >> 1
            t = pcg(i + o, j + p, seed) * (2 * np.pi / 4294967296.0)
            s[k] = np.cos(t) * (u - o) + np.sin(t) * (v - p)
        fu, fv = u * u * u * (u * (u * 6 - 15) + 10), v * v * v * (v * (v * 6 - 15) + 10)
        out.flat[q] = (s[0] * (1 - fu) + s[1] * fu) * (1 - fv) + (s[2] * (1 - fu) + s[3] * fu) * fv


def bands(h, dx, edges=EDGES):
    n = h.shape[0]
    yx = np.indices(h.shape).reshape(2, -1)
    A = np.c_[yx[0], yx[1], np.ones(h.size)]
    r = h.ravel() - A @ np.linalg.lstsq(A, h.ravel(), rcond=None)[0]
    w = np.hanning(n)[:, None] * np.hanning(n)[None]
    P = np.abs(np.fft.fft2(r.reshape(n, n) * w)) ** 2 / (n ** 4 * np.mean(w ** 2))
    k = np.hypot(np.fft.fftfreq(n, dx)[:, None], np.fft.fftfreq(n, dx)[None])
    return np.array([np.sqrt(P[(k <= 1 / a) & (k > 1 / b)].sum()) for a, b in zip(edges[:-1], edges[1:])])


def noise_unit():
    y, x = np.mgrid[0:512, 0:512] * 0.371 + 100.0
    o = np.empty_like(x)
    gnoise(x, y, 7, o)
    return RMS / o.std()


def refine(x, y, fin, slope, unit, waves, amp=None):
    """The engine's octaves: x, y in finest units; lattice 2^w of them. amp(lam, f) in m RMS."""
    f = np.clip(slope / 0.7, 0.1, 1.0)
    h, o = np.zeros_like(x), np.empty_like(x)
    for w in waves:
        lam = fin * 2 ** w
        gnoise(x / 2 ** w, y / 2 ** w, w + 1, o)
        a = f * A0 * (lam / LAM0) ** BETA if amp is None else amp(lam, f)
        h += a / RMS * unit * o
    return h


def sample(pages, E, N):
    """Page heights through Catmull-Rom at UTM points: (h, slope, x, y in finest units, finest m) or None."""
    s, t = face4(E, N)
    n = float(1 << pages.level)
    x, y = s * n, t * n
    i0, j0 = int(x.min()) - 3, int(y.min()) - 3
    g = pages.cells(i0, j0, int(x.max()) + 4 - i0, int(y.max()) + 4 - j0)
    if np.isnan(g).any():
        return None
    # metres per cell from the grid itself (area)
    d = E[0, 1] - E[0, 0]
    jac = abs((x[1, 1] - x[1, 0]) * (y[1, 1] - y[0, 1]) - (x[1, 1] - x[0, 1]) * (y[1, 1] - y[1, 0]))
    cell = d / np.sqrt(jac)
    h, sl = np.empty_like(x), np.empty_like(x)
    catmull(g, x - i0, y - j0, h, sl, cell)
    u = float(1 << (32 - pages.level))
    return h, sl, (x - i0) * u, (y - j0) * u, cell / u


def main():
    pages, rock = Pages(Path(sys.argv[1]) / "L23.pages"), Pages(next(Path(sys.argv[2]).glob("*18.pages")), True)
    unit = noise_unit()
    out = open(sys.argv[4], "w") if len(sys.argv) > 4 else sys.stdout
    part, parts = map(int, sys.argv[5].split("/")) if len(sys.argv) > 5 else (0, 1)
    for p in sorted(Path(sys.argv[3]).glob("*.tif"))[part::parts]:
        h, dx, e0, n0 = load(p)
        size = h.shape[0] * dx
        for a in range(3):
            for b in range(3):
                e, n = e0 + 180 + 320 * a, n0 - 180 - 320 * b
                w = window(h, dx, e0, n0, e, n, 128) if size > 990 else None
                if w is None:
                    continue
                k = w.shape[0]
                E, N = np.meshgrid(e - 64 + (np.arange(k) + .5) * dx, n + 64 - (np.arange(k) + .5) * dx)
                got = sample(pages, E, N)
                if got is None:
                    continue
                z, sl, x, y, fin = got
                s, t = face4(np.array([[e]]), np.array([[n]]))
                r = rock.cells(int(s[0, 0] * 2 ** 18) - 1, int(t[0, 0] * 2 ** 18) - 1, 4, 4)
                f = float(np.nanmean((r.astype(np.uint32) & 255) / 256)) if np.isfinite(r).all() else -1
                full = z + refine(x, y, fin, sl, unit, range(6, 10))
                print(json.dumps(dict(tile=p.stem, e=e, n=n, split="test" if (int(e // 1000) + int(n // 1000)) % 3 == 0 else "fit",
                                      rock=round(f, 3), slope=round(float(np.degrees(np.arctan(np.median(sl)))), 1),
                                      err=round(float(np.std(z - w)), 3), cell=round(fin * 512, 3),
                                      lidar=[round(float(v), 4) for v in bands(w, dx)], page=[round(float(v), 4) for v in bands(z, dx)],
                                      drawn=[round(float(v), 4) for v in bands(full, dx)],
                                      sl=[[round(float(v), 1) for v in slopes(q, dx)] for q in (w, z, full)])), file=out, flush=True)


if __name__ == "__main__":
    main()
