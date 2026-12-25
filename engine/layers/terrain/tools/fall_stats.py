"""Waterfall and gorge numbers from lidar along the river product's centrelines.

    python creek_stats.py c.npz        stations 1 m apart (tool of form-creeks)
    python fall_stats.py c.npz         falls, spacing, mean profile and sections, by split

A fall: the water loses at least 0.8 m at more than 0.55 m per m, the rule of water-rivers/src/falls.rs.
"""
import sys

import numpy as np
from scipy.ndimage import gaussian_filter1d

AT = np.array([0, 1, 2, 3, 4, 6, 8, 12, 16, 24, 32])
MID = 64
f = lambda a: " ".join(f"{t:.2f}" for t in np.atleast_1d(a))


def falls(z):
    """Runs of stations where the water falls more than 0.55 m per m: first, last, drop."""
    d = -np.diff(z)
    k = np.r_[0, (d > 0.55).astype(int), 0]
    for a, b in zip(np.where(np.diff(k) == 1)[0], np.where(np.diff(k) == -1)[0]):
        if z[a] - z[b] >= 0.8:
            yield a, b, z[a] - z[b]


def main(path):
    d = np.load(path)
    rows, sec, crs = d["rows"], d["sec"][:, 0], d["sec"][:, 1]
    F, L = [], []
    cut = np.r_[0, np.where((np.diff(rows[:, 0]) != 0) | (np.diff(rows[:, 1]) < 0) | (np.diff(rows[:, 1]) > 3))[0] + 1, len(rows)]
    for a, b in zip(cut[:-1], cut[1:]):
        if b - a < 100 or not np.isfinite(sec[a:b, MID]).all():
            continue
        r, S, C = rows[a:b], sec[a:b].astype(float), crs[a:b].astype(float)
        z = np.minimum.accumulate(S[:, MID])
        g = -np.gradient(gaussian_filter1d(z, 16, mode="nearest"))
        test = (r[:, 2] // 1000 + r[:, 3] // 1000).astype(int) % 3 == 0
        w = list(falls(z))
        for lo in range(0, b - a - 99, 100):  # share of the fall lost at falls, by slope
            t = slice(lo, lo + 100)
            n = [x for x in w if lo <= x[0] < lo + 100]
            L.append((test[lo + 50], (z[lo] - z[lo + 99]) / 99, len(n), sum(x[2] for x in n), np.median(r[t, 4])))
        for x, y, h in w:
            if x < 40 or y > b - a - 41:
                continue
            i = np.arange(x - 40, x + 41)
            j = np.arange(y - 40, y + 41)
            up = np.fmin(S[:, MID:], S[:, MID::-1])
            F.append(dict(test=test[x], h=h, run=y - x, s=g[x], w=r[x, 4], q=r[x, 5], e=r[x, 2], n=r[x, 3],
                          lip=z[i] - z[x], toe=z[j] - z[y],
                          sec=[(np.nanmean([S[k, MID:], S[k, MID::-1]], 0) - z[k])[2 * AT] for k in (x - 20, x - 10, x - 3, x, y, y + 3, y + 10, y + 20)],
                          low=[(up[k] - z[k])[2 * AT] for k in (x - 10, y + 3, y + 10)],
                          crs=C[x, MID] - z[x], crt=C[y, MID] - z[y]))
    L = np.array(L, float)
    print("stations", len(rows), "falls", len(F))
    for t in (0, 1):
        for lo, hi in ((.03, .06), (.06, .1), (.1, .15), (.15, .2), (.2, .3), (.3, .45), (.45, .8)):
            m = (L[:, 0] == t) & (L[:, 1] >= lo) & (L[:, 1] < hi)
            if m.sum() > 2:
                k = L[m]
                print(("fit ", "test")[t], f"slope {lo}-{hi}: {m.sum()} windows, falls per 100 m {k[:,2].mean():.2f}, share of the drop {k[:,3].sum()/(k[:,1].sum()*99):.3f}, mean height {k[:,3].sum()/max(k[:,2].sum(),1):.2f}, width {np.median(k[:,4]):.2f}")
    for t in (0, 1):
        for lo, hi in ((.8, 1.5), (1.5, 3), (3, 30)):
            v = [x for x in F if x["test"] == t and lo <= x["h"] < hi]
            if len(v) < 5:
                continue
            md = lambda c: np.nanmedian(np.array([x[c] for x in v]), 0)
            print("\n" + ("fit ", "test")[t], f"height {lo}-{hi}: {len(v)} falls, median height {md('h'):.2f} run {md('run'):.1f} slope {md('s'):.3f} width {md('w'):.2f} coarse over lip {md('crs'):.2f} toe {md('crt'):.2f}")
            print(" first", " | ".join(f"{x['e']:.0f} {x['n']:.0f} h{x['h']:.1f}" for x in sorted(v, key=lambda x: -x['h'])[:6]))
            print(" water above the lip, 1 2 4 8 16 32 m up  ", f(md("lip")[40 - np.array([1, 2, 4, 8, 16, 32])]))
            print(" water below the toe, 1 2 4 8 16 32 m down", f(-md("toe")[40 + np.array([1, 2, 4, 8, 16, 32])]))
            for name, row in zip(("-20", "-10", "-3", "lip", "toe", "+3", "+10", "+20"), md("sec")):
                print(f" section {name:4s} at {' '.join(map(str, AT)) if name == '-20' else ''}", f(row))
            print(" lower bank -10, +3, +10", " / ".join(f(r) for r in md("low")))
    np.savez(path.replace(".npz", "_falls.npz"), F=np.array([[x[k] for k in ("test", "h", "run", "s", "w", "q", "e", "n")] for x in F], float))


main(sys.argv[1])
