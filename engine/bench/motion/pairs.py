#!/usr/bin/env python3
"""Consecutive frames at 100 % for the blind critic: where one run changes in one frame and another does not.
  pairs.py OUT_DIR clip RUN_OLD RUN_NEW NAME [without]
Writes NAME-old.jpg and NAME-new.jpg: the 3 boxes (320 x 200) with the largest rest of RUN_OLD beside RUN_NEW, 4 frames each, box and
frame picked on the old run only. `without` (a run lacking the layer) keeps the search to that layer's own pixels."""
import sys
import numpy as np
from PIL import Image
from rest import Clip, rest
out, clip, old, new, name = sys.argv[1:6]; no = Clip(f"{out}/{clip}-{sys.argv[6]}", clip) if len(sys.argv) > 6 else None
A, B = (Clip(f"{out}/{clip}-{r}", clip) for r in (old, new)); S = 20; best = []
for t in range(2, A.n - 2, 2):
    e, m, ok, dist, _ = rest(A, t); e = np.abs(e)
    if no is not None: e = e * (np.abs(no.dist(t)[1] / dist - 1) > .002)
    h, w = e.shape; T = e[:h // S * S, :w // S * S].reshape(h // S, S, w // S, S).mean((1, 3))
    for i in np.argsort(T.ravel())[-6:]: best.append((float(T.ravel()[i]), t, int(i // T.shape[1] * S * 2 + S), int(i % T.shape[1] * S * 2 + S)))
pick = []
for v, t, y, x in sorted(best, reverse=True):
    if len(pick) < 3 and all(abs(x - p[3]) > 160 or abs(y - p[2]) > 120 for p in pick): pick.append((v, t, y, x))
for r, c in (("old", A), ("new", B)):
    rows = []
    for v, t, y, x in pick:
        x0, y0 = min(max(x - 160, 0), c.w - 320), min(max(y - 100, 0), c.h - 200)
        rows.append(np.concatenate([np.pad(np.array(c.C[k, y0:y0 + 200, x0:x0 + 320]), ((0, 4), (0, 4), (0, 0))) for k in range(t - 2, t + 2)], 1))
    Image.fromarray(np.concatenate(rows, 0)).save(f"{name}-{r}.jpg", quality=92)
print("boxes (rest, frame, y, x):", [(round(v, 1), t, y, x) for v, t, y, x in pick])
