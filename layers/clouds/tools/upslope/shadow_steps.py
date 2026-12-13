"""Measure eight-frame shadow stepping in matched 25 fps upslope replays."""
import sys

import cv2
import numpy as np

cv2.setNumThreads(2)


def score(path):
    cap = cv2.VideoCapture(path)
    frames = []
    while True:
        ok, frame = cap.read()
        if not ok:
            break
        gray = cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY)
        frames.append(cv2.resize(gray, (400, 225), interpolation=cv2.INTER_AREA))
    cap.release()
    assert len(frames) == 501, path
    # Only compare during formation and clearing. At 8 slices, frames 8,
    # 16, ... publish new maps. Compare to adjacent deltas on both sides.
    delta = np.abs(np.diff(np.asarray(frames, dtype=np.float32), axis=0))
    updates = np.arange(120, 424, 8) - 1
    for label, region in [('whole', delta), ('lower', delta[:, 137:])]:
        d = region.mean(axis=(1, 2))
        neighbor = (d[updates - 1] + d[updates + 1]) / 2
        print(path, label, 'update/neighbor %.3f peak %.3f at frame %d' %
              (d[updates].mean() / neighbor.mean(), d.max(), d.argmax() + 1))


if __name__ == '__main__':
    for movie in sys.argv[1:]:
        score(movie)
