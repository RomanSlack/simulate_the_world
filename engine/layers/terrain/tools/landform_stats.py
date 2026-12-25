"""Numbers of a square window of 1 m or 0.5 m lidar, defined as in src/landforms/site.rs `stats`.

    python landform_stats.py FILE.tif [E N SIZE_M]     one window, centre in the file's UTM metres
    python landform_stats.py FILE.tif --scan SIZE_M    every full window, one JSON line each

A window's split is by its 1 km square: (E_km + N_km) % 3 == 0 is "test" (never fit or choose on it),
the rest is "fit". Windows with a hole are skipped.
"""
import json
import sys

import numpy as np
import tifffile


def slopes(h, dx):
    gx = (h[1:-1, 2:] - h[1:-1, :-2]) / (2 * dx)
    gy = (h[2:, 1:-1] - h[:-2, 1:-1]) / (2 * dx)
    return np.quantile(np.degrees(np.arctan(np.hypot(gx, gy))), [.1, .25, .5, .75, .9, .99], method="lower")


def octaves(h):
    a, out = h.astype(np.float64), []
    while a.shape[0] >= 2 and a.shape[0] % 2 == 0:
        b = (a[::2, ::2] + a[1::2, ::2] + a[::2, 1::2] + a[1::2, 1::2]) / 4
        out.append(float(np.sqrt(np.mean((a - b.repeat(2, 0).repeat(2, 1)) ** 2))))
        a = b
    return out


def load(path):
    """Heights (rows run south), spacing, east and north of the north-west corner."""
    with tifffile.TiffFile(path) as t:
        p = t.pages[0]
        dx, tie = p.tags["ModelPixelScaleTag"].value[0], p.tags["ModelTiepointTag"].value
        h = p.asarray().astype(np.float32)
    h[(h < -500) | (h > 9000)] = np.nan
    return h, dx, tie[3], tie[4]


def window(h, dx, e0, n0, e, n, size):
    k = int(round(size / dx))
    x, y = int(round((e - e0) / dx)) - k // 2, int(round((n0 - n) / dx)) - k // 2
    w = h[max(y, 0):y + k, max(x, 0):x + k]
    return w if w.shape == (k, k) and np.isfinite(w).all() else None


def numbers(w, dx, e, n):
    split = "test" if (int(e // 1000) + int(n // 1000)) % 3 == 0 else "fit"
    yx = np.indices(w.shape).reshape(2, -1) * dx
    g = np.linalg.lstsq(np.c_[yx[1], -yx[0], np.ones(w.size)], w.ravel() - w.mean(), rcond=None)[0]
    return dict(e=e, n=n, split=split, dx=dx, elev=round(float(w.mean()), 1), grad=[round(float(v), 3) for v in g[:2]],
                slopes=[round(float(v), 2) for v in slopes(w, dx)], octaves=[round(v, 4) for v in octaves(w)])


if __name__ == "__main__":
    h, dx, e0, n0 = load(sys.argv[1])
    if sys.argv[2:3] == ["--scan"]:
        s = float(sys.argv[3])
        for r in range(int(h.shape[0] * dx // s)):
            for c in range(int(h.shape[1] * dx // s)):
                e, n = e0 + (c + .5) * s, n0 - (r + .5) * s
                w = window(h, dx, e0, n0, e, n, s)
                if w is not None:
                    print(json.dumps(numbers(w, dx, e, n)), flush=True)
    elif len(sys.argv) >= 5:
        e, n, s = map(float, sys.argv[2:5])
        w = window(h, dx, e0, n0, e, n, s)
        print("hole or outside" if w is None else json.dumps(numbers(w, dx, e, n)))
    else:
        print(json.dumps(dict(shape=h.shape, dx=dx, west=e0, north=n0, holes=float(np.isnan(h).mean()))))
