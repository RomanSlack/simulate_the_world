"""Compare cloud bands on the six Olympus west search frames at reference size.

Usage: python cloud_edges.py /path/to/oblique out/plane/angle28 ...
The reference directory has ref-0.png etc. Render directories have shot-00200.jpg
etc. The edge score includes non-cloud edges. Inspect the sky crops as well.
"""
import sys
from pathlib import Path

import cv2 as cv
import numpy as np


def longest_edge(y):
    """Longest nearly horizontal edge in the two bands beside the summit."""
    y = cv.GaussianBlur(y[:90].astype('f'), (5, 5), 1.0)
    best = 0
    for x0, x1 in [(10, 173), (490, 844)]:
        gy, gx = np.gradient(y[:, x0:x1])
        edge = ((abs(gy) > 3.5) & (abs(gx) < .45 * abs(gy))).astype('uint8')
        # Allow 2 px climb or descent and bridge short breaks in the line.
        e = cv.dilate(edge, np.ones((5, 1), 'uint8'))
        e = cv.morphologyEx(e, cv.MORPH_CLOSE, np.ones((1, 7), 'uint8'))
        for row in e:
            p = np.flatnonzero(np.diff(np.r_[0, row, 0]))
            best = max(best, max(p[1::2] - p[::2], default=0))
    return int(best)


def score(root):
    edges, tones = [], []
    for t in (0, 5, 9, 13, 18, 22):
        path = root / f'ref-{t}.png'
        if not path.exists():
            path = root / f'shot-{(t+2)*100:05}.jpg'
        a = cv.resize(cv.imread(str(path)), (854, 480), interpolation=cv.INTER_AREA)
        edges.append(longest_edge(cv.cvtColor(a, cv.COLOR_BGR2GRAY)))
        rgb = a[:30, 20:-20, ::-1].reshape(-1, 3)
        y = rgb @ [.2126, .7152, .0722]
        tones.append(rgb[np.argsort(y)].reshape(5, -1, 3).mean(1))
    print(root.name, 'edge px', edges, round(np.mean(edges), 1),
          'RGB quintiles', np.rint(np.mean(tones, axis=0)).astype(int).tolist())


if __name__ == '__main__':
    cv.setNumThreads(2)
    for arg in sys.argv[1:]:
        score(Path(arg))
