"""Relief of soil slopes under one level-18 cell (32 m), with survey noise taken out.

    python creep_measure.py OUT.npz

The surveys of 2013 and 2023 both cover much of x43y450. From each, the same smooth coarse surface
(32 m block means, Catmull-Rom between them) is subtracted. The product of one octave in both surveys
keeps the ground and drops noise they do not share. One row per 32 m cell; 2 km tiles, chequerboard.
"""
import sys

import numpy as np
from landform_stats import load

D = "/root/l6/lidar/usgs_3dep_1m/"
F = (D + "USGS_one_meter_x43y450_UT_Wasatch_L4_2013.tif", D + "USGS_1M_12_x43y450_UT_2023SaltLakeCo_C24.tif")
W, N, T, P = 430000, 4500000, 62, 2  # north-west corner, cells per tile, cells of margin
O = (1, 2, 4, 8, 16)


def down(a, k=2):
    return a.reshape(a.shape[0] // k, k, a.shape[1] // k, k).mean((1, 3))


def big(a, k):
    return a.repeat(k, 0).repeat(k, 1)


def up32(c):
    """Catmull-Rom between block centres: local, so a hole spoils only its neighbours."""
    def one(a):
        f = (((np.arange(32) + .5) / 32 - .5) % 1).astype(np.float32)
        w = np.stack([-f**3 + 2 * f**2 - f, 3 * f**3 - 5 * f**2 + 2, -3 * f**3 + 4 * f**2 + f, f**3 - f**2]) / 2
        p, n = np.pad(a, ((3, 3), (0, 0)), mode="edge"), a.shape[0]
        out = np.zeros((n, 32, a.shape[1]), np.float32)
        for q in range(4):
            for half, s in ((slice(0, 16), -1), (slice(16, 32), 0)):
                out[:, half] += w[q, half][None, :, None] * p[2 + s + q:2 + s + q + n][:, None]
        return out.reshape(n * 32, -1)
    return one(one(c).T).T


def fields(c):
    """Slope, unit fall (east, north), curvature along and across from 32 m means (rows run south)."""
    gy, ge = np.gradient(c, 32)
    gn = -gy
    s = np.maximum(np.hypot(ge, gn), 1e-6)
    de, dn = -ge / s, -gn / s
    xx, yy = np.gradient(ge, 32, axis=1), np.gradient(gy, 32, axis=0)
    xy = -np.gradient(ge, 32, axis=0)
    return s, de, dn, xx * de**2 + 2 * xy * de * dn + yy * dn**2, xx * dn**2 - 2 * xy * de * dn + yy * de**2


def bands(r):
    a, out = r, []
    for _ in O:
        b = down(a)
        out.append(a - big(b, 2))
        a = b
    return out


def tile(h13, h23, i, j):
    r, cs = [], []
    for h in (h13, h23):
        c = down(h, 32)
        r.append(h - up32(c))
        cs.append(c)
    s, de, dn, al, ac = fields(cs[1])
    a4 = down(h23, 4)
    gy, gx = np.gradient(a4, 4)
    steep = np.degrees(np.arctan(np.hypot(gx, gy)))
    n = steep.shape[0] // 8
    o = dict(S=s, aspect=np.degrees(np.arctan2(de, dn)) % 360, along=al, across=ac, elev=cs[1],
             rock=steep.reshape(n, 8, n, 8).max((1, 3)))
    A, B = bands(r[0]), bands(r[1])
    for q, a, b in zip(O, A, B):
        k = a.shape[0] // n
        o[f"cov_{q}"], o[f"v13_{q}"], o[f"v23_{q}"] = down(a * b, k), down(a * a, k), down(b * b, k)
        # Difference quotients of this octave down and across the fall, shared part.
        if q > 1 and q < 16:
            D_, E_ = big(de, k), big(dn, k)
            g = []
            for m in (down(r[0], q), down(r[1], q)):
                y, x = np.gradient(m, q)
                g.append((x * D_ - y * E_, -x * E_ - y * D_))
            o[f"gd_{q}"], o[f"ga_{q}"] = down(g[0][0] * g[1][0], k), down(g[0][1] * g[1][1], k)
            m = down(r[0], q) + down(r[1], q)
            o[f"m2_{q}"], o[f"m3_{q}"] = down(m * m, k), down(m**3, k)
    # Plane-free relief: a block mean minus the mean of its four neighbours. The octaves above still
    # hold the tilt of the 16 to 32 m forms, this does not.
    for q in (1, 2, 4, 8):
        m = [down(x, q) if q > 1 else x for x in r]
        l = [x - (np.roll(x, 1, 0) + np.roll(x, -1, 0) + np.roll(x, 1, 1) + np.roll(x, -1, 1)) / 4 for x in m]
        k = m[0].shape[0] // n
        o[f"lap_{q}"], o[f"l13_{q}"], o[f"l23_{q}"] = down(l[0] * l[1], k), down(l[0]**2, k), down(l[1]**2, k)
    y, x = np.mgrid[:n, :n]
    o["E"], o["N"] = W + (j + x + .5) * 32, N - (i + y + .5) * 32
    return {k: v[P:-P, P:-P].ravel().astype(np.float32) for k, v in o.items()}


if __name__ == "__main__":
    hs = []
    for f in F:
        h, dx, e0, n0 = load(f)
        x, y = int(round(W - e0)), int(round(n0 - N))
        hs.append(h[y:y + 9984, x:x + 9984])
    rows = []
    for a, i in enumerate(range(0, 312 - T, T - 2 * P)):
        for b, j in enumerate(range(0, 312 - T, T - 2 * P)):
            t = [h[i * 32:(i + T) * 32, j * 32:(j + T) * 32] for h in hs]
            if (a + b) % 2 == 0 and np.isfinite(t[0][::64, ::64] + t[1][::64, ::64]).mean() > .1:
                rows.append(tile(*t, i, j))
                np.savez(sys.argv[1], **{k: np.concatenate([r[k] for r in rows]) for k in rows[0]})
                print(a, b, flush=True)
