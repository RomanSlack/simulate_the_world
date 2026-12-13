"""Measure dark panels in the 10 s winter contact replay. Requires Python OpenCV."""
import argparse
import json
from pathlib import Path

import cv2


def measure(video):
    cap = cv2.VideoCapture(str(video))
    if not cap.isOpened() or abs(cap.get(cv2.CAP_PROP_FPS) - 30) > 0.01:
        raise ValueError("Expected a 30 fps recording")
    # Suppress thin blades. Count the interiors of dark patches in the
    # snow band. The threshold is specific to this shot and exposure.
    kernel = cv2.getStructuringElement(cv2.MORPH_RECT, (12, 8))
    areas = []
    while True:
        ok, frame = cap.read()
        if not ok:
            break
        if frame.shape[:2] != (1080, 1920):
            raise ValueError("Use --size 1920x1080 --record-width 1920")
        dark = cv2.inRange(frame[185:775], (0, 0, 0), (44, 77, 104))
        areas.append(cv2.countNonZero(cv2.erode(dark, kernel)))
    cap.release()
    if len(areas) != 300:
        raise ValueError(f"Expected 300 frames, found {len(areas)}")
    return dict(peak_px=max(areas), peak_frame=areas.index(max(areas)),
                frame_117_px=areas[117], total_pixel_frames=sum(areas),
                frames_over_100px=sum(x > 100 for x in areas))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("video", type=Path)
    parser.add_argument("--stats", type=Path)
    args = parser.parse_args()
    cv2.setNumThreads(2)
    result = measure(args.video)
    if args.stats:
        with args.stats.open() as stats:
            rows = [r for r in map(json.loads, stats) if "near_fallback" in r]
        if len(rows) != 300:
            raise ValueError("Expected statistics from the same 300-frame replay")
        result["mean_near_fallback_after_15"] = sum(r["near_fallback"] for r in rows[15:]) / 285
        result["overflow_frames"] = sum(r["overflow"] != 0 for r in rows)
    print(json.dumps(result))
    raise SystemExit(int(result["frames_over_100px"] > 0 or result.get("overflow_frames", 0) > 0))
