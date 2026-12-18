"""Inspect a 30 s winter observer replay at 1080p, 30 fps. Requires OpenCV."""
import argparse
import json
from pathlib import Path

import cv2
import numpy as np


def measure(path, stats):
    rows = [r for r in map(json.loads, stats.read_text().splitlines()) if "ev100" in r]
    if len(rows) < 2:
        raise ValueError("Missing frame statistics")
    cap = cv2.VideoCapture(str(path))
    if not cap.isOpened() or abs(cap.get(cv2.CAP_PROP_FPS) - 30) > .01:
        raise ValueError("Expected a 30 fps recording")
    # Stationary inspection between the two head turns. Include the
    # foreground and defocused background separately from the focus plane.
    cap.set(cv2.CAP_PROP_POS_FRAMES, 420)
    frames = []
    for _ in range(24):
        ok, frame = cap.read()
        if not ok or frame.shape[:2] != (1080, 1920):
            raise ValueError("Expected a full 1080p inspection hold")
        frames.append(cv2.cvtColor(frame[:, 640:1280], cv2.COLOR_BGR2GRAY))
    heights = np.array([r["d_m"] for r in rows])
    result = dict(rendered=len(rows), encoded=int(cap.get(cv2.CAP_PROP_FRAME_COUNT)),
                  stalls_50ms=sum(r["wall_ms"] >= 50 for r in rows),
                  low_m=round(float(np.median(heights[360:480])), 3),
                  rise_m=round(float(heights[570]), 3),
                  overflow_frames=sum(r["overflow"] != 0 for r in rows),
                  ev_step_max=round(float(np.abs(np.diff([r["ev100"] for r in rows])).max()), 4))
    for name, y in [("top", 40), ("center", 440), ("bottom", 840)]:
        crop = np.asarray(frames, dtype=np.float32)[:, y:y+200]
        mean = crop.mean(axis=0)
        detail = mean - cv2.GaussianBlur(mean, (0, 0), 2)
        result[name] = dict(luma=round(float(mean.mean()), 2),
                            detail_sd=round(float(detail.std()), 3),
                            change_rms=round(float(np.sqrt(np.mean(np.diff(crop, axis=0)**2))), 3))
    cap.release()
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    folder = parser.parse_args().folder
    cv2.setNumThreads(2)
    result = measure(folder / "forest.mp4", folder / "stats.jsonl")
    print(json.dumps(result))
    raise SystemExit(int(result["rendered"] != 900 or result["encoded"] != 900 or result["stalls_50ms"] or
                         result["overflow_frames"] or abs(result["low_m"]-.3) > .02 or abs(result["rise_m"]-1.7) > .03))
