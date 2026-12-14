#!/usr/bin/env python3
"""Compare the first hold of the Millcreek walk. See ADR 0044 for the camera and exposure.
Usage: python3 apps/stw/tools/millcreek.py control.mp4 [trial.mp4 ...]
"""
import json
import subprocess
import sys

import numpy as np


def band(frames):
    """Measure per-row contrast and structure without crossing the horizon."""
    luma = frames.astype(np.float32) @ np.array([0.2126, 0.7152, 0.0722], np.float32)
    image = luma.mean(axis=0)
    sums = np.cumsum(image, axis=1)

    def blur(n):
        return (sums[:, n:] - sums[:, :-n]) / n

    values = {
        "luma": image.mean(),
        "cv": (blur(8).std(axis=1) / image.mean(axis=1)).mean(),
        "detail": np.abs(blur(4)[:, 14:-14] - blur(32)).mean(),
        "motion": np.abs(np.diff(luma, axis=0)).mean(),
    }
    return {key: round(float(value), 4) for key, value in values.items()}


def score(path):
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-threads", "4", "-ss", "0.64", "-i", path,
        "-frames:v", "10", "-filter_threads", "4", "-pix_fmt", "rgb24", "-f", "rawvideo", "-",
    ])
    frames = np.frombuffer(raw, np.uint8).reshape(10, 1080, 1920, 3)
    crowns = frames[:, 550:610, 1350:1550].mean(axis=0)
    green = crowns[:, :, 1] - crowns[:, :, 0]
    return {
        "green95": round(float(np.percentile(green, 95)), 2),
        "floor": band(frames[:, 602:617, 1570:1840]),
        "sky": band(frames[:, 25:300, 200:1600]),
        "grass": band(frames[:, 735:960, 200:1500]),
    }


if __name__ == "__main__":
    for video in sys.argv[1:]:
        print(json.dumps({"video": video, **score(video)}), flush=True)
