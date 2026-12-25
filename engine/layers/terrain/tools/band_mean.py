"""What keeping the mean of every 32 m or 64 m cell costs, on real relief, and how good those means are (band-30-10).

    python band_mean.py V4_PAGES_DIR UGRC_0P5M_DIR [costs|errors]

1. Test tiles of 0.5 m lidar averaged to 1 m, windows of 448 m. "short": only the waves under 64 m, all a
   landform generator could be asked for. The mean is taken out per cell with form-sum's spline (the smooth
   surface with the same cell means), or inside each cell with site.rs' bump. Cells lie on the UTM metre grid.
2. Tiles outside the lidar pages: the level-18 and level-17 means of the engine's GLO-30 pages against the
   lidar's means of the same cube cells. The window's median (datum) is removed.
"""
import sys
from pathlib import Path

import numpy as np
from scipy.ndimage import uniform_filter

import band_held as b
from landform_stats import load, octaves

BANDS = ((4, 8), (8, 16), (16, 32), (32, 64), (64, 128))
N = 448
CLASSES = ("steep", "foothill", "fan", "valley")


def spline(h, c):
    """The quadratic B-spline surface with the mean of h over every c x c cell (form-sum's take_means_out, solved exactly)."""
    m = h.shape[0] // c
    mean = h.reshape(m, c, m, c).mean((1, 3))
    t = np.eye(m) * 2 / 3 + np.eye(m, k=1) / 6 + np.eye(m, k=-1) / 6
    t[0, 0] += 1 / 6
    t[-1, -1] += 1 / 6
    inv = np.linalg.inv(t)
    k = np.pad(inv @ mean @ inv.T, 1, mode="edge")
    x = np.arange(h.shape[0])
    u, i = (x % c + .5) / c, x // c
    w = np.zeros((h.shape[0], m + 2))
    for a, v in enumerate((.5 * (1 - u) ** 2, .5 + u * (1 - u), .5 * u * u)):
        w[x, i + a] = v
    return w @ k @ w.T


def bump(h, c):
    m = h.shape[0] // c
    t = (np.arange(c) + .5) / c
    k = 30 * t * t * (1 - t) ** 2
    return np.kron(h.reshape(m, c, m, c).mean((1, 3)), np.outer(k, k) / np.outer(k, k).mean())


def catmull(h, c):
    """Catmull-Rom through the cell means, as pages are read: it does not keep the means exactly."""
    m = h.shape[0] // c
    k = np.pad(h.reshape(m, c, m, c).mean((1, 3)), 2, mode="edge")
    x = (np.arange(h.shape[0]) + .5) / c - .5
    i, t = np.floor(x).astype(int), x - np.floor(x)
    w = np.zeros((h.shape[0], m + 4))
    for a, v in enumerate((.5 * (-t**3 + 2 * t * t - t), .5 * (3 * t**3 - 5 * t * t + 2), .5 * (-3 * t**3 + 4 * t * t + t), .5 * (t**3 - t * t))):
        w[np.arange(len(x)), i + 1 + a] = v
    return w @ k @ w.T


def straight(h, c):
    """Straight lines between the cell means (form-scree's coarse surface): keeps the means even less."""
    m = h.shape[0] // c
    k = h.reshape(m, c, m, c).mean((1, 3))
    x = np.clip((np.arange(h.shape[0]) + .5) / c - .5, 0, m - 1)
    w = np.array([np.interp(x, np.arange(m), e) for e in np.eye(m)]).T
    return w @ k @ w.T


def flat(h):
    y, x = (np.indices(h.shape) - (h.shape[0] - 1) / 2)
    return h - h.mean() - x * (x * h).sum() / (x * x).sum() - y * (y * h).sum() / (y * y).sum()


K = np.hypot(np.fft.fftfreq(N)[:, None], np.fft.rfftfreq(N)[None])
HANN = np.outer(np.hanning(N), np.hanning(N))


def power(h):
    p = np.abs(np.fft.rfft2(h * HANN)) ** 2
    return np.array([p[(K > 1 / hi) & (K <= 1 / lo)].sum() for lo, hi in BANDS])


