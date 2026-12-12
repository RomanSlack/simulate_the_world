"""Owner-view identity check (clouds-0021): |A - B1| against the run-to-run noise |B1 - B2|.
  python3 owner_diff.py OUT   (OUT from owner_ab.sh)"""
import sys

import numpy as np
from PIL import Image

out = sys.argv[1]
im = {k: np.asarray(Image.open(f"{out}/{k}/shot-00000.ppm").convert("RGB")).astype(np.int32) for k in ["A", "B1", "B2"]}
for a, b in [("A", "B1"), ("B1", "B2")]:
    d = np.abs(im[a] - im[b]).max(-1)
    print(f"{a} vs {b}: identical={bool((d == 0).all())} mean={d.mean():.4f}/255 p99={np.percentile(d, 99):.1f} max={d.max()} px>2={(d > 2).mean() * 100:.3f}%")
