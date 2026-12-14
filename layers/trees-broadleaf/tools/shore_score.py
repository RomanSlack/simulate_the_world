"""Score the 1280x720, 50 fps shore.path.toml recording with the same camera.

The 19 zero-based frames correspond to the level-32 anchor changes followed
by the two-frame worker delay. The gold count includes any warm ground
inside the tree crop. Neither measurement is a perceptual pass criterion.
"""

import json
import subprocess
import sys

import numpy as np

SNAPS = [90, 113, 132, 149, 155, 164, 179, 193, 203, 207, 221, 236, 251, 253, 267, 285, 307, 318, 341]


def frames(path, filters, fmt):
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-threads", "3", "-i", path, "-filter_threads", "1",
        "-vf", filters, "-pix_fmt", fmt, "-f", "rawvideo", "-",
    ])
    return np.frombuffer(raw, np.uint8).astype(np.float32)


def score(path):
    ground = frames(path, "scale=320:180,crop=320:80:0:100", "gray").reshape(-1, 80, 320)
    if len(ground) != 401:
        raise ValueError("Use the complete shore path recorded with --step 2 --record-fps 50")
    changes = np.abs(np.diff(ground, axis=0)).mean((1, 2))
    i = np.array(SNAPS) - 1
    ratio = 2 * changes[i] / np.maximum(changes[i-1] + changes[i+1], 1e-6)
    crop = frames(path, r"select=eq(n\,160),crop=1060:235:70:440", "rgb24")
    r, g, b = crop.reshape(-1, 3).T
    gold = (r > 110) & (g > 85) & (g > b * 1.4) & (r > g * 1.04)
    return dict(path=path, snap_mean=float(ratio.mean()), snap_max=float(ratio.max()),
                hold_start=float(changes[24:48].mean()), hold_end=float(changes[360:395].mean()),
                warm_pixels=int(gold.sum()))


if __name__ == "__main__":
    for clip in sys.argv[1:]:
        print(json.dumps(score(clip)), flush=True)
