#!/usr/bin/env python3
"""Per-frame block steps in a recorded still view (lighting-gi-0010, lighting-gi-0013).

Decodes VIDEO to luma, takes 16 x 16 block means, and prints the frames (from FIRST on)
where some block changes by more than THR levels from the previous frame: (frame, largest
step, blocks over THR). With a still camera every step is an event (page arrival, level
switch, upload), not motion.

    block_steps.py VIDEO [--first 300] [--thr 3]
"""
import argparse
import subprocess

import numpy as np

ap = argparse.ArgumentParser()
ap.add_argument("video")
ap.add_argument("--first", type=int, default=300)
ap.add_argument("--thr", type=float, default=3.0)
a = ap.parse_args()
w, h = map(int, subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0", a.video], capture_output=True, text=True, check=True).stdout.strip().split(","))
raw = subprocess.run(["ffmpeg", "-loglevel", "error", "-i", a.video, "-f", "rawvideo", "-pix_fmt", "gray", "-"], capture_output=True, check=True).stdout
n = len(raw) // (w * h)
y = np.frombuffer(raw[: n * w * h], np.uint8).reshape(n, h, w)[:, : h // 16 * 16, : w // 16 * 16].astype(np.float32)
b = y.reshape(n, h // 16, 16, w // 16, 16).mean(axis=(2, 4)).reshape(n, -1)
d = np.abs(np.diff(b, axis=0))
steps = [(i + 1, round(float(d[i].max()), 1), int((d[i] > a.thr).sum())) for i in range(a.first, n - 1) if d[i].max() > a.thr]
print(f"{a.video}: {n} frames, max step after frame {a.first}: {d[a.first:].max():.1f} levels")
for s in steps:
    print(*s)
