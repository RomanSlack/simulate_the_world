#!/usr/bin/env python3
"""Engine vs engine (or engine vs downsampled reference): does a cost change move the picture?
Usage: python3 cmp.py <a.f32> <b.f32> <WxH of a> [scale of b, default 1] [exposure, default from 1.0]
Prints the mean luminance ratio b/a on ground pixels, the 8 x 8 block footprint luma step (8-bit display
levels, ACES + sRGB as the camera observer) b minus a: mean and p95 of |step|, and per row band ratios."""
import sys

import numpy as np

pa, pb, res = sys.argv[1:4]
s = int(sys.argv[4]) if len(sys.argv) > 4 else 1
expo = float(sys.argv[5]) if len(sys.argv) > 5 else 1.0
w, h = map(int, res.split("x"))
a = np.fromfile(pa, dtype=np.float32).reshape(h, w, 3)
b = np.fromfile(pb, dtype=np.float32).reshape(h // s, w // s, 3)
if s > 1:
    a = a[: h // s * s, : w // s * s].reshape(h // s, s, w // s, s, 3).mean((1, 3))
lum = np.array([0.2126, 0.7152, 0.0722])


def disp(x):
    x = x * expo
    t = np.clip((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0, 1)
    t = np.where(t <= 0.0031308, 12.92 * t, 1.055 * np.power(np.maximum(t, 1e-9), 1 / 2.4) - 0.055)
    return 255 * (t @ lum)


la, lb = a @ lum, b @ lum
m = la > 0  # all pixels
print(f"mean lum a {la.mean():.5f} b {lb.mean():.5f} ratio b/a {lb.mean() / la.mean():.4f}")
bs = 8
H, W = la.shape[0] // bs, la.shape[1] // bs
ba = a[: H * bs, : W * bs].reshape(H, bs, W, bs, 3).mean((1, 3))
bb = b[: H * bs, : W * bs].reshape(H, bs, W, bs, 3).mean((1, 3))
st = disp(bb) - disp(ba)
print(f"block luma step b-a: mean {st.mean():+.3f}  |step| p95 {np.percentile(np.abs(st), 95):.3f}  max {np.abs(st).max():.2f} levels")
pd = np.abs(disp(b) - disp(a))
print(f"pixel |dY'|: mean {pd.mean():.3f}, >2 levels {100 * (pd > 2).mean():.2f}% of pixels")
rows = la.shape[0]
for k in range(8):
    r0, r1 = rows * k // 8, rows * (k + 1) // 8
    x, y = la[r0:r1].mean(), lb[r0:r1].mean()
    print(f"rows {r0:4d}-{r1:4d} ratio {y / max(x, 1e-12):.4f}")
