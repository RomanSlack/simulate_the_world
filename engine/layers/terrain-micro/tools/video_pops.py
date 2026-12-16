#!/usr/bin/env python3
"""Frame-by-frame pop scan of a recorded descent (terrain-micro-0003).

Decodes the video as 8-bit luma, takes 16 x 16 block means, and flags blocks whose
temporal second difference |B[t-1] - 2 B[t] + B[t+1]| exceeds a threshold (levels): a
one-frame spike or a step in a block stands out, smooth camera motion mostly does not.
Prints one JSON line per frame with the flagged share and the worst block, then the
frames with the most flagged blocks (look at those frame by frame).

    video_pops.py VIDEO [--first N] [--thr 6] [--top 12] [--jsonl OUT]
"""
import argparse
import json
import subprocess

import numpy as np


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("video")
    ap.add_argument("--first", type=int, default=0, help="path frame of the video's first frame")
    ap.add_argument("--thr", type=float, default=6.0)
    ap.add_argument("--top", type=int, default=12)
    ap.add_argument("--jsonl")
    a = ap.parse_args()
    probe = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0", a.video], capture_output=True, text=True, check=True)
    w, h = map(int, probe.stdout.strip().split(","))
    ff = subprocess.Popen(["ffmpeg", "-loglevel", "error", "-i", a.video, "-f", "rawvideo", "-pix_fmt", "gray", "-"], stdout=subprocess.PIPE)
    bw, bh = w // 16, h // 16
    hist = []
    rows = []
    out = open(a.jsonl, "w") if a.jsonl else None
    i = 0
    while True:
        buf = ff.stdout.read(w * h)
        if len(buf) < w * h:
            break
        y = np.frombuffer(buf, np.uint8).reshape(h, w)[: bh * 16, : bw * 16].astype(np.float32)
        b = y.reshape(bh, 16, bw, 16).mean(axis=(1, 3))
        hist.append(b)
        if len(hist) == 3:
            s = np.abs(hist[0] - 2 * hist[1] + hist[2])
            k = int((s > a.thr).sum())
            r = {"frame": a.first + i - 1, "flagged_blocks": k, "flagged_share": k / s.size, "max_2nd_diff": float(s.max())}
            rows.append(r)
            if out:
                out.write(json.dumps(r) + "\n")
            hist.pop(0)
        i += 1
    ff.wait()
    if not rows:
        return
    sh = np.array([r["flagged_share"] for r in rows])
    print(json.dumps({"frames": len(rows), "thr_levels": a.thr, "flagged_share_p50": float(np.median(sh)), "p99": float(np.percentile(sh, 99)), "max": float(sh.max()),
                      "frames_with_any": int((sh > 0).sum())}))
    for r in sorted(rows, key=lambda r: -r["flagged_blocks"])[: a.top]:
        print(json.dumps(r))


if __name__ == "__main__":
    main()
