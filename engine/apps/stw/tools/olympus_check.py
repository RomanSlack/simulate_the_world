"""Diagnostics for Olympus inspection renders, 1280x720 JPEGs. See docs/goals/olympus-four-views.md."""

import argparse
import json
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter


def luma(path, size):
    with Image.open(path) as image:
        rgb = np.asarray(image.convert("RGB").resize(size), dtype=float)
    return rgb @ [0.2126, 0.7152, 0.0722]


def bands(path):
    y = np.log(luma(path, (854, 480)) + 8)
    blurred = [gaussian_filter(y, 0.65 * 2**i)[128:302, 215:455] for i in range(7)]
    return np.array([(a - b).std() for a, b in zip(blurred, blurred[1:])])


def west(directory, references):
    errors = []
    for t in [0, 5, 9, 13, 18, 22]:
        run = bands(directory / f"shot-{100 * (t + 2):05}.jpg")
        ref = bands(references / f"ref-{t}.png")
        errors.append(abs(np.log(run / ref)))
    return {"mean_abs_log_ratio": np.mean(errors), "by_frame": np.mean(errors, axis=1).tolist()}


def chute(path):
    # Fixed to the old cell edge on olympus-ribs. Never refit the line to a candidate.
    y = gaussian_filter(luma(path, (1280, 720)), 1.4)
    row = np.arange(42, 285)
    col = np.rint(464 + 0.23 * row).astype(int)
    jump = y[row, col + 3] - y[row, col - 3]
    return {"signed_edge": jump.mean(), "median_edge": np.median(jump)}


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    commands = args.add_subparsers(dest="test", required=True)
    commands.add_parser("chute").add_argument("frame_1900", type=Path)
    aerial = commands.add_parser("west")
    aerial.add_argument("shots", type=Path)
    aerial.add_argument("references", type=Path)
    a = args.parse_args()
    result = chute(a.frame_1900) if a.test == "chute" else west(a.shots, a.references)
    print(json.dumps(result, allow_nan=False))
