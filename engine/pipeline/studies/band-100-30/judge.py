"""GLO-30, GLO-30 + fill and lidar on held-out windows, all on level-19 cells.
    python judge.py g19.npz libffi.so [--jpg OUT.jpg] [--set fit|test]"""
import argparse, ctypes, time
import numpy as np
from residual import mosaic, smooth, grad, split, bands, M

ap = argparse.ArgumentParser()
ap.add_argument("npz"); ap.add_argument("lib"); ap.add_argument("--jpg"); ap.add_argument("--set", default="fit")
a = ap.parse_args()
T, G, o = mosaic(np.load(a.npz))
F = ctypes.CDLL(a.lib).fill_c
F.argtypes = [ctypes.c_size_t, ctypes.c_uint32, ctypes.c_uint32] + [ctypes.c_void_p] * 3 + [ctypes.c_uint32]
metric = np.array([M[0, 0], M[1, 0], M[0, 1], M[1, 1]], np.float32)


Q = 128  # GUARD


# One 1280 cell (21 km) square with the most steep ground. Holes are far cliffs: nothing reaches
# farther than Q cells.
side = 1280
v = np.where(np.isfinite(G), np.hypot(*grad(np.nan_to_num(G))), 0); v[v > 2] = 0
I = np.pad(v.cumsum(0).cumsum(1), ((1, 0), (1, 0)))
S = I[side::64, side::64] - I[:-side:64, side::64] - I[side::64, :-side:64] + I[:-side:64, :-side:64]
r, c = np.unravel_index(S.argmax(), S.shape)
o = o + np.array([c, r]) * 64
T, G = T[r * 64:r * 64 + side, c * 64:c * 64 + side], G[r * 64:r * 64 + side, c * 64:c * 64 + side]
H = np.ascontiguousarray(np.nan_to_num(G), np.float32)
ADD = np.empty_like(H)
t0 = time.time()
F(side, int(o[0]), int(o[1]), metric.ctypes.data, H.ctypes.data, ADD.ctypes.data, 1)
print(f"{side}^2 cells in {time.time() - t0:.1f} s")


def fill(y, x, n):
    return ADD[y:y + n, x:x + n].astype(float)


def form(h):
    """Slope quantiles; slope of the detail along over across the fall; skew of the detail; curvature along, across."""
    b = smooth(h, 3); ge, gn = grad(b); s = np.hypot(ge, gn) + 1e-6
    q = np.degrees(np.arctan(np.quantile(np.hypot(*grad(h)), [.1, .5, .9, .99])))
    d = h - b; de, dn = grad(d); c = slice(8, -8), slice(8, -8)
    al, ac = (de * ge + dn * gn) / s, (-de * gn + dn * ge) / s
    return [*q, np.sqrt((al[c] ** 2).mean() / (ac[c] ** 2).mean()), (d[c] ** 3).mean() / (d[c] ** 2).mean() ** 1.5,
            (d[c] ** 4).mean() / (d[c] ** 2).mean() ** 2]


# Where is it rough? Local RMS of the detail (6 cells) per rise over run, on ground over 12 degrees.
hp = lambda h: smooth((h - smooth(h, 3)) ** 2, 6) ** .5
t_, g_ = np.nan_to_num(T), np.nan_to_num(G)
s_ = np.hypot(*grad(smooth(g_, 3)))
fine = smooth(np.isfinite(T).astype(float), 9) > .9999
sel = np.zeros_like(fine); sel[Q:-Q, Q:-Q] = True
for y in range(0, side, 64):
    for x in range(0, side, 64):
        sel[y:y + 64, x:x + 64] &= split(o, y, x, 64)[0] == a.set
sel &= fine & (s_ > .21) & (s_ < 1)
l_ = {k: np.log(np.maximum(hp(v)[sel], .02) / s_[sel]) for k, v in (("lidar", t_), ("GLO", g_), ("fill", g_ + ADD))}
print("GLO own detail per rise over run, median %.2f m" % np.exp(np.median(l_["GLO"])))
for k in ("GLO", "fill"):
    print(f"where it is rough: {k} against lidar r = {np.corrcoef(l_[k], l_['lidar'])[0, 1]:.2f}, spread {l_[k].std():.2f} (lidar {l_['lidar'].std():.2f})")
rows = {}
for y in range(Q, T.shape[0] - 128 - Q, 128):
    for x in range(Q, T.shape[1] - 128 - Q, 128):
        if not (np.isfinite(G[y - Q:y + 128 + Q, x - Q:x + 128 + Q]).all()) or split(o, y, x)[0] != a.set:
            continue
        t, g = T[y:y + 128, x:x + 128], G[y:y + 128, x:x + 128]
        s = np.degrees(np.arctan(np.median(np.hypot(*grad(smooth(g, 3))))))
        k = np.searchsorted([3, 7, 13, 20, 26, 30, 45], s)
        f = fill(y, x, 128); d8 = f.reshape(16, 8, 16, 8).mean((1, 3))
        rows.setdefault(k, []).append((s, y, x, bands(t, g), bands(t, g + f), form(t), form(g), form(g + f), f.std(), d8.std()))
print("RMS as a share of lidar, bands 38-54 54-76 76-108 108-152 152-216 | slope p10 p50 p90 p99, along/across, skew, kurtosis")
for k in sorted(rows):
    r = rows[k]
    m = lambda i, c: np.mean([q[i][:, c] for q in r], 0) ** .5
    L = m(3, 0)
    print(f"-- {['<3','3-7','7-13','13-20','20-26','26-30','30+','x'][k]} deg, {len(r)} windows. added RMS {np.mean([q[8] for q in r]):.2f} m, its mean over 8x8 cells {np.mean([q[9] for q in r]):.3f} m")
    for nm, p, i in (("lidar", L, 5), ("GLO", m(3, 1), 6), ("fill", m(4, 1), 7)):
        print("   %-6s" % nm, " ".join("%.2f" % v for v in (p / L)[:5]), "|", " ".join("%6.2f" % v for v in np.mean([q[i] for q in r], 0)))
if a.jpg:
    from PIL import Image, ImageDraw
    pick = [max(rows[k], key=lambda q: q[0]) for k in sorted(rows)[-4:]]
    sheet = Image.new("L", (3 * 520, len(pick) * 540), 255); dr = ImageDraw.Draw(sheet)
    for r, q in enumerate(pick):
        y, x = q[1], q[2]
        g = G[y:y + 128, x:x + 128]
        for c, (nm, h) in enumerate((("GLO-30 (today)", g), ("GLO-30 + fill", g + fill(y, x, 128)), ("lidar", T[y:y + 128, x:x + 128]))):
            e, n = grad(h); sh = (-e * -.5 + -n * .5 + .707) / np.sqrt(e * e + n * n + 1) / np.sqrt(.5 + .5)
            im = Image.fromarray(np.uint8(np.clip(sh, 0, 1) * 255)[::-1, ::-1].T.copy()).resize((510, 510), Image.BICUBIC)
            sheet.paste(im, (c * 520, r * 540 + 20)); dr.text((c * 520 + 4, r * 540 + 4), f"{nm}, {q[0]:.0f} deg, 2.2 km, {a.set}", fill=0)
    sheet.save(a.jpg, quality=85)
