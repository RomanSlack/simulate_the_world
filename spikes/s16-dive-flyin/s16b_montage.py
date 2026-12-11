#!/usr/bin/env python3
"""S16b: the Dive below the valley floor, as a montage of three renderers.

    s16b_montage.py plan  <W> <H>                 print the render commands' frame ranges
    s16b_montage.py build <A_png_dir> <B_dir> <C_dir> <out_dir> [--labels]

Timeline (24 fps, one log-uniform descent rate, 0.417 decades/s, the rate of S16's tilt path):
  A  S16 composite (offline CPU): 0 to 2.5 s tilt from the hero pose (pitch +5) to -60 deg,
     then descend along the view ray (frames 0 to 71)
  A->B dissolve 2.5 to 3.0 s (frames 60 to 71), camera 1.96 m to 1.21 m from the ground
  B  S10 ground, fan site (GPU): 1.96 m to 7 cm, elevation 60 to 35 deg (frames 60 to 143)
  B->C dissolve 5.18 to 5.97 s (frames 124 to 143), camera 15 cm to 7 cm
  C  S8b blade (GPU): zoom t 0.165 (15 cm) to 1.0 (10 um), microscope look below 100 um
     (frames 124 to 364), then a 2 s hold on the last frame (to frame 412)
Exposure: each later segment gets one constant gain (linear light) so its mean luminance
matches the previous segment at the middle of their dissolve. Nothing else is graded.
"""
import glob
import os
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont

FPS = 24
A = (0, 71)
B = (60, 143)
C = (124, 364)
END = 412
AB = (60, 71)
BC = (124, 143)
LABELS = [
    (A, "S16 composite: S15 layers + spikes, offline CPU"),
    (B, "S10 ground (fan site), GPU, real-time capable"),
    (C, "S8b grass blade + microscope look, GPU, real-time capable"),
]


def plan():
    print(f"A: s16 render --path tilt --fps {FPS} --dur 3.0  (frames 0..71)")
    print(f"B: s10 s16b --frames {B[1]-B[0]+1} --d0 1.96 --d1 0.0702 --e0 60 --e1 35 --az0 275 --az1 275")
    print(f"C: s8b s16b --frames {C[1]-C[0]+1} --t0 0.16478 --t1 1.0")


def lin(img):
    a = np.asarray(img.convert("RGB"), dtype=np.float32) / 255.0
    return np.where(a <= 0.04045, a / 12.92, ((a + 0.055) / 1.055) ** 2.4)


def srgb(x):
    x = np.clip(x, 0.0, 1.0)
    return (255.0 * np.where(x <= 0.0031308, 12.92 * x, 1.055 * x ** (1 / 2.4) - 0.055) + 0.5).astype(np.uint8)


def lum(x):
    return float((0.2126 * x[..., 0] + 0.7152 * x[..., 1] + 0.0722 * x[..., 2]).mean())


def build(a_dir, b_dir, c_dir, out, labels):
    os.makedirs(out, exist_ok=True)
    fa = lambda i: lin(Image.open(f"{a_dir}/f{i:05d}.png"))
    fb = lambda i: lin(Image.open(f"{b_dir}/f{i - B[0]:05d}.png"))
    fc = lambda i: lin(Image.open(f"{c_dir}/f{min(i, C[1]) - C[0]:05d}.png"))
    mab, mbc = (AB[0] + AB[1]) // 2, (BC[0] + BC[1]) // 2
    g_b = lum(fa(mab)) / lum(fb(mab))
    g_c = g_b * lum(fb(mbc)) / lum(fc(mbc))
    print(f"gains: S10 x{g_b:.3f}, S8b x{g_c:.3f}")
    font = None
    for i in range(END + 1):
        if i < AB[0]:
            x = fa(i)
        elif i <= AB[1]:
            w = (i - AB[0] + 1) / (AB[1] - AB[0] + 2)
            x = (1 - w) * fa(i) + w * g_b * fb(i)
        elif i < BC[0]:
            x = g_b * fb(i)
        elif i <= BC[1]:
            w = (i - BC[0] + 1) / (BC[1] - BC[0] + 2)
            x = (1 - w) * g_b * fb(i) + w * g_c * fc(i)
        else:
            x = g_c * fc(i)
        im = Image.fromarray(srgb(x))
        if labels:
            if font is None:
                try:
                    font = ImageFont.load_default(size=max(12, im.height // 26))
                except TypeError:
                    font = ImageFont.load_default()
            d = ImageDraw.Draw(im)
            texts = [t for (r, t) in LABELS if r[0] <= i <= (r[1] if r is not C else END)]
            if AB[0] <= i <= AB[1] or BC[0] <= i <= BC[1]:
                texts.append("montage seam: cross-dissolve between renderers")
            y = im.height - (len(texts) + 1) * (im.height // 22) - 4
            for t in texts:
                d.text((im.height // 40, y), t, fill=(255, 255, 255), font=font, stroke_width=2, stroke_fill=(0, 0, 0))
                y += im.height // 22
        im.save(f"{out}/f{i:05d}.png")


if __name__ == "__main__":
    if sys.argv[1] == "plan":
        plan()
    else:
        build(*sys.argv[2:6], labels="--labels" in sys.argv)
