"""How should the engine read the level 23 pages between 4 m and 2 m? Point by point against another survey.

    python sharp_read.py prep PAGES_DIR SURVEYS_NPY_DIR POSES.json OUT.npz
    python sharp_read.py overlap PAGES_DIR SURVEYS_NPY_DIR OUT.npz
    python sharp_read.py table OUT.npz

SURVEYS_NPY_DIR: 1 m tiles as float32 NAME.npy and NAME_m.npy (cell, west, north), NAME = s (2020), j (2023) or k (2013) and
450 or 451 (USGS tile y). overlap picks slopes over 15 degrees where 2020 and 2023 both have ground, wherever they are.

prep picks 128 m windows by rule before any number is seen: centres on a 160 m lattice in "test" squares
(landform_stats.py) and, for fitting, in the others; in view and unblocked from a pose, median slope over 15 degrees; the
first ones of a fixed shuffle. It keeps page cells, the survey the page was made of and another one, the judge, for each.
"""
import json
import sys
from pathlib import Path

import numpy as np
from scipy import ndimage

import band_handover as bh

M = 176  # m, window with its margin
N_TEST, N_FIT = 5, 6


def dem(pages, e0, e1, n0, n1, d=20.0):
    E, N = np.meshgrid(np.arange(e0, e1, d), np.arange(n1, n0, -d))
    return bh.sample(pages, E, N)[0], e0, n1, d


def seen(D, eye, e, n):
    """Highest angle of the ground before the target, against the target's."""
    z, e0, n1, d = D
    at = lambda x, y: ndimage.map_coordinates(z, [(n1 - y) / d, (x - e0) / d], order=1)
    r = np.hypot(e - eye[0], n - eye[1])
    t = np.linspace(0.01, 1 - 60 / r, int(r / 15))
    top = at(np.array([e]), np.array([n]))[0]
    x, y = eye[0] + t * (e - eye[0]), eye[1] + t * (n - eye[1])
    return ((at(x, y) - eye[2]) / (t * r)).max() < (top + 2 - eye[2]) / r


def crop(h, dx, e0, n0, e, n):
    return bh.window(h, dx, e0, n0, e, n, M)


