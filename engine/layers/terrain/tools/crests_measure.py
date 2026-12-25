"""Ridge crests in 1 m lidar: what 32 m cell means lose, the cross-section, the profile along the crest.

    python crests_measure.py cache TILE.tif OUT.npy       # once per tile
    python crests_measure.py cross OUT.npy WEST NORTH     # residual against distance and curvature

The coarse surface is the quadratic B-spline through the cell means that keeps every cell mean, so
lidar minus coarse has zero mean per cell, as the generator must. Distance to the crest is read from the
coarse surface alone (gradient over curvature), as `crests.rs` reads it from `Site`.
"""
import sys

import numpy as np
from scipy import ndimage

L = 32


def coarse(h, L=L):
    """Mean-keeping quadratic spline: cumulative sums, cubic spline of them, derivative. Per axis."""
    from scipy.interpolate import CubicSpline
    a = h
    for ax in (0, 1):
        n = a.shape[ax]
        m = np.moveaxis(a, ax, 0)
        m = m.reshape(n // L, L, -1).mean(1)
        c = np.vstack([np.zeros((1, m.shape[1])), np.cumsum(m, 0)])
        s = CubicSpline(np.arange(n // L + 1), c, bc_type="natural")
        # mean over each 1 m cell, exactly
        e = s(np.arange(n + 1) / L)
        a = np.moveaxis(((e[1:] - e[:-1]) * L).reshape((n,) + tuple(np.delete(a.shape, ax))), 0, ax)
    return a


def fields(c, dx=1.0):
    """Gradient size, crest curvature k (positive on ridges), distance to the crest, plunge, aspect."""
    gy, gx = np.gradient(c, dx)
    gy = -gy                                    # rows run south
    hxx = np.gradient(gx, dx, axis=1)
    hyy = -np.gradient(gy, dx, axis=0)
    hxy = -np.gradient(gx, dx, axis=0)
    g = np.hypot(gx, gy) + 1e-9
    ux, uy = gx / g, gy / g
    al = hxx * ux * ux + 2 * hxy * ux * uy + hyy * uy * uy
    ac = hxx * uy * uy - 2 * hxy * ux * uy + hyy * ux * ux
    # exact: the most convex axis of the Hessian
    tr, dt = hxx + hyy, np.hypot((hxx - hyy) / 2, hxy)
    k = -(tr / 2 - dt)
    th = 0.5 * np.arctan2(2 * hxy, hxx - hyy) + np.pi / 2
    ax_, ay_ = np.cos(th), np.sin(th)
    gu = gx * ax_ + gy * ay_
    d = gu / np.maximum(k, 1e-6)                # signed along (ax_, ay_): the crest is at +d along the axis
    ds = np.abs(d)
    return dict(g=g, k=k, d=ds, al=al, ac=ac, plunge=np.abs(-gx * ay_ + gy * ax_), k2=-(tr / 2 + dt),
                dirx=-np.sign(gu) * ax_, diry=-np.sign(gu) * ay_, gu=np.abs(gu))


def windows(path, w0, n0, size=512, seed=1, count=400, pad=128):
    """Seeded random windows without holes, with a crest in the middle block."""
    H = np.load(path, mmap_mode="r")
    rng = np.random.default_rng(seed)
    ny, nx = H.shape
    got = 0
    for _ in range(count * 20):
        x = int(rng.integers(0, (nx - size) // L)) * L
        y = int(rng.integers(0, (ny - size) // L)) * L
        h = np.asarray(H[y:y + size, x:x + size], np.float64)
        if not np.isfinite(h).all():
            continue
        got += 1
        yield x, y, w0 + x + size / 2, n0 - y - size / 2, h
        if got >= count:
            return


if __name__ == "__main__":
    if sys.argv[1] == "cache":
        sys.path.insert(0, __file__.rsplit("/", 1)[0])
        from landform_stats import load
        h, dx, e0, n0 = load(sys.argv[2])
        np.save(sys.argv[3], h)
        print(sys.argv[3], h.shape, dx, e0, n0, float(np.isnan(h).mean()), np.nanmin(h), np.nanmax(h))
    elif sys.argv[1] == "cross":
        w0, n0 = float(sys.argv[3]), float(sys.argv[4])
        rows = []
        for x, y, e, n, h in windows(sys.argv[2], w0, n0, count=int(sys.argv[5]) if len(sys.argv) > 5 else 250):
            c = coarse(h)
            f = fields(c)
            s = slice(128, 384)
            r = (h - c)[s, s]
            hs = np.hypot(*np.gradient(ndimage.uniform_filter(h, 5)))
            steep = ndimage.percentile_filter(hs[::4, ::4], 80, 10).repeat(4, 0).repeat(4, 1)[s, s]
            q = {a: b[s, s] for a, b in f.items()}
            split = (int(e // 1000) + int(n // 1000)) % 3 == 0
            east = q["dirx"]
            north = q["diry"]
            rows.append(np.stack([r, q["d"], q["k"], q["g"], steep, q["plunge"], q["k2"], east, north,
                                  np.full_like(r, split), hs[s, s]]).reshape(11, -1)[:, ::3].astype(np.float32))
        a = np.concatenate(rows, 1)
        np.save(sys.argv[2].replace(".npy", "_cross.npy"), a)
        r, d, k, g, st, pl, k2, ea, no, sp, sl = a
        print("points", r.size, "share crest(kL>.15,d<8)", np.mean((k * L > .15) & (d < 8)))
        A = r / (k * L * L)
        for name, lo, hi in (("soft <30deg", 0, .58), ("30-40", .58, .84), ("40-50", .84, 1.19), (">50", 1.19, 99)):
            for klo, khi in ((.1, .2), (.2, .4), (.4, .8), (.8, 9)):
                m = (st >= lo) & (st < hi) & (k * L >= klo) & (k * L < khi)
                out = []
                for a0, a1 in ((0, 2), (2, 4), (4, 8), (8, 12), (12, 16), (16, 24), (24, 32)):
                    q = m & (d >= a0) & (d < a1)
                    out.append(f"{r[q].mean():+.2f}/{r[q].std():.2f}/{A[q].mean():+.3f}" if q.sum() > 200 else "   -   ")
                print(f"{name:12s} kL {klo}-{khi} n={int((m & (d < 4)).sum()):6d} mean/std/mean over kL2 at d 0-2,-4,-8,-12,-16,-24,-32:", "  ".join(out))
    elif sys.argv[1] == "distance":
        # `Site` has the curvature along and across the fall but not the twist. On a ridge that does not
        # bend, d = |grad| sqrt(-along / k) / k with k = -(along + across). How good is that?
        for x, y, e, n, h in windows(sys.argv[2], float(sys.argv[3]), float(sys.argv[4]), count=30, seed=7):
            f = fields(coarse(h))
            k = -(f["al"] + f["ac"])
            d = f["g"] * np.sqrt(np.clip(-f["al"] / np.maximum(k, 1e-6), 0, 1)) / np.maximum(k, 1e-6)
            m = (f["k"] * L > .3) & (f["d"] < 16)
            if m.sum() > 500:
                a, b = f["d"][m], np.minimum(d[m], 40)
                print(f"{e:.0f} {n:.0f} n {int(m.sum())} corr {np.corrcoef(a, b)[0, 1]:.2f} median error {np.median(np.abs(a - b)):.2f} m p90 {np.quantile(np.abs(a - b), .9):.2f}")
    elif sys.argv[1] == "radar":
        # Outside the lidar the page is a 30 m radar surface: half the power left at 80 m (band-30-10).
        # The same crests through that blur: how much flatter does the coarse curvature come out?
        a, b, s = [], [], []
        for x, y, e, n, h in windows(sys.argv[2], float(sys.argv[3]), float(sys.argv[4]), count=16, seed=9):
            f = fields(coarse(h))
            q = fields(coarse(ndimage.gaussian_filter(h, 10.6)))
            m = (f["k"] * L > .4) & (f["d"] < 1)
            m[:128] = m[-128:] = m[:, :128] = m[:, -128:] = False
            a.append(f["k"][m]); b.append(q["k"][m]); s.append(q["d"][m])
        a, b, s = map(np.concatenate, (a, b, s))
        for lo, hi in ((.4, .7), (.7, 1.2), (1.2, 3)):
            m = (a * L >= lo) & (a * L < hi)
            print(f"k32 {lo}-{hi}: n {int(m.sum())} k radar / k lidar means p25 50 75", np.quantile(b[m] / a[m], [.25, .5, .75]).round(2), "crest moved p50 p90 m", np.quantile(s[m], [.5, .9]).round(1))
