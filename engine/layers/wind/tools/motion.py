#!/usr/bin/env python3
"""Motion evidence from clips (ffmpeg and numpy only).

motion.py CLIP.mp4... [--box x,y,w,h] [--ref REF.mp4] [--rows y,y --slice OUT.png]

step   mean |f(t+1) - f(t)| in 8-bit luma: how much moves
jerk   mean |f(t+1) - 2 f(t) + f(t-1)| / step: 2 is random flicker, under 1 smooth motion
flip   % of pixel-frames whose change reverses twice in a row by more than 4 levels
With --ref (a supersampled clip: average runs with --taa off and STW_REF_SPP=5, 7, 8, ...; one
such run is a single jittered sample per frame, only --shots averages):
err    mean |f - ref|: blur and ghosting;  shimmer  mean |step of (f - ref)|: false flicker
"""
import argparse
import subprocess
import numpy as np


def frames(path, box):
    x, y, w, h = box
    cmd = ["ffmpeg", "-v", "error", "-i", path, "-vf", f"crop={w}:{h}:{x}:{y}", "-f", "rawvideo", "-pix_fmt", "gray", "-"]
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE)
    while len(b := p.stdout.read(w * h)) == w * h:
        yield np.frombuffer(b, np.uint8).reshape(h, w).astype(np.int16)


p = argparse.ArgumentParser()
p.add_argument("clips", nargs="+")
p.add_argument("--box", type=lambda s: [int(v) for v in s.split(",")], default=[0, 0, 1920, 1080])
p.add_argument("--rows", type=lambda s: [int(v) for v in s.split(",")], default=[])
p.add_argument("--ref")
p.add_argument("--slice")
a = p.parse_args()
strips = []
for c in a.clips:
    d, step, jerk, flip, n, rows = [], 0.0, 0.0, 0.0, 0, []
    last = None
    for f in frames(c, a.box):
        rows.append(f[a.rows].astype(np.uint8))
        if last is not None:
            d = (d + [f - last])[-3:]
            step, n = step + np.abs(d[-1]).mean(), n + 1
            if len(d) == 3:
                u, v, w = d
                jerk += np.abs(w - v).mean()
                flip += ((u.astype(np.int32) * v < 0) & (v.astype(np.int32) * w < 0) & (np.minimum(np.minimum(abs(u), abs(v)), abs(w)) > 4)).mean()
        last = f
    out = f"{c}: step {step / n:.3f} jerk {jerk / (n - 2) / (step / n):.3f} flip {100 * flip / (n - 2):.3f}%"
    if a.ref:
        err, shim, k, e0 = 0.0, 0.0, 0, None
        for f, r in zip(frames(c, a.box), frames(a.ref, a.box)):
            e = f - r
            err += np.abs(e).mean()
            if e0 is not None:
                shim += np.abs(e - e0).mean()
            e0, k = e, k + 1
        out += f" err {err / k:.3f} shimmer {shim / (k - 1):.3f}"
    print(out, flush=True)
    for i in range(len(a.rows)):  # one image row over time, downward
        strips += [np.repeat(np.stack([r[i] for r in rows]), 2, axis=0), np.full((6, a.box[2]), 255, np.uint8)]
if a.slice:
    from PIL import Image
    Image.fromarray(np.concatenate(strips)).save(a.slice)
