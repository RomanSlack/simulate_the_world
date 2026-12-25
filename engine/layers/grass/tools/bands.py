#!/usr/bin/env python3
"""Mean colour of the ground in 10 m distance bands (evaluation only, ADR 0181).

BANDS is a render with STW_GRASS_DEBUG=7 (one bit of the band number per channel), IMAGE... are
renders at the same pose. Each column is read from the bottom up and the 3-bit code unwrapped.
Prints linear mean RGB per band and the step to the band before, in percent of luminance.
Usage: bands.py BANDS IMAGE [IMAGE...] [--to 300] [--x0 0 --x1 1920]
"""
import argparse
import numpy as np
from PIL import Image

a = argparse.ArgumentParser()
a.add_argument("bands"); a.add_argument("images", nargs="+")
a.add_argument("--to", type=int, default=300); a.add_argument("--x0", type=int, default=0); a.add_argument("--x1", type=int, default=100000)
a = a.parse_args()
load = lambda p: np.asarray(Image.open(p).convert("RGB"), dtype=np.float64)
lin = lambda v: np.where(v / 255 <= .04045, v / 255 / 12.92, ((v / 255 + .055) / 1.055) ** 2.4)
b = load(a.bands)
code = ((b > 128) * np.array([1, 2, 4])).sum(axis=2)
h, w = code.shape
band = np.full((h, w), -1)
cur = code[h - 1].copy()  # nearest ground: band 0 to 7 as read
lost = np.zeros(w, int)
band[h - 1] = cur
for y in range(h - 2, -1, -1):
    # a new code counts once it holds for two rows: smoothed edges pass through other colours
    step = np.where((y > 0) & (code[y] == code[max(y - 1, 0)]), (code[y] - cur) % 8, 0)
    ok = (step >= 1) & (step <= 3)
    lost = np.where(step > 3, lost + 1, np.where(ok, 0, lost))  # sky, trees: the code breaks
    cur = np.where(ok & (lost < 6), cur + step, cur)
    band[y] = np.where(lost < 6, cur, -1)
band[:, :a.x0] = -1; band[:, a.x1:] = -1
Y = np.array([.2126, .7152, .0722])
for p in a.images:
    im = lin(load(p)); prev = None
    print(p)
    for k in range(a.to // 10):
        m = band == k
        if m.sum() < 400:
            continue
        rgb = im[m].mean(axis=0); y = rgb @ Y
        cv = im[m] @ Y
        print(f"  {k*10:4d} m  n {m.sum():7d}  rgb {rgb[0]:.4f} {rgb[1]:.4f} {rgb[2]:.4f}  r/g {rgb[0]/rgb[1]:.3f} b/g {rgb[2]/rgb[1]:.3f}  Y {y:.4f}" + (f"  step {100*(y/prev-1):+.1f}%" if prev else "") + f"  cv {cv.std()/y:.2f}")
        prev = y
