"""Dip slopes in 1 m lidar: relief left when the 32 m surface is taken out, against the beds.

    flatirons_measure.py FILE.tif scan WEST SOUTH EAST NORTH      windows whose mean plane lies near the beds
    flatirons_measure.py FILE.tif at E N [OUT.f32]                one 256 m window; writes 10 x 10 block means, south row first
"""
import sys

import numpy as np

sys.path.insert(0, __file__.rsplit("/", 1)[0])
import landform_stats as ls

DIP, AZ = 52.7, 340.1
SIZE, B = 256, 32


def bed(dip=DIP, az=AZ):
    d, a = np.radians(dip), np.radians(az)
    return np.array([np.sin(a) * np.sin(d), np.cos(a) * np.sin(d), np.cos(d)])


def spline(c, n):
    """Quadratic B-spline over block values `c` (one block of margin), at the middles of 1 m cells."""
    v = (np.arange(n) + .5) / B + 1
    i = np.floor(v).astype(int)
    t = v - i
    w = np.stack([.5 * (1 - t) ** 2, .75 - (t - .5) ** 2, .5 * t * t])
    d = np.stack([t - 1, 1 - 2 * t, t]) / B
    m = np.zeros((n, c.shape[0])); g = m.copy()
    for k in range(3):
        m[np.arange(n), i - 1 + k] = w[k]; g[np.arange(n), i - 1 + k] = d[k]
    return m @ c @ m.T, m @ c @ g.T, g @ c @ m.T


def blocks(h):
    k = h.shape[0] // B
    return h.reshape(k, B, k, B).mean((1, 3))


def numbers(h):
    """`h`: 320 m square, south row first."""
    c = blocks(h)
    z, gx, gy = spline(c, SIZE)
    w = h[B:-B, B:-B]
    r = w - z
    s = np.hypot(gx, gy).clip(1e-6)
    ry, rx = np.gradient(r)
    along, across = (rx * gx + ry * gy) / s, (ry * gx - rx * gy) / s
    nb = bed()
    hy, hx = np.gradient(w)
    n = np.stack([-hx, -hy, np.ones_like(w)]) / np.sqrt(1 + hx ** 2 + hy ** 2)
    ang = np.degrees(np.arccos(np.clip(np.tensordot(nb, n, 1), -1, 1)))
    m = np.array([-gx.mean(), -gy.mean(), 1]); m /= np.linalg.norm(m)
    # steps through the beds met along the strike, on lines 4 m apart
    a = np.radians(AZ); st = np.array([-np.cos(a), np.sin(a)])
    y, x = np.mgrid[0:SIZE, 0:SIZE] + .5
    q = nb[0] * x + nb[1] * y + nb[2] * (w - w.mean())
    return dict(slope=np.degrees(np.arctan(s.mean())), off=np.degrees(np.arccos(m @ nb)),
                near=[round(float((ang < k).mean()), 3) for k in (6, 10, 15, 25)],
                slopes=np.round(ls.slopes(w, 1.0), 1).tolist(), octaves=np.round(ls.octaves(r), 3).tolist()[:5],
                along=round(float(np.sqrt((along ** 2).mean())), 3), across=round(float(np.sqrt((across ** 2).mean())), 3),
                q_spread=np.round(np.quantile(q - ndi(q), [.02, .1, .5, .9, .98]), 2).tolist())


def ndi(q):
    from scipy.ndimage import uniform_filter
    return uniform_filter(q, 65, mode="nearest")


def cut(t, e, n):
    h, dx, e0, n0 = t
    w = ls.window(h, dx, e0, n0, e, n, SIZE + 2 * B)
    return None if w is None else w[::-1].astype(np.float64)


if __name__ == "__main__":
    t = ls.load(sys.argv[1])
    v = [float(a) for a in sys.argv[3:7] if not a.endswith(".f32")]
    if sys.argv[2] == "scan":
        nb = bed()
        for n in np.arange(v[1], v[3] + 1, 64):
            for e in np.arange(v[0], v[2] + 1, 64):
                w = cut(t, e, n)
                if w is None: continue
                gy, gx = np.gradient(blocks(w), B)
                m = np.array([-gx.mean(), -gy.mean(), 1]); m /= np.linalg.norm(m)
                if m @ nb < np.cos(np.radians(14)): continue
                k = numbers(w)
                # a window counts as fit or test only when all its corners do
                sq = {(int(e + a) // 1000 + int(n + b) // 1000) % 3 == 0 for a in (-128, 127) for b in (-128, 127)}
                print(int(e), int(n), {frozenset([True]): "TEST", frozenset([False]): "fit"}.get(frozenset(sq), "mix"),
                      f"slope {k['slope']:.0f} off {k['off']:.0f} near {k['near']} oct {k['octaves']} al {k['along']} ac {k['across']}")
    else:
        w = cut(t, *v[:2])
        print(numbers(w))
        if sys.argv[-1].endswith(".f32"): blocks(w).astype("<f4").tofile(sys.argv[-1])
