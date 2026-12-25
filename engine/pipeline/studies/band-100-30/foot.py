"""form-hillfoot's idea: take c x curvature off GLO-30 at slope feet (block means read by an interpolator are
smoothed; b^2/24 for cells of b metres).   python foot.py g19.npz fit|test"""
import sys
import numpy as np
from scipy import ndimage
from residual import mosaic, smooth, grad, split, M

T, G, o = mosaic(np.load(sys.argv[1]))
side = 1280  # the square with the most steep ground, as in judge.py
v = np.where(np.isfinite(G), np.hypot(*grad(np.nan_to_num(G))), 0); v[v > 2] = 0
I = np.pad(v.cumsum(0).cumsum(1), ((1, 0), (1, 0)))
S = I[side::64, side::64] - I[:-side:64, side::64] - I[side::64, :-side:64] + I[:-side:64, :-side:64]
r, c = np.unravel_index(S.argmax(), S.shape)
o = o + np.array([c, r]) * 64
T, G = T[r * 64:r * 64 + side, c * 64:c * 64 + side], G[r * 64:r * 64 + side, c * 64:c * 64 + side]
ok = np.isfinite(T); t, g = np.where(ok, T, 0), np.where(ok, G, 0)
use = smooth(ok.astype(float), 9) > .9999
for y in range(0, ok.shape[0], 64):
    for x in range(0, ok.shape[1], 64):
        use[y:y + 64, x:x + 64] &= bool(ok[y, x]) and split(o, y, x, 64)[0] == sys.argv[2]


def lap(h):  # 1/m, on the skewed cells
    e, n = grad(h); return grad(e)[0] + grad(n)[1]


b = smooth(g, 3); s = np.degrees(np.arctan(np.hypot(*grad(b))))
d = t - g - 0; d = d - np.median(d[use & (s < 3)]) if (use & (s < 3)).any() else d
L = {k: lap(ndimage.gaussian_filter(g, k)) for k in (.7, 1.5, 3)}
steep_near = ndimage.maximum_filter(s, 9)
K = L[3]
places = {"foot: hollow bend, 5-25 deg, over 28 deg within 80 m": use & (s > 5) & (s < 25) & (steep_near > 28) & (K > np.quantile(K[use & (s > 5)], .8)),
          "crest: 28+ deg within 80 m, sharp bump": use & (steep_near > 28) & (K < np.quantile(K[use & (s > 5)], .1)),
          "all over 13 deg": use & (s > 13)}
for name, w in places.items():
    print(f"{name}: {w.sum()} cells. lidar minus GLO-30: mean {d[w].mean():+.2f} m, RMS {d[w].std():.2f} m")
    for k, l in L.items():
        x, y = l[w], d[w]
        c = -(x * y).sum() / (x * x).sum()  # best c in  h - c lap(h)
        out = [f"best c {c:6.1f} m2 (b = {np.sign(c) * (24 * abs(c)) ** .5:.0f} m)"]
        for b_ in (16.2, 27, 40):
            r = d + b_ * b_ / 24 * l
            out.append(f"b {b_:.0f}: mean {r[w].mean():+.2f} RMS {r[w].std():.2f}")
        r = d + c * l
        out.append(f"best: mean {r[w].mean():+.2f} RMS {r[w].std():.2f}")
        print(f"   curvature over {k} cells: " + ", ".join(out))
# curvature of the section at the foot itself
w = places["foot: hollow bend, 5-25 deg, over 28 deg within 80 m"]
print("curvature at feet (smoothed 1.5 cells), mean: lidar %.4f, GLO-30 %.4f, 1/m" % (lap(ndimage.gaussian_filter(t, 1.5))[w].mean(), L[1.5][w].mean()))
