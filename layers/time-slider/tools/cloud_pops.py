#!/usr/bin/env python3
"""time-slider-0001: cloud hand-off pops along The Dive from two recordings of the same
path (clouds on and off, same world time, same size).

    python3 layers/time-slider/tools/cloud_pops.py ON.mp4 OFF.mp4 ON.log [--json OUT] [--png OUT]

Per frame t, on 8-bit luma (Rec.709 weights on the decoded sRGB codes):
  C_t        = L_on,t - L_off,t           the clouds' contribution to the picture
  dC_t       = p99 over 8x8 blocks of |C_t - C_{t-1}| (block means remove per-pixel grain)
  ratio_t    = dC_t / median(dC over t-15..t+15)   a pop stands out of its neighbours
  cov_t      = share of pixels with |C_t| > 4 codes   (how much of the frame is cloud)
Camera motion moves C smoothly, so ratio stays near 1; a representation switch shows as a
spike. ON.log's `stw: cloudstats F VALID ENABLED REANCHOR TEXELS` lines (STW_CLOUD_STATS=1)
mark clipmap level changes and re-anchors.
"""
import argparse, json, re, subprocess, sys
import numpy as np

def frames(path, w, h):
    p = subprocess.Popen(["ffmpeg", "-loglevel", "error", "-i", path, "-f", "rawvideo", "-pix_fmt", "gray", "-"], stdout=subprocess.PIPE)
    n = w * h
    while True:
        b = p.stdout.read(n)
        if len(b) < n:
            break
        yield np.frombuffer(b, np.uint8).reshape(h, w).astype(np.float32)

def size(path):
    o = subprocess.check_output(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0", path]).decode()
    w, h = map(int, o.strip().split(","))
    return w, h

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("on"); ap.add_argument("off"); ap.add_argument("log")
    ap.add_argument("--json"); ap.add_argument("--png"); ap.add_argument("--title", default="")
    a = ap.parse_args()
    w, h = size(a.on)
    dC, dOn, cov = [], [], []
    prevC = prevOn = None
    for on, off in zip(frames(a.on, w, h), frames(a.off, w, h)):
        C = on - off
        cov.append(float((np.abs(C) > 4).mean()))
        # 8x8 block means: per-pixel sensor grain and dither (independent in the two runs)
        # would otherwise dominate; a representation switch survives the averaging.
        C = C[:h // 8 * 8, :w // 8 * 8].reshape(h // 8, 8, w // 8, 8).mean(axis=(1, 3))
        dC.append(float(np.percentile(np.abs(C - prevC), 99)) if prevC is not None else 0.0)
        dOn.append(float(np.abs(on - prevOn).mean()) if prevOn is not None else 0.0)
        prevC, prevOn = C, on
    dC = np.array(dC); n = len(dC)
    med = np.array([np.median(dC[max(1, i - 15):i + 16]) for i in range(n)])
    ratio = dC / np.maximum(med, 0.02)
    gop = np.zeros(n, bool); gop[::250] = True  # x264 keyframes (keyint 250) are codec steps, not pops
    ratio[gop] = 1.0
    ev = {}
    last = None
    for line in open(a.log):
        m = re.match(r"stw: cloudstats (\d+) (\d+) (\d+) (\d) (\d+)", line)
        if not m:
            continue
        f, valid, en, re_, tex = map(int, m.groups())
        if last is not None and (valid != last[0] or en != last[1]):
            ev.setdefault(f, []).append(f"valid {last[0]:08b}->{valid:08b} enabled {last[1]:08b}->{en:08b}")
        if re_:
            ev.setdefault(f, []).append("reanchor")
        last = (valid, en)
    top = sorted(range(1, n), key=lambda i: -ratio[i] * (dC[i] > 0.05))[:15]
    rows = [{"frame": i, "dC": round(dC[i], 3), "ratio": round(ratio[i], 1), "cov": round(cov[i], 3), "dOn": round(dOn[i], 2),
             "events_near": {k: v for k, v in ev.items() if abs(k - i) <= 3}} for i in sorted(top)]
    out = {"frames": n, "size": [w, h], "dC_p50": round(float(np.median(dC[1:])), 3), "dC_p99": round(float(np.percentile(dC[1:], 99)), 3),
           "ratio_max": round(float(ratio[1:].max()), 1), "frames_ratio_over_3": int((ratio[1:] > 3).sum()),
           "frames_ratio_over_3_and_dC_over_0.1": int(((ratio[1:] > 3) & (dC[1:] > 0.1)).sum()), "top": rows,
           "events": {str(k): v for k, v in sorted(ev.items())}}
    s = json.dumps(out, indent=1)
    print(s)
    if a.json:
        open(a.json, "w").write(s)
    if a.png:
        import matplotlib; matplotlib.use("Agg"); import matplotlib.pyplot as plt
        fig, ax = plt.subplots(3, 1, figsize=(12, 7), sharex=True)
        ax[0].plot(dC, lw=0.6); ax[0].set_ylabel("dC (codes)"); ax[0].set_yscale("log"); ax[0].set_ylim(1e-3, None)
        ax[1].plot(ratio, lw=0.6, color="C3"); ax[1].axhline(3, color="k", lw=0.5, ls="--"); ax[1].set_ylabel("dC / local median")
        ax[2].plot(cov, lw=0.6, color="C2"); ax[2].set_ylabel("cloud share"); ax[2].set_xlabel("path frame")
        for k, v in ev.items():
            for x in ax:
                x.axvline(k, color="C1" if "reanchor" in " ".join(v) else "0.6", lw=0.5)
        fig.suptitle(a.title or f"cloud change per frame: {a.on}")
        fig.tight_layout(); fig.savefig(a.png, dpi=90)

main()
