"""blocks.py DIR CLIP [FIRST_PATH_FRAME]: one-frame changes in a long clip played at step 1 (the Dive without a break).
Prints the frames where most 40 px tiles jump: |mean now - mean before| - 1.5 |mean next - mean now| > 8 of 255. No registration, so
only for clips that move little per frame. Found on e72d1570: all conifers appear at path frame 3022, ground cover switches at 2825."""
import sys
import numpy as np
from measure import Clip

c = Clip(sys.argv[1], sys.argv[2]); first = int(sys.argv[3]) if len(sys.argv) > 3 else 0
p = [c.C[t].astype(np.float32).mean(2).reshape(18, 40, 32, 40).mean((1, 3)) for t in range(len(c.meta))]
r = []
for t in range(1, len(p) - 1):
    j = np.maximum(np.abs(p[t] - p[t - 1]) - 1.5 * np.abs(p[t + 1] - p[t]), 0)
    y, x = np.unravel_index(j.argmax(), j.shape)
    r.append((int((j > 8).sum()), first + t, round(float(j.max()), 1), (int(x) * 40, int(y) * 40)))
for n, f, m, at in sorted(r, reverse=True)[:10]:
    print(f"tiles {n:3d}  path frame {f}  strongest {m} at {at}")
