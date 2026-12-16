#!/usr/bin/env python3
"""Temporal aliasing against a supersampled reference (grass-0002 v12).

RENDER is a 1920x1080 recording, REF the same path frames at 3840x2160 with
STW_GRASS_PPR_SCALE=0.5 (grass keeps the 1920x1080 geometry), box-filtered 2x2 to 1080p.
E_t = render_t - ref_t is the aliasing error of frame t; camera and wind motion appear in
both and cancel. Over the ground region (rows below --top x height) prints:
  err:    mean |E_t| (spatial aliasing, 8-bit luma levels)
  tflick: mean |E_t - E_(t-1)| (temporal aliasing: what reads as flicker)
  tflick_8: share of ground pixels with |E_t - E_(t-1)| over 8 levels
Record both with STW_RECORD_CRF=0. Usage: flicker_ref.py RENDER REF [--top 0.55] [--label X]
"""
import argparse, json, subprocess
import numpy as np

ap = argparse.ArgumentParser()
ap.add_argument("render")
ap.add_argument("ref")
ap.add_argument("--top", type=float, default=0.55)
ap.add_argument("--label", default="")
a = ap.parse_args()
W, H = 1920, 1080

def frames(path, w, h):
    p = subprocess.Popen(["ffmpeg", "-loglevel", "error", "-i", path, "-f", "rawvideo", "-pix_fmt", "gray", "-"], stdout=subprocess.PIPE)
    n = w * h
    while True:
        b = p.stdout.read(n)
        if len(b) < n:
            break
        yield np.frombuffer(b, np.uint8).reshape(h, w).astype(np.float32)

y0 = int(H * a.top)
prev = None
err, tf, tf8, n = 0.0, 0.0, 0.0, 0
for r, R in zip(frames(a.render, W, H), frames(a.ref, 2 * W, 2 * H)):
    R2 = R.reshape(H, 2, W, 2).mean(axis=(1, 3))
    E = (r - R2)[y0:]
    err += float(np.abs(E).mean())
    if prev is not None:
        d = np.abs(E - prev)
        tf += float(d.mean())
        tf8 += float((d > 8).mean())
    prev = E
    n += 1
print(json.dumps({"label": a.label, "frames": n, "err": round(err / n, 3), "tflick": round(tf / (n - 1), 3), "tflick_8": round(tf8 / (n - 1), 4)}))
