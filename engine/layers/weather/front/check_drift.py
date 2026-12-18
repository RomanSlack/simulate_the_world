"""Compare transient highlight footprints in the stationary end of backlight.txt."""
import argparse
import json
from pathlib import Path

import cv2
import numpy as np


def measure(path):
    cap = cv2.VideoCapture(str(path))
    if (not cap.isOpened() or cap.get(cv2.CAP_PROP_FRAME_COUNT) != 270
            or abs(cap.get(cv2.CAP_PROP_FPS) - 30) > .01):
        raise ValueError("Expected a nine second, 30 fps recording")
    cap.set(cv2.CAP_PROP_POS_FRAMES, 210)
    frames = []
    for _ in range(60):
        ok, frame = cap.read()
        if not ok or frame.shape[:2] != (1080, 1920):
            raise ValueError("Expected a complete 1080p recording")
        frames.append(cv2.cvtColor(frame[410:990], cv2.COLOR_BGR2GRAY))
    cap.release()
    reference = np.median(frames[::5], axis=0).astype(np.uint8)
    spans, areas, means = [], [], []
    for frame in frames:
        delta = cv2.subtract(frame, reference)
        # Suppress broad exposure changes. Ignore single-pixel codec noise.
        bright = cv2.subtract(delta, cv2.GaussianBlur(delta, (0, 0), 4))
        stats = cv2.connectedComponentsWithStats((bright > 15).astype(np.uint8))[2][1:]
        for _, _, w, h, size in stats[stats[:, 4] > 1]:
            spans.append(max(w, h))
            areas.append(size)
        means.append(frame.mean())
    return dict(events_per_frame=round(len(areas)/60, 2),
                span_p95_px=float(np.percentile(spans, 95)) if spans else None,
                area_p95_px=float(np.percentile(areas, 95)) if areas else None,
                mean_step_p99=round(float(np.percentile(abs(np.diff(means)), 99)), 3))


def contact(path):
    """Detect large dark connected patches in the snow below the moving observer."""
    cap = cv2.VideoCapture(str(path))
    if (not cap.isOpened() or cap.get(cv2.CAP_PROP_FRAME_COUNT) != 420
            or abs(cap.get(cv2.CAP_PROP_FPS) - 30) > .01):
        raise ValueError("Expected a fourteen second, 30 fps recording")
    areas = []
    for _ in range(420):
        ok, frame = cap.read()
        if not ok or frame.shape[:2] != (1080, 1920):
            raise ValueError("Expected a complete 1080p recording")
        gray = cv2.cvtColor(frame[810:], cv2.COLOR_BGR2GRAY)
        stats = cv2.connectedComponentsWithStats((gray < 35).astype(np.uint8))[2]
        areas.append(int(stats[1:, 4].max(initial=0)))
    cap.release()
    return dict(largest_px=max(areas), peak_s=round(areas.index(max(areas))/30, 2),
                frames_over_3000=sum(a > 3000 for a in areas))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("videos", type=Path, nargs="+")
    parser.add_argument("--contact", action="store_true", help="measure drift.txt ground patches")
    args = parser.parse_args()
    check = contact if args.contact else measure
    cv2.setNumThreads(2)
    for video in args.videos:
        print(video, json.dumps(check(video)), flush=True)
