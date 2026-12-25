"""What GLO-30 lacks at level 19, by slope: amount per octave, direction against the fall, skew, and how
much of it is a sharpened copy of what GLO-30 does show.   python residual.py g19.npz"""
import sys
import numpy as np, pyproj
from scipy import ndimage

M = np.array([[0.0, 15.656], [-16.743, 4.113]])  # metres (east; north) per step in (i, j) near 40.6 N 111.7 W


def mosaic(d):
    K = d["keys"]; o = K.min(0); n = (K.max(0) - o + 1) * 64
    T, G = np.full((n[1], n[0]), np.nan), np.full((n[1], n[0]), np.nan)
    for k, t, g in zip(K, d["truth"], d["glo"]):
        y, x = (k[1] - o[1]) * 64, (k[0] - o[0]) * 64
        T[y:y + 64, x:x + 64], G[y:y + 64, x:x + 64] = t, g
    return T, G, o * 64


def grad(h, s=1):
    """Gradient (east, north), rise over run."""
    dj, di = np.gradient(h)
    I = np.linalg.inv(M)  # rows: d(i,j)/d(east,north)
    return di * I[0, 0] + dj * I[1, 0], di * I[0, 1] + dj * I[1, 1]


def smooth(h, s):
    return ndimage.gaussian_filter(h, s, truncate=3)


def blocks(T, G, o, n=128, step=128):
    for y in range(0, T.shape[0] - n + 1, step):
        for x in range(0, T.shape[1] - n + 1, step):
            t = T[y:y + n, x:x + n]
            if np.isfinite(t).all():
                yield y, x


def split(o, y, x, n=128):
    from glo_vs_lidar import latlon
    la, lo = latlon(o[0] + x + n / 2, o[1] + y + n / 2)
    e, no = pyproj.Transformer.from_crs(4326, 32612, always_xy=True).transform(float(lo), float(la))
    return ("test" if (int(e // 1000) + int(no // 1000)) % 3 == 0 else "fit"), e, no


def bands(a, b, edges=(38, 54, 76, 108, 152, 216, 304)):
    n = a.shape[0]
    w = np.hanning(n)[:, None] * np.hanning(n)[None]
    y, x = np.indices(a.shape); A = np.c_[x.ravel(), y.ravel(), np.ones(n * n)]
    de = lambda h: h - (A @ np.linalg.lstsq(A, h.ravel(), rcond=None)[0]).reshape(n, n)
    fa, fb = np.fft.fft2(de(a) * w), np.fft.fft2(de(b) * w)
    f = np.fft.fftfreq(n); I = np.linalg.inv(M)
    fj, fi = f[:, None], f[None]
    k = np.hypot(fi * I[0, 0] + fj * I[1, 0], fi * I[0, 1] + fj * I[1, 1])
    c = 1 / (n ** 4 * np.mean(w ** 2)); out = []
    for s, l in zip(edges, edges[1:]):
        m = (k >= 1 / l) & (k < 1 / s)
        out.append([np.sum(np.abs(fa[m]) ** 2) * c, np.sum(np.abs(fb[m]) ** 2) * c, np.sum(np.abs(fa[m] - fb[m]) ** 2) * c, np.sum((fa[m] * fb[m].conj()).real) * c])
    return np.array(out)


if __name__ == "__main__":
    T, G, o = mosaic(np.load(sys.argv[1]))
    recs = []
    for y, x in blocks(T, G, o):
        t, g = T[y:y + 128, x:x + 128].astype(float), G[y:y + 128, x:x + 128].astype(float)
        base = smooth(g, 3)
        ge, gn = grad(base); s = np.hypot(ge, gn) + 1e-6
        d = t - g; d = d - smooth(d, 3)  # wavelengths under about 200 m
        de, dn = grad(smooth(d, .5))
        al, ac = (de * ge + dn * gn) / s, (-de * gn + dn * ge) / s
        hp = g - base
        c = slice(8, -8), slice(8, -8)
        gl = (d[c] * hp[c]).sum() / (hp[c] ** 2).sum()
        th = t - smooth(t, 3)
        recs.append((np.degrees(np.arctan(np.median(s))), split(o, y, x)[0], bands(t, g), (al[c] ** 2).mean(), (ac[c] ** 2).mean(),
                     (d[c] ** 3).mean() / (d[c] ** 2).mean() ** 1.5, (th[c] ** 3).mean() / (th[c] ** 2).mean() ** 1.5, gl, y, x))
    print(len(recs), "windows of 128 cells")
    print("slope | bands 38-54 54-76 76-108 108-152 152-216 216-304 m: lidar glo missing corr | along/across | skew missing, lidar | gain")
    for lo, hi in ((0, 1), (1, 3), (3, 7), (7, 13), (13, 20), (20, 26), (26, 30), (30, 34), (34, 45)):
        for sp in ("fit", "test"):
            r = [q for q in recs if lo <= q[0] < hi and q[1] == sp]
            if r:
                b = np.mean([q[2] for q in r], 0)
                print(f"{lo}-{hi} {sp} {len(r)} | " + " | ".join("%.2f %.2f %.2f %.2f" % (v[0] ** .5, v[1] ** .5, v[2] ** .5, v[3] / (v[0] * v[1]) ** .5) for v in b)
                      + " | %.2f | %.2f %.2f | %.2f" % (np.sqrt(np.mean([q[3] for q in r]) / np.mean([q[4] for q in r])), np.mean([q[5] for q in r]), np.mean([q[6] for q in r]), np.mean([q[7] for q in r])))
