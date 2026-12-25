"""Image differences in 8-bit levels: swarm_diff.py DIR A B [NOISE] ["POSES"]. DIR/<label>/<pose>/shot-00000.ppm;
NOISE is a repeat of A (the run-to-run floor). Writes DIR/diff-<B>-<pose>.png (difference x 8)."""
import sys
from pathlib import Path
import numpy as np
from PIL import Image

out, a, b = Path(sys.argv[1]), sys.argv[2], sys.argv[3]
noise = sys.argv[4] if len(sys.argv) > 4 else None
rd = lambda p: np.asarray(Image.open(p).convert("RGB")).astype(np.int16)
def d(x, y):
    e = np.abs(x - y).max(2)
    return f"mean {e.mean():.4f}  p99 {np.percentile(e, 99):.0f}  max {e.max():3d}  over2 {100 * (e > 2).mean():.3f}%  over16 {100 * (e > 16).mean():.3f}%  bias {(y - x).mean():+.4f}"
for p in sorted((out / b).glob("*/shot-00000.ppm")):
    n = p.parent.name
    if len(sys.argv) > 5 and n not in sys.argv[5].split(): continue
    if not (out / a / n / "shot-00000.ppm").exists(): continue
    x, y = rd(out / a / n / "shot-00000.ppm"), rd(p)
    q = out / noise / n / "shot-00000.ppm" if noise else None
    if q and q.exists(): print(f"{n:14} A-A  {d(x, rd(q))}")
    print(f"{n:14} A-B  {d(x, y)}")
    Image.fromarray(np.clip(np.abs(y - x) * 8, 0, 255).astype(np.uint8)).save(out / f"diff-{b}-{n}.png")
