"""Along and across ridge crests, on the crest line itself.

    python crests_along.py OUT.npy WEST NORTH SEED COUNT      # writes traces OUT_tSEED.npz
    python crests_along.py report A.npz B.npz ...             # tables, fit and test apart

A trace follows the crest of the coarse surface (32 m cell means) for 128 m. Every metre the lidar crest is
the highest point within 12 m to either side: the skyline of somebody who looks square at the ridge.
"""
import sys

import numpy as np
from scipy import ndimage

from crests_measure import L, coarse, fields, windows

N, HALF, REACH = 128, 24, 12


def traces(h, rng, want=3, strips=False):
    c = coarse(h)
    f = fields(c)
    ok = (f["k"] * L > .3) & (f["d"] < 1.0) & (f["k2"] < f["k"] * .5)
    ok[:150] = ok[-150:] = ok[:, :150] = ok[:, -150:] = False
    ys, xs = np.nonzero(ok)
    out = []
    if len(ys) == 0:
        return out
    samp = lambda a, y, x: ndimage.map_coordinates(a, [y, x], order=1)
    # axis of the crest: at right angles to dir; signed distance vector to the crest
    vx, vy = -f["dirx"] * f["d"], f["diry"] * f["d"]      # step (columns, rows) towards the crest
    used = np.zeros_like(ok)
    for _ in range(want * 3):
        i = rng.integers(len(ys))
        y0, x0 = float(ys[i]), float(xs[i])
        if used[int(y0), int(x0)]:
            continue
        half = []
        for sgn in (1, -1):
            y, x, line, last = y0, x0, [], None
            for s in range(N // 2):
                yi, xi = int(round(y)), int(round(x))
                if not (HALF + 2 < yi < h.shape[0] - HALF - 2 and HALF + 2 < xi < h.shape[1] - HALF - 2):
                    break
                if f["k"][yi, xi] * L < .2 or f["d"][yi, xi] > 6:
                    break
                line.append((y, x))
                tx, ty = f["diry"][yi, xi], f["dirx"][yi, xi]    # along the crest in (col, row)
                n = np.hypot(tx, ty) + 1e-9
                tx, ty = tx / n, ty / n
                if last is None:
                    tx, ty = tx * sgn, ty * sgn
                elif tx * last[0] + ty * last[1] < 0:
                    tx, ty = -tx, -ty
                if last is not None:
                    tx, ty = .8 * last[0] + .2 * tx, .8 * last[1] + .2 * ty
                    n = np.hypot(tx, ty)
                    tx, ty = tx / n, ty / n
                last = (tx, ty)
                x, y = x + tx + .3 * np.clip(vx[yi, xi], -2, 2), y + ty + .3 * np.clip(vy[yi, xi], -2, 2)
            half.append(line)
        line = np.array(half[1][::-1] + half[0][1:])
        if len(line) < N - 1:
            continue
        line = line[:N - 1]
        line = np.vstack([line, 2 * line[-1:] - line[-2:-1]])
        t = np.gradient(ndimage.gaussian_filter1d(line, 6, axis=0), axis=0)
        t /= np.hypot(t[:, 0], t[:, 1])[:, None]
        ny, nx = -t[:, 1], t[:, 0]                              # (row, col) of the normal
        o = np.arange(-HALF, HALF + 1)
        Y, X = line[:, :1] + ny[:, None] * o, line[:, 1:] + nx[:, None] * o
        P, Q = samp(h, Y, X), samp(c, Y, X)
        for yy, xx in line.astype(int)[::4]:
            used[max(yy - 20, 0):yy + 20, max(xx - 20, 0):xx + 20] = True
        # lee: the side that looks east to north-east (wind from west to south-west)
        east = float((nx).mean())
        north = float((-ny).mean())
        out.append((P.astype(np.float32), Q.astype(np.float32), east, north) + ((Y, X, c),) * strips)
    return out


def report(paths):
    P, Q, E, No, T, Z = [], [], [], [], [], []
    for p in paths:
        z = np.load(p)
        for k, l in zip("PQENTZ", (P, Q, E, No, T, Z)):
            l.append(z[k])
    P, Q, E, No, T, Z = map(np.concatenate, (P, Q, E, No, T, Z))
    o = np.arange(-HALF, HALF + 1)
    core = np.abs(o) <= REACH
    top, ctop = P[:, :, core].max(2), Q[:, :, core].max(2)
    flank = np.degrees(np.arctan((np.abs(P[:, :, 2:] - P[:, :, :-2]) / 2)))
    flank = np.quantile(flank[:, :, [6, 10, 14, 32, 36, 40]].reshape(len(P), -1), .5, axis=1)
    r = top - ctop
    print("traces", len(P), "test", int(T.sum()))
    for split in (0, 1):
        for name, lo, hi in (("soft <28", 0, 28), ("28-36", 28, 36), ("36-45", 36, 45), (">45", 45, 90)):
            m = (flank >= lo) & (flank < hi) & (T == split)
            if m.sum() < 8:
                print("test" if split else "fit", name, "n", int(m.sum()))
                continue
            a, oc = r[m][:, :], []
            a = a.reshape(m.sum(), -1)
            for _ in range(6):
                b = (a[:, ::2] + a[:, 1::2]) / 2
                e = a - b.repeat(2, 1)
                oc.append(np.sqrt((e ** 2).mean()))
                a = b
            u = np.arange(N) - (N - 1) / 2
            raw = top[m] - u * (top[m] @ u / (u @ u))[:, None]     # plunge taken out
            s1 = np.degrees(np.arctan(np.abs(raw[:, 2:] - raw[:, :-2]) / 2))
            hp = r[m] - ndimage.uniform_filter1d(r[m], 17, axis=1, mode="nearest")
            sk = (hp ** 3).mean() / (hp ** 2).mean() ** 1.5
            med = ndimage.median_filter(top[m], (1, 17), mode="nearest")
            cut = med - top[m]
            depth = [.25, .5, 1, 2]
            dn = [100 / N * np.mean([ndimage.label(q > t)[1] for q in cut]) for t in depth]
            up = [100 / N * np.mean([ndimage.label(-q > t)[1] for q in cut]) for t in depth]
            # cross-section around the lidar crest
            pm = np.argmax(np.where(core, P[m], -1e9), 2)
            drops = []
            for q in (1, 2, 4, 8, 12):
                L_ = np.take_along_axis(P[m], np.clip(pm - q, 0, 2 * HALF)[..., None], 2)[..., 0]
                R_ = np.take_along_axis(P[m], np.clip(pm + q, 0, 2 * HALF)[..., None], 2)[..., 0]
                drops.append(((top[m] - L_).mean(), (top[m] - R_).mean(), top[m]))
            lee = np.sign(E[m] * .87 + No[m] * .5)             # +1: the + side looks to the lee (ENE)
            use = np.abs(E[m] * .87 + No[m] * .5) > .5
            asym = []
            for q in (2, 4, 8, 12):
                L_ = np.take_along_axis(P[m], np.clip(pm - q, 0, 2 * HALF)[..., None], 2)[..., 0].mean(1)
                R_ = np.take_along_axis(P[m], np.clip(pm + q, 0, 2 * HALF)[..., None], 2)[..., 0].mean(1)
                t = top[m].mean(1)
                ld, wd = np.where(lee > 0, t - R_, t - L_)[use], np.where(lee > 0, t - L_, t - R_)[use]
                asym.append(f"{ld.mean():.2f}/{wd.mean():.2f}")
            print("test" if split else "fit ", f"{name:9s} n {int(m.sum()):4d} z {Z[m].mean():.0f} lost {r[m].mean():+.2f}±{r[m].std():.2f} m"
                  f" | along octaves 1-32 m:", " ".join(f"{v:.3f}" for v in oc),
                  "| slope along p50/90/99", " ".join(f"{v:.1f}" for v in np.quantile(s1, [.5, .9, .99])),
                  f"| skew {sk:+.2f} | per 100 m deeper than .25 .5 1 2:", " ".join(f"{v:.2f}" for v in dn), "higher:", " ".join(f"{v:.2f}" for v in up))
            # 32 m pieces of the line: is the coarse crest a saddle there?
            cc, rr = ctop[m].reshape(-1, 4, 32), hp.reshape(-1, 4, 32)
            bend = cc[..., 0] + cc[..., -1] - 2 * cc[..., 15:17].mean(-1)
            tilt = np.abs(cc[..., -1] - cc[..., 0]) / 31
            v = np.sqrt((rr ** 2).mean(-1))
            sad, dom = (bend > .4) & (tilt < .2), (bend < -.4) & (tilt < .2)
            print(f"        rough part (< 17 m) rms in saddles {v[sad].mean() if sad.any() else 0:.3f} (n {int(sad.sum())}), on knobs {v[dom].mean() if dom.any() else 0:.3f} (n {int(dom.sum())}), all {v.mean():.3f}")
            print("        drop at 1 2 4 8 12 m:", " ".join(f"{(a + b) / 2:.2f}" for a, b, _ in drops), "| lee/wind at 2 4 8 12:", " ".join(asym), "n", int(use.sum()))


if __name__ == "__main__":
    if sys.argv[1] == "report":
        report(sys.argv[2:])
    else:
        w0, n0, seed, count = float(sys.argv[2]), float(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5])
        rng = np.random.default_rng(1000 + seed)
        P, Q, E, No, T, Z = [], [], [], [], [], []
        for x, y, e, n, h in windows(sys.argv[1], w0, n0, seed=seed, count=count):
            for p, q, ea, no in traces(h, rng):
                P.append(p); Q.append(q); E.append(ea); No.append(no)
                T.append((int(e // 1000) + int(n // 1000)) % 3 == 0); Z.append(p.mean())
        np.savez(sys.argv[1].replace(".npy", f"_t{seed}.npz"), P=P, Q=Q, E=E, N=No, T=T, Z=Z)
        print(sys.argv[1], seed, "traces", len(P))
