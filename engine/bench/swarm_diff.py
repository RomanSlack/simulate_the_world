"""Image differences of bench/swarm_ab.sh, 8-bit levels: A vs A again (noise floor) and A vs B."""
import sys
from pathlib import Path
import numpy as np
from PIL import Image

out = Path(sys.argv[1])
rd = lambda p: np.asarray(Image.open(p).convert("RGB")).astype(np.int16)
def d(x, y):
    e = np.abs(x - y).max(2)
    s = (y - x).mean(2)[: x.shape[0] // 16 * 16, : x.shape[1] // 16 * 16]
    t = np.abs(s.reshape(s.shape[0] // 16, 16, -1, 16).mean((1, 3)))  # a small patch, not averaged away
    ty, tx = np.unravel_index(t.argmax(), t.shape)
    return f"mean {e.mean():.4f}  p99 {np.percentile(e, 99):.0f}  max {e.max():3d}  over2 {100 * (e > 2).mean():.3f}%  bias {(y - x).mean():+.4f}  worst 16 px tile {t.max():.2f} at {tx * 16},{ty * 16}"
for p in sorted((out / "a").glob("*/shot-*.ppm")):
    n = p.parent.name
    a, a2, b = (rd(out / k / n / p.name) for k in ("a", "a2", "b"))
    print(f"{n:14} A-A  {d(a, a2)}\n{'':14} A-B  {d(a, b)}")
    for k, im in (("a", a), ("b", b)):
        Image.fromarray(im.astype(np.uint8)).save(out / f"{n}-{k}.png")