def prep(pdir, ldir, poses, out):
    l19, p23 = bh.Pages(Path(pdir) / "L19.pages"), bh.Pages(Path(pdir) / "L23.pages")
    D = dem(l19, 420000, 444000, 4484000, 4510000)
    z, e0, n1, d = D
    gy, gx = np.gradient(z, d)
    slope = np.hypot(gx, gy)
    rng, picks = np.random.default_rng(31), []
    for name, p in json.load(open(poses)).items():
        zg = ndimage.map_coordinates(z, [[(n1 - p["n"]) / d], [(p["e"] - e0) / d]], order=1)[0]
        eye = (p["e"], p["n"], zg + p["hag"])
        E, N = np.meshgrid(np.arange(430160, 439900, 160.0), np.arange(4490160, 4509900, 160.0))
        ok = []
        for e, n in zip(E.ravel(), N.ravel()):
            r = np.hypot(e - eye[0], n - eye[1])
            az = np.degrees(np.arctan2(e - eye[0], n - eye[1])) - p["heading_grid"]
            j, i = int((n1 - n) / d), int((e - e0) / d)
            if 300 < r < 12000 and abs((az + 180) % 360 - 180) < p["hfov"] / 2 and np.median(slope[j - 3:j + 4, i - 3:i + 4]) > .27 and seen(D, eye, e, n):
                ok.append((e, n))
        ok = [ok[k] for k in rng.permutation(len(ok))]
        t = [w for w in ok if (int(w[0] // 1000) + int(w[1] // 1000)) % 3 == 0]
        f = [w for w in ok if (int(w[0] // 1000) + int(w[1] // 1000)) % 3]
        print(name, "in view", len(ok), "of them test", len(t), flush=True)
        picks += [(name, 1, *w) for w in t[:3 * N_TEST]] + [(name, 0, *w) for w in f[:3 * N_FIT]]
    # the pages take the 2020 survey where it has ground, else 2023 (build_pages.py); the judge is the next one that has it
    L, got, count = Path(ldir), {}, {}
    S = {k: (np.load(L / f"{k}.npy", mmap_mode="r"), *np.load(L / f"{k}_m.npy")) for k in ("s450", "j450", "k450", "s451", "j451", "k451")}
    for q, (name, t, e, n) in enumerate(picks):
        have = [(k, w) for k in (("s451", "j451", "k451") if n >= 4500000 else ("s450", "j450", "k450")) if (w := crop(*S[k], e, n)) is not None]
        u, v = bh.face4(np.array([[e]]), np.array([[n]]))
        i0, j0 = int(u[0, 0] * 2 ** 23) - 128, int(v[0, 0] * 2 ** 23) - 128
        c = p23.cells(i0, j0, 256, 256)
        if len(have) > 1 and not np.isnan(c).any():
            got[q] = (have[0][1], have[1][1], c, i0, j0, have[0][0] + have[1][0])
    keep = []
    for q, (name, t, e, n) in enumerate(picks):
        if q in got and count.get((name, t), 0) < (N_TEST if t else N_FIT):
            count[name, t] = count.get((name, t), 0) + 1
            keep.append(q)
    print("windows with both surveys:", count)
    np.savez(out, meta=np.array([(picks[q][0], *map(str, picks[q][1:]), got[q][5]) for q in keep]), src=np.array([got[q][0] for q in keep]),
             judge=np.array([got[q][1] for q in keep]), cells=np.array([got[q][2] for q in keep]), ij=np.array([got[q][3:5] for q in keep]))


def overlap(pdir, ldir, out):
    p23, rng, K = bh.Pages(Path(pdir) / "L23.pages"), np.random.default_rng(31), []
    for k in ("450", "451"):
        A, B = (np.load(Path(ldir) / f"{x}{k}.npy", mmap_mode="r") for x in "sj")
        _, e0, n0 = np.load(Path(ldir) / f"s{k}_m.npy")
        I = np.argwhere(np.isfinite(A[80:-80:40, 80:-80:40]) & np.isfinite(B[80:-80:40, 80:-80:40]))
        got = [0, 0]
        for r, q in I[rng.permutation(len(I))]:
            e, n = e0 + 80 + 40 * q, n0 - 80 - 40 * r
            t = int((int(e // 1000) + int(n // 1000)) % 3 == 0)
            if got[t] >= (10, 8)[1 - t] or any(abs(e - o[2]) < 130 and abs(n - o[3]) < 130 for o in K):
                continue
            a, b = crop(A, 1.0, e0, n0, e, n), crop(B, 1.0, e0, n0, e, n)
            if a is None or b is None or np.isnan(a).any() or np.isnan(b).any():
                continue
            gy, gx = np.gradient(np.array(a, float))
            u, v = bh.face4(np.array([[e]]), np.array([[n]]))
            ij = (int(u[0, 0] * 2 ** 23) - 128, int(v[0, 0] * 2 ** 23) - 128)
            c = p23.cells(*ij, 256, 256)
            if np.median(np.hypot(gx, gy)) < .27 or np.isnan(c).any():
                continue
            K.append(("overlap", t, e, n, f"s{k}j{k}", a, b, c, ij))
            got[t] += 1
    print("windows", len(K), "test", sum(k[1] for k in K))
    np.savez(out, meta=np.array([tuple(map(str, k[:5])) for k in K]), **{m: np.array([k[i] for k in K]) for i, m in ((5, "src"), (6, "judge"), (7, "cells"), (8, "ij"))})


def lattice(e, n, ij, dx, size, shift, level=23):
    """Cell coordinates (sample k at k) of points on a dx grid of `size` m, survey coordinates moved by `shift`."""
    k = int(size / dx)
    E, N = np.meshgrid(e - size / 2 + (np.arange(k) + .5) * dx, n + size / 2 - (np.arange(k) + .5) * dx)
    u, v = bh.face4(E + shift[0], N + shift[1])
    s = 2.0 ** level
    m = 2 ** (level - 23)
    return u * s - ij[0] * m - .5, v * s - ij[1] * m - .5


def read(c, x, y, a):
    """Cubic of parameter a (Keys), or the interpolating cubic spline for a = None."""
    if a is None:
        return ndimage.map_coordinates(c, [y, x], order=3, mode="nearest")
    i, j = np.floor(x).astype(int), np.floor(y).astype(int)
    k = lambda t: np.where(np.abs(t) < 1, ((a + 2) * np.abs(t) - (a + 3)) * t * t + 1, a * (((np.abs(t) - 5) * np.abs(t) + 8) * np.abs(t) - 4))
    return sum(k(y - j - q) * k(x - i - p) * c[np.clip(j + q, 0, c.shape[0] - 1), np.clip(i + p, 0, c.shape[1] - 1)] for q in range(-1, 3) for p in range(-1, 3))


def normals(h, dx=1.0):
    gy, gx = np.gradient(h, dx)
    n = np.dstack([-gx, gy, np.ones_like(gx)])[1:-1, 1:-1]
    return n / np.linalg.norm(n, axis=2, keepdims=True)


def table(path):
    Z = np.load(path)
    meta, src, jud, cells, ij = (Z[k] for k in ("meta", "src", "judge", "cells", "ij"))
    test = meta[:, 1] == "1"
    en = meta[:, 2:4].astype(float)
    src, jud = src.astype(np.float64), jud.astype(np.float64)
    # the pages are the survey moved to ITRF2014: find that shift from the survey itself, on fit windows
    from scipy.optimize import minimize
    c8 = slice(24, 152)
    def off(s, w):
        x, y = lattice(*en[w], ij[w], 1.0, M, s)
        d = (read(cells[w], x, y, None) - src[w])[c8, c8]
        return d.std()
    fit = np.flatnonzero(~test)
    s = minimize(lambda s: np.mean([off(s, w) for w in fit[:6]]), [-1.0, 0.5], method="Nelder-Mead", options=dict(xatol=.005, fatol=1e-6)).x
    print("shift survey to pages, m:", s.round(3), " page against its own survey, mm:", np.round([1e3 * off(s, w) for w in range(len(en))]).astype(int))
    # the judge lies beside the pages' survey by a constant shift (another datum): from fit windows where the two agree
    rr, qq = np.mgrid[0:M, 0:M].astype(float)
    moved = lambda w, d: ndimage.map_coordinates(src[w], [rr - d[1], qq + d[0]], order=3, mode="nearest")
    apart = lambda d, w: (moved(w, d) - jud[w])[c8, c8].std()
    reg = [min((minimize(apart, d, args=(w,), method="Nelder-Mead", options=dict(xatol=.02, fatol=1e-4)) for d in ([-.4, .8], [0.0, 0.1])), key=lambda o: o.fun) for w in fit]
    g = np.median([o.x for o in reg if o.fun < .2], 0)
    floor = np.array([(moved(w, g) - jud[w])[c8, c8].std() for w in range(len(en))])
    print("shift judge to survey, m:", g.round(2), " surveys apart, mm:", (1e3 * floor).astype(int))
    src0, src = src, np.array([moved(w, g) for w in range(len(en))])
    s0, s = s, s + g
    # gain for the inverse filter with a noise limit: fit windows, spline read against the judge
    k = np.hypot(np.fft.fftfreq(M)[:, None], np.fft.fftfreq(M)[None])
    H = np.hanning(M)[:, None] * np.hanning(M)[None]
    yx = np.indices((M, M)).reshape(2, -1)
    A = np.c_[yx.T, np.ones(M * M)]
    flat = lambda h: h - (A @ np.linalg.lstsq(A, h.ravel(), rcond=None)[0]).reshape(M, M)
    nb = np.minimum((k * 40).astype(int), 28)
    num, den, pj, ns, nsj = (np.zeros(29) for _ in range(5))
    for w in fit[floor[fit] < .3]:
        x, y = lattice(*en[w], ij[w], 1.0, M, s)
        P, J, S = (np.fft.fft2(flat(q) * H) for q in (read(cells[w], x, y, None), jud[w], src[w]))
        g = 1 / np.mean(np.abs(J[(k > .1)]) ** 2)
        np.add.at(num, nb, g * (P * J.conj()).real); np.add.at(den, nb, g * np.abs(P) ** 2); np.add.at(pj, nb, g * np.abs(J) ** 2)
        np.add.at(ns, nb, g * np.abs(S) ** 2); np.add.at(nsj, nb, g * (S * J.conj()).real)
    gain = num / den
    print("wave m      ", " ".join("%5.1f" % (1 / ((b + .5) / 40)) for b in range(4, 21)))
    print("gain        ", " ".join("%5.2f" % gain[b] for b in range(4, 21)))
    print("page-judge coherence^2", " ".join("%5.2f" % (num[b] ** 2 / den[b] / pj[b]) for b in range(4, 21)))
    print("survey-judge coherence^2", " ".join("%5.2f" % (nsj[b] ** 2 / ns[b] / pj[b]) for b in range(4, 21)))
    unit, res = bh.noise_unit(), {}
    edges = np.array([2.0, 2 ** 1.5, 4.0, 8.0])
    for w in range(len(en)):
        J = jud[w]
        fine = lattice(*en[w], ij[w], .5, M, s)
        post = lattice(*en[w], ij[w], 1.0, M, s)
        # level 24 made from the same survey, half the cell, as build_pages.py samples it
        def reads(p):
            r = {"CR": read(cells[w], *p, -.5), "Keys -0.75": read(cells[w], *p, -.75), "Keys -1": read(cells[w], *p, -1.0), "spline": read(cells[w], *p, None)}
            return r
        a, b = reads(post), reads(fine)
        # inverse of lattice(): survey posts at level 24 cell centres, by a local linear map
        x, y = lattice(*en[w], ij[w], 1.0, M, s0, 24)
        K = np.c_[x.ravel() - x[88, 88], y.ravel() - y[88, 88]]
        r, c = np.indices((M, M)) - 88.0
        T = np.linalg.lstsq(np.c_[K, np.ones(K.shape[0])], np.c_[r.ravel(), c.ravel()], rcond=None)[0]
        jj, ii = np.mgrid[0:512, 0:512]
        q = np.c_[ii.ravel() - x[88, 88], jj.ravel() - y[88, 88], np.ones(ii.size)] @ T + 88
        c24 = ndimage.map_coordinates(src0[w], q.T, order=3, mode="nearest").reshape(512, 512)
        a["level 24"] = read(c24, *lattice(*en[w], ij[w], 1.0, M, s, 24), -.5)
        b["level 24"] = read(c24, *lattice(*en[w], ij[w], .5, M, s, 24), -.5)
        G = np.interp(k, (np.arange(29) + .5) / 40, gain)
        sp = a["spline"]; tilt = sp - flat(sp)
        a["inverse"] = np.fft.ifft2(np.fft.fft2(flat(sp)) * G).real + tilt
        G2 = np.interp(np.hypot(np.fft.fftfreq(2 * M, .5)[:, None], np.fft.fftfreq(2 * M, .5)[None]), (np.arange(29) + .5) / 40, gain)
        t2 = np.kron(tilt, np.ones((2, 2)))
        b["inverse"] = np.fft.ifft2(np.fft.fft2(b["spline"] - t2) * G2).real + t2
        fin = 1.0 / 512  # metres per finest unit, near enough for the amplitude
        def noise(p, z, d, waves):
            gy, gx = np.gradient(z, d)
            return bh.refine((p[0] + 4096) * 512, (p[1] + 4096) * 512, fin, np.hypot(gx, gy), unit, waves)
        n1, n2 = noise(post, a["CR"], 1.0, range(6, 10)), noise(fine, b["CR"], .5, range(6, 10))
        f1, f2 = .6 * noise(post, a["CR"], 1.0, [10]), .6 * noise(fine, b["CR"], .5, [10])
        rows = {"tip: CR + noise": (a["CR"] + n1, b["CR"] + n2), "fill: CR + noise + 2.4 m": (a["CR"] + n1 + f1, b["CR"] + n2 + f2), "CR, no noise": (a["CR"], b["CR"])}
        for m in ("Keys -0.75", "Keys -1", "spline", "inverse", "level 24"):
            rows[m + ", no noise"] = (a[m], b[m])
            rows[m + " + noise"] = (a[m] + n1, b[m] + n2)
        rows["floor: the pages' own survey"] = (src[w], None)
        cc = slice(24, 152)
        B = bh.bands(J[cc, cc], 1.0, edges)
        nj = normals(J[cc, cc])
        for m, (h, hf) in rows.items():
            d = (h - J)[cc, cc]
            hc = h[cc, cc]
            r = bh.bands(hc, 1.0, edges) if hf is None else bh.bands(hf[48:304, 48:304], .5, edges)
            ang = np.degrees(np.arccos(np.clip((normals(hc) * nj).sum(2), -1, 1)))
            hp = d - ndimage.uniform_filter(d, 9)
            res.setdefault(m, []).append([1e3 * d.std(), 1e3 * hp.std(), np.sqrt((ang ** 2).mean()), *(r / B), *bh.slopes(hc, 1.0), *bh.slopes(J[cc, cc], 1.0)])
    agree = floor < .3
    for t, name in (g for g in ((test & agree, "TEST, surveys within 0.3 m"), (test & ~agree, "TEST, cliffs, surveys further apart"), (~test & agree, "fit, within 0.3 m")) if g[0].any()):
        print("\n%s, %d windows (judge: another survey) RMS mm | under 9 m, mm | slope err deg | relief 2-2.8, 2.8-4, 4-8 m | slope quantiles .1 .25 .5 .75 .9 .99, less the judge's" % (name, t.sum()))
        for m, v in res.items():
            v = np.array(v)[t]
            q = np.sqrt((v[:, :3] ** 2).mean(0))
            print("%-32s %7.1f %7.1f %7.2f   " % (m, *q), " ".join("%.2f" % g for g in np.exp(np.log(v[:, 3:6]).mean(0))), "  ", " ".join("%+.1f" % g for g in (v[:, 6:12] - v[:, 12:]).mean(0)))
    print("\nper test window: pose, E, N, RMS under 9 m of tip, fill, spline, level 24, floor")
    for w in np.flatnonzero(test):
        print(*meta[w][[0, 2, 3, 4]], " ".join("%.0f" % res[m][w][1] for m in ("tip: CR + noise", "fill: CR + noise + 2.4 m", "spline, no noise", "level 24, no noise", "floor: the pages' own survey")))


if __name__ == "__main__":
    {"prep": prep, "overlap": overlap, "table": table}[sys.argv[1]](*sys.argv[2:])
