"""Score Olympus west shots or untrimmed live recordings against private AX129_095E.

Usage: python apps/stw/tools/axiom.py /path/to/AX129_095E.mp4 out/plane/*11
The engine flies after a two second lead. The preview is never an engine input.
"""
import argparse
import json
from pathlib import Path

import cv2
import numpy as np

KEYS = (0, 5, 9, 13, 18, 22)
# Fixed central foreground. Avoid the sky, distant snowy peaks and preview logo.
Y, X = np.ogrid[:480, :854]
MASK = (Y >= 140) & (Y < 460) & (X >= 104) & (X < 570)
MASK &= ~((Y >= 313) & (Y < 418) & (X >= 278))


def samples(path, times, lead):
    if path.is_dir():
        for t in times:
            yield cv2.imread(str(path / f"shot-{(t + lead)*100:05d}.jpg"))
        return
    stream = cv2.VideoCapture(str(path))
    fps = stream.get(cv2.CAP_PROP_FPS)
    index = -1
    for t in times:
        while index < round((t + lead) * fps):
            if not stream.grab():
                raise ValueError(f"{path} ended before {t + lead}s")
            index += 1
        yield stream.retrieve()[1]
    stream.release()


def measure(frame):
    b, g, r = cv2.split(cv2.resize(frame, (854, 480), interpolation=cv2.INTER_AREA))
    y = r.astype(np.float32) * .2126 + g * .7152 + b * .0722
    low = cv2.GaussianBlur(y, (21, 21), 4)
    detail = y - cv2.GaussianBlur(y, (9, 9), 1.5)
    # Compare local detail too. Grain on the sunlit slab must not compensate
    # for missing fissures on the neighboring wall.
    energy = cv2.boxFilter(abs(detail), -1, (15, 15))
    return y[MASK], low[MASK], np.mean(np.abs(detail[MASK])), energy[MASK]


def compare(reference, live):
    y, low, detail, energy = measure(live)
    target, smooth, texture, local = measure(reference)
    return [np.mean(abs(y - target)), np.mean(abs(low - smooth)), abs(detail - texture),
            np.mean(abs(energy - local))]


def color_error(reference, live):
    """Mean CIE76 and chroma-plane distances on broad foreground features."""
    def lab(frame):
        bgr = cv2.resize(frame, (854, 480), interpolation=cv2.INTER_AREA)
        color = cv2.cvtColor(bgr.astype(np.float32) / 255, cv2.COLOR_BGR2Lab)
        return cv2.GaussianBlur(color, (25, 25), 5)[MASK]

    diff = lab(live) - lab(reference)
    return np.mean(np.linalg.norm(diff, axis=1)), np.mean(np.linalg.norm(diff[:, 1:], axis=1))


def motion(previous, current):
    # Displacement in a fixed grid of windows avoids weighting busy faces more.
    grid = np.mgrid[160:440:24, 120:552:24].reshape(2, -1).T
    points = grid[MASK[tuple(grid.T)]][:, ::-1].copy().astype(np.float32)
    target, valid, _ = cv2.calcOpticalFlowPyrLK(previous, current, points, None,
                                               winSize=(21, 21), maxLevel=2)
    delta = target - points
    delta[valid.ravel() == 0] = np.nan
    return delta


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("live", type=Path, nargs="+")
    args = parser.parse_args()
    cv2.setNumThreads(2)
    for path in args.live:
        times = KEYS if path.is_dir() else np.arange(0, 22.01, .25)
        frames = zip(samples(args.reference, times, 0), samples(path, times, 2), strict=True)
        scores, drift = [], []
        previous = None
        for a, b in frames:
            scores.append([*compare(a, b), *color_error(a, b)])
            if not path.is_dir():
                pair = [cv2.resize(cv2.cvtColor(im, cv2.COLOR_BGR2GRAY), (854, 480))
                        for im in (a, b)]
                if previous:
                    ref, sim = (motion(x, y) for x, y in zip(previous, pair))
                    drift.append(np.nanmedian(np.linalg.norm(ref - sim, axis=1)))
                previous = pair
        scores = np.array(scores)
        fit = np.isin(times, KEYS)
        result = dict(run=path.name, metrics=["luma_mae", "blur_mae", "detail_gap", "local_detail_mae", "lab76", "ab_distance"],
                      fit=scores[fit].mean(0).round(3).tolist(),
                      key_mae=scores[fit, 0].round(2).tolist())
        if (~fit).any():
            result["motion_px_per_quarter_s"] = round(float(np.mean(drift)), 3)
            result["between"] = scores[~fit].mean(0).round(3).tolist()
        print(json.dumps(result), flush=True)


if __name__ == "__main__":
    main()
