"""S17 seam measurement: luminance step between the live engine and S10 at the handoff.

Usage: python -I seam.py APP.mp4 S10.mp4 FINAL.mp4 [--app-frame 4278] [--s10-frame 50] [--start 4228] [--dur 100]

1. Same instant, both sources: app frame 4278 vs S10 frame 50 (S10 starts at app frame 4228).
   Median display luma over the matching region (x 10-90%, y 25-95%, as S10's
   --match-png), whole-frame mean luma, mean linear luminance (sRGB decoded) and
   its step in stops, mean chromaticity.
2. Final video: per-frame mean luma around the dissolve, the largest frame-to-frame
   change inside it against the typical change just before and after.
Writes a JSON summary to stdout.
"""
import json
import subprocess
import sys

import numpy as np

W, H = 1920, 1080


def frames(path, first, count):
    cmd = ["nice", "-n", "19", "ffmpeg", "-loglevel", "error", "-threads", "4", "-i", path,
           "-vf", f"select=between(n\\,{first}\\,{first + count - 1})", "-vsync", "0",
           "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]
    raw = subprocess.run(cmd, check=True, capture_output=True).stdout
    return np.frombuffer(raw, np.uint8).reshape(-1, H, W, 3)


def luma(img):
    f = img.astype(np.float64)
    return 0.2126 * f[..., 0] + 0.7152 * f[..., 1] + 0.0722 * f[..., 2]


def lin(img):
    c = img.astype(np.float64) / 255.0
    c = np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    return 0.2126 * c[..., 0] + 0.7152 * c[..., 1] + 0.0722 * c[..., 2]


def stats(img):
    region = img[H * 25 // 100:H * 95 // 100, W // 10:W * 9 // 10]
    f = img.reshape(-1, 3).astype(np.float64).mean(0)
    return {
        "region_median_luma": float(np.median(luma(region))),
        "mean_luma": float(luma(img).mean()),
        "mean_linear": float(lin(img).mean()),
        "rgb_mean": [round(float(x), 2) for x in f],
        "r_over_g": float(f[0] / f[1]),
        "b_over_g": float(f[2] / f[1]),
    }


def main():
    a = sys.argv[1:]
    app, s10, final = a[0], a[1], a[2]
    opt = dict(zip(a[3::2], a[4::2]))
    fa = int(opt.get("--app-frame", 4278))
    fs = int(opt.get("--s10-frame", 50))
    start = int(opt.get("--start", 4228))
    dur = int(opt.get("--dur", 100))
    sa = stats(frames(app, fa, 1)[0])
    ss = stats(frames(s10, fs, 1)[0])
    out = {
        "same_instant": {"app_frame": fa, "s10_frame": fs, "app": sa, "s10": ss,
                         "median_luma_step_levels": ss["region_median_luma"] - sa["region_median_luma"],
                         "mean_luma_step_levels": ss["mean_luma"] - sa["mean_luma"],
                         "linear_step_stops": float(np.log2(ss["mean_linear"] / sa["mean_linear"]))},
    }
    pad = 100
    v = frames(final, start - pad, dur + 2 * pad)
    m = np.array([luma(f).mean() for f in v])
    d = np.abs(np.diff(m))
    inside = d[pad:pad + dur]
    before, after = d[:pad - 1], d[pad + dur:]
    out["final_video"] = {
        "frames": [start - pad, start + dur + pad],
        "mean_luma_before_after": [float(m[:pad].mean()), float(m[pad + dur:].mean())],
        "max_frame_step_in_dissolve": float(inside.max()),
        "median_frame_step_in_dissolve": float(np.median(inside)),
        "median_frame_step_before": float(np.median(before)),
        "max_frame_step_before": float(before.max()),
        "median_frame_step_after": float(np.median(after)),
        "max_frame_step_after": float(after.max()),
        "mean_luma_per_10_frames": [round(float(x), 2) for x in m[::10]],
    }
    print(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