def short(h):
    f = np.fft.rfft2(np.pad(h, N // 2, mode="reflect"))
    k = np.hypot(np.fft.fftfreq(2 * N)[:, None], np.fft.rfftfreq(2 * N)[None])
    return np.fft.irfft2(f / (1 + (1 / 64 / np.maximum(k, 1e-9)) ** 16) ** .5, s=(2 * N, 2 * N))[N // 2:-N // 2, N // 2:-N // 2]


def windows(path, size):
    h, dx, e0, n0 = load(path)
    n, half = 2 * round(size / dx / 2), min(h.shape) // 2
    for r in (0, half):
        for c in (0, half):
            w = h[r:r + n, c:c + n]
            if w.shape == (n, n) and not np.isnan(w).any():
                w = w.astype(np.float64).reshape(n // 2, 2, n // 2, 2).mean((1, 3))
                yield w, e0 + c * dx, n0 - r * dx, 2 * dx


def is_test(p):
    return sum(int(v) for v in p.stem.split("_")[-2:]) % 3 == 0


def costs(tiles):
    rows = {}
    for path in filter(is_test, tiles):
        for w, *_ in windows(path, N):
            h = flat(w)
            s = short(h)
            p, ps = power(h), power(s)
            r = {}
            for c in (32, 64):
                r[f"spline {c}, all waves"] = power(h - spline(h, c)) / p
                r[f"spline {c}, short"] = power(s - spline(s, c)) / ps
                r[f"bump {c}, short"] = power(s - bump(s, c)) / ps
            # the forms' own yardstick: block octaves of lidar minus a coarse surface, against perfect relief with its means taken out
            i = slice(64, N - 64)
            o = lambda z: np.array(octaves(z[i, i])[:5])
            sp, bu, so = s - spline(s, 32), s - bump(s, 32), s - spline(s, 64)
            r["blocks, form-sum's spline, yardstick spline"] = o(sp) / o(h - spline(h, 32))
            r["blocks, 64 m spline, yardstick spline"] = o(so) / o(h - spline(h, 32))
            r["blocks, site.rs bump, yardstick spline"] = o(bu) / o(h - spline(h, 32))
            r["blocks, form-sum's spline, yardstick Catmull-Rom"] = o(sp) / o(h - catmull(h, 32))
            r["blocks, site.rs bump, yardstick straight on both"] = o(bu - straight(bu, 32)) / o(h - straight(h, 32))
            r["RMS m: taken by spline 32 from short"] = np.array([spline(s, 32)[i, i].std(), s[i, i].std()])
            rows.setdefault(next(c for c in CLASSES if c in path.stem), []).append(r)
    everything = [r for v in rows.values() for r in v]
    print("1. Share of the power left, median of test windows, waves of " + ", ".join(f"{a}-{z}" for a, z in BANDS) + " m; blocks of 1 2 4 8 16 m (RMS over the lidar's)")
    for name, sel in [("all", everything), *rows.items()]:
        print(f"{name}, {len(sel)} windows")
        for k in sel[0]:
            print(f"  {k:58s}" + " ".join(f"{v:6.3f}" for v in np.median([r[k] for r in sel], 0)))


def repair(rows):
    """page - k x its Laplacian, the change limited: error of the level-18 means, bias in the lidar's own hollows and crests."""
    ring = lambda g: (g[:-2, 1:-1] + g[2:, 1:-1] + g[1:-1, :-2] + g[1:-1, 2:]) / 4 - g[1:-1, 1:-1]
    cell = 32.8
    print("\n3. Level-18 means of GLO-30 less k x Laplacian, change at most m; medians of windows over 13 degrees, m")
    for split in ("fit", "test"):
        sel = [r for t, slope, r in rows if slope > 13 and (sum(int(v) for v in t.split("_")[-2:]) % 3 == 0) == (split == "test")]
        print(f"{split}, {len(sel)} windows;  k  limit | error RMS | hollow bias | crest bias | bend RMS over lidar's")
        for k, lim in ((0, 0), (28, 99), (56, 99), (112, 99), (200, 99), (300, 99), (56, 1), (112, 1), (200, 1), (300, 1), (112, 2), (200, 2), (300, 2)):
            out = []
            for r in sel:
                page, lid, _ = r["grid18"]
                bend = ring(page)
                new = page[1:-1, 1:-1] - np.clip(k * 4 / cell**2 * bend, -lim, lim)
                q, e = ring(lid), new - lid[1:-1, 1:-1]
                ok = np.isfinite(q)
                if ok.sum() < 60:
                    continue
                e = e - np.median(e[ok])
                lo, hi = np.quantile(q[ok], [.1, .9])
                nb = ring(new)
                in_ = ok[1:-1, 1:-1] & np.isfinite(nb)
                out.append((e[ok].std(), e[ok & (q >= hi)].mean(), e[ok & (q <= lo)].mean(), nb[in_].std() / q[1:-1, 1:-1][in_].std()))
            print(f"  {k:4d} {lim:3d} | " + " ".join(f"{v:6.2f}" for v in np.median(out, 0)))


def errors(root, tiles):
    lev = [b.pages(root / f"L{v}.pages") for v in (20, 18, 17)]
    rows = []
    for path in tiles:
        for w, e0, n0, d in windows(path, 500):
            m = w.shape[0]
            e, nn = np.meshgrid(e0 + (np.arange(m) + .5) * d, n0 - (np.arange(m) + .5) * d)
            lat, lon = b.utm_to_latlon(e, nn)
            fi, fj = b.to_cell(20, lat, lon)
            if any((int(fi[y, x] // 64), int(fj[y, x] // 64)) in lev[0][1] for y in (0, -1) for x in (0, -1)):
                continue  # lidar pages
            r = {}
            grids = {}
            for (v, index, dr, q), step in ((lev[1], 4), (lev[2], 8)):
                ci, cj = (fi / step).astype(int), (fj / step).astype(int)
                ci0, cj0 = ci.min(), cj.min()
                wide = ci.max() - ci0 + 1
                key = ((cj - cj0) * wide + ci - ci0).ravel()
                size = wide * (cj.max() - cj0 + 1)
                n = np.bincount(key, minlength=size)
                lid = np.bincount(key, w.ravel(), size) / np.maximum(n, 1)
                full = n > .97 * np.median(n[n > .5 * n.max()])
                page = np.full(size, np.nan)
                for k in np.flatnonzero(full):
                    i, j = k % wide + ci0, k // wide + cj0
                    p = index[(i // 64, j // 64)]
                    page[k] = dr["off"][p] + float(dr["scale"][p]) * q[p][j % 64 + 2, i % 64 + 2]
                gy, gx = np.gradient(w, d)
                gx, gy = (np.bincount(key, g.ravel(), size) / np.maximum(n, 1) for g in (gx, gy))
                err = (page - lid)[full]
                err -= np.median(err)
                a = np.c_[np.ones(len(err)), gx[full], gy[full]]
                fit = np.linalg.lstsq(a, err, rcond=None)[0]
                r[v] = err.std(), np.percentile(np.abs(err), 90), (err - a @ fit).std(), np.hypot(fit[1], fit[2])
                grids[v] = page, lid, full, wide, ci0, cj0
            # what level 18 says beyond level 17: child mean minus its parent's mean, whole parents only
            page, lid, full, wide, ci0, cj0 = grids[18]
            pg, li = [], []
            P, L = page.reshape(-1, wide), np.where(full, lid, np.nan).reshape(-1, wide)
            P, L = P[cj0 % 2:, ci0 % 2:], L[cj0 % 2:, ci0 % 2:]
            a, z = P.shape[0] // 2, P.shape[1] // 2
            for g, o in ((P, pg), (L, li)):
                g = g[:2 * a, :2 * z].reshape(a, 2, z, 2)
                o.append((g - g.mean((1, 3), keepdims=True)).ravel())
            # the slope of the ground explains most of both; what counts is the rest (second differences)
            def bend(g):
                g = g[:2 * a, :2 * z].reshape(a, 2, z, 2)
                return (g[:, 0, :, 0] - g[:, 0, :, 1] - g[:, 1, :, 0] + g[:, 1, :, 1]).ravel() / 4
            bp, bl = bend(P), bend(L)
            ok, okb = np.isfinite(pg[0] + li[0]), np.isfinite(bp + bl)
            c = lambda x, y: np.corrcoef(x, y)[0, 1]
            r["child"] = li[0][ok].std(), pg[0][ok].std(), (pg[0] - li[0])[ok].std(), c(pg[0][ok], li[0][ok])
            r["twist"] = bl[okb].std(), bp[okb].std(), (bp - bl)[okb].std(), c(bp[okb], bl[okb])
            # hollows and crests: the bend of the lidar's own means against their four neighbours
            page, lid, full, wide, *_ = grids[18]
            L = np.where(full, lid, np.nan).reshape(-1, wide)
            E = page.reshape(-1, wide) - L
            E -= np.nanmedian(E)
            ring = lambda g: (g[:-2, 1:-1] + g[2:, 1:-1] + g[1:-1, :-2] + g[1:-1, 2:]) / 4 - g[1:-1, 1:-1]
            q, er = ring(L), E[1:-1, 1:-1]
            ok = np.isfinite(q)
            lo, hi = np.quantile(q[ok], [.1, .9])
            r["hollow"] = q[ok & (q >= hi)].mean(), er[ok & (q >= hi)].mean(), q[ok & (q <= lo)].mean(), er[ok & (q <= lo)].mean()
            r["err_exact_fit"] = E[1:-1, 1:-1][ok].std(), (E[1:-1, 1:-1][ok] - np.polyval(np.polyfit(q[ok], er[ok], 1), q[ok])).std(), np.polyfit(q[ok], er[ok], 1)[0]
            # which box blur of the lidar is the GLO-30 mean? the width that fits its cell to cell bends best
            rp = ring(page.reshape(-1, wide))
            ci, cj = (fi / 4).astype(int), (fj / 4).astype(int)
            key = ((cj - cj.min()) * wide + ci - ci.min()).ravel()
            n = np.maximum(np.bincount(key, minlength=len(page)), 1)
            best = []
            for width in (1, 15, 30, 45, 60, 75, 90, 120):
                z = np.bincount(key, uniform_filter(w, width, mode="reflect").ravel(), len(page)) / n
                rz = ring(np.where(full, z, np.nan).reshape(-1, wide))
                best.append(((rp - rz)[ok].std(), rz[ok].std() - rp[ok].std(), width))
            r["blur"] = min(best)[2], min(best)[0], min(best, key=lambda v: abs(v[1]))[2], q[ok].std(), rp[ok].std()
            for v in (18, 17):  # for repair()
                page, lid, full, wide, *_ = grids[v]
                r[f"grid{v}"] = page.reshape(-1, wide), np.where(full, lid, np.nan).reshape(-1, wide), np.where(full, page, np.nan).reshape(-1, wide)
            slope = np.degrees(np.arctan(np.median(np.hypot(*np.gradient(w, d)))))
            rows.append((path.stem, slope, r))
    repair(rows)
    print("\n2. GLO-30 pages against lidar, median of windows, m")
    for name in ("all",) + CLASSES:
        sel = [r for t, _, r in rows if name == "all" or name in t]
        if not sel:
            continue
        f = lambda k: " ".join(f"{v:6.2f}" for v in np.median([r[k] for r in sel], 0))
        sl = np.median([s for t, s, _ in rows if name == "all" or name in t])
        print(f"{name}, {len(sel)} windows, median slope {sl:.0f} degrees")
        print("  level 18 means: error RMS, 90% within, RMS after the best sideways shift, that shift  ", f(18))
        print("  level 17 means: the same                                                              ", f(17))
        print("  level 18 beyond level 17: RMS lidar, GLO-30, their difference; correlation           ", f("child"))
        print("  the same without the slope of the parent (saddle term)                                ", f("twist"))
        print("  tenth most hollow: bend, error; tenth most crested: bend, error                       ", f("hollow"))
        print("  error RMS, RMS once a line in the bend is taken out, its factor                       ", f("err_exact_fit"))
        print("  box width m that fits the bends best, misfit; width of equal bend RMS; bend RMS lidar, GLO-30 ", f("blur"))


if __name__ == "__main__":
    tiles = [p for p in sorted(Path(sys.argv[2]).glob("*.tif")) if "quarry" not in p.name]
    what = sys.argv[3] if len(sys.argv) > 3 else "costs errors"
    if "costs" in what:
        costs(tiles)
    if "errors" in what:
        errors(Path(sys.argv[1]), tiles)
