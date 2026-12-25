"""Does the far tint darken the ground? dark.py WITH.jpg WITHOUT.jpg [x0,x1,y0,y1]
Prints the change by bands, the worst 32 x 24 block, and the mean of one box (run it on the pod)."""
import sys
import numpy as np
from PIL import Image

a, b = (np.asarray(Image.open(p).convert("RGB")).astype(float) for p in sys.argv[1:3])
d, h, w = a - b, *a.shape[:2]
print("bands, top to bottom:", [[round(float(v), 1) for v in d[i * h // 6 : (i + 1) * h // 6].reshape(-1, 3).mean(0)] for i in range(6)])
blocks = lambda x: x[: h // 24 * 24, : w // 32 * 32].reshape(h // 24, 24, w // 32, 32, 3).mean((1, 3))
r = blocks(a).mean(2) / np.maximum(blocks(b).mean(2), 8.0)
for name, k in (("darkest", np.unravel_index(r.argmin(), r.shape)), ("brightest", np.unravel_index(r.argmax(), r.shape))):
    print(f"{name} block at x {k[1] * 32} y {k[0] * 24}: {r[k]:.2f} times,", blocks(a)[k].round(), "against", blocks(b)[k].round())
print("blocks under 0.8 times:", int((r < 0.8).sum()), "of", r.size)
if len(sys.argv) > 3:
    x0, x1, y0, y1 = map(int, sys.argv[3].split(","))
    print("box:", *(m[y0:y1, x0:x1].reshape(-1, 3).mean(0).round() for m in (a, b)))
