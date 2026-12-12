#!/usr/bin/env python3
"""Temporal flicker of the ground in a recorded sequence (grass-0002 v12).

Decodes a video's luma and reports, over the ground region (rows below --top, a fraction of
the height):
  d2:    mean |L_t - (L_{t-1} + L_{t+1}) / 2| (8-bit levels). Smooth motion (a walk, a slow
         turn, wind sway) is nearly linear over three frames and cancels; aliasing (sub-pixel
         blades popping on and off, sparkles) does not.
  d2_8:  share of ground pixels with that second difference over 8 levels.
  std:   mean per-pixel temporal standard deviation (meaningful for a locked-off camera).
Record with STW_RECORD_CRF=0 so the encoder does not smooth what is measured.
Usage: flicker.py VIDEO [--top 0.55] [--label NAME]  (prints one JSON line)
"""
import argparse, json, subprocess
import numpy as np

ap = argparse.ArgumentParser()
ap.add_argument("video")
ap.add_argument("--top", type=float, default=0.55)
ap.add_argument("--label", default="")
a = ap.parse_args()
probe = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0", a.video], capture_output=True, text=True, check=True)
w, h = map(int, probe.stdout.strip().split(",")[:2])
raw = subprocess.run(["ffmpeg", "-loglevel", "error", "-i", a.video, "-f", "rawvideo", "-pix_fmt", "gray", "-"], capture_output=True, check=True).stdout
f = np.frombuffer(raw, np.uint8).reshape(-1, h, w)[:, int(h * a.top):, :].astype(np.float32)
d2 = np.abs(f[1:-1] - 0.5 * (f[:-2] + f[2:]))
out = {"label": a.label, "frames": int(f.shape[0]), "d2": round(float(d2.mean()), 3), "d2_8": round(float((d2 > 8).mean()), 4), "std": round(float(f.std(axis=0).mean()), 3), "mean": round(float(f.mean()), 1)}
print(json.dumps(out))
