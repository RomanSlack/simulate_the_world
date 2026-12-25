"""Table for bench/water_lean.sh: image differences in 8-bit levels, water pass p50 and minimum (ms)."""
import json, statistics as st, sys
from pathlib import Path
import numpy as np
from PIL import Image

out = Path(sys.argv[1])
rd = lambda p: np.asarray(Image.open(p).convert("RGB")).astype(np.int16)
def diff(x, y):
    e = np.abs(x - y).max(2)
    return f"mean {e.mean():.4f}  p99.9 {np.percentile(e, 99.9):.0f}  max {e.max()}  over 2: {100 * (e > 2).mean():.3f}%  bias {(y - x).mean():+.4f}"
def ms(d):
    g = [r for r in map(json.loads, open(d / "stats.jsonl")) if r["type"] == "gpu"][-80:]
    names = sorted({k for r in g for k in r["passes"] if k.startswith("water")})
    return "  ".join(f"{k} {st.median(v):.3f} (min {min(v):.3f})" for k in names for v in [[r["passes"].get(k, 0.0) for r in g]])
for p in sorted((out / "a").iterdir()):
    try:
        a, a2, b = (rd(out / k / p.name / "shot-00000.ppm") for k in ("a", "a2", "b"))
        print(f"{p.name}\n  a-a2 {diff(a, a2)}\n  a-b  {diff(a, b)}")
        for k in ("a", "a2", "b"): print(f"  {k:3}{ms(out / k / p.name)}")
        Image.fromarray(a.astype(np.uint8)).save(out / f"{p.name}-a.jpg", quality=92)
        Image.fromarray(b.astype(np.uint8)).save(out / f"{p.name}-b.jpg", quality=92)
        Image.fromarray(np.clip(np.abs(a - b) * 32, 0, 255).astype(np.uint8)).save(out / f"{p.name}-diff32.jpg", quality=92)
    except (OSError, ValueError) as e:
        print(p.name, "not complete:", e)
