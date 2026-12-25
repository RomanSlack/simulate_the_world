"""Table of bench/dive_ab.sh: picture difference (8-bit levels) and per-pass p50 (ms), switch off and on."""
import json, sys
from pathlib import Path
import numpy as np
from PIL import Image

out, frames = Path(sys.argv[1]), sys.argv[2:]

def image(k, f):
    p = sorted((out / k / f).glob("*.ppm"))
    return np.asarray(Image.open(p[0]).convert("RGB")).astype(np.int16) if p else None

def passes(k, f):
    t = {}
    p = out / k / f / "stats.jsonl"
    rows = [r for r in map(json.loads, p.read_text().splitlines()) if r["type"] == "gpu"] if p.exists() else []
    for r in rows[-40:]:
        for name, ms in r["passes"].items():
            t.setdefault(name, []).append(ms)
    return {n: float(np.median(v)) for n, v in t.items()}

def diff(x, y):
    if x is None or y is None:
        return "missing"
    e = np.abs(x - y).max(2)
    return f"mean {e.mean():.4f} p99 {np.percentile(e, 99):.0f} max {e.max():3d} over8 {(e > 8).sum():6d} px"

for f in frames:
    a, a2, b = (image(k, f) for k in ("a", "a2", "b"))
    print(f"== {f}\n  off-off {diff(a, a2)}\n  off-on  {diff(a, b)}")
    ta, tb = passes("a", f), passes("b", f)
    print(f"  sum of passes: off {sum(ta.values()):.2f} on {sum(tb.values()):.2f}")
    for n in sorted(ta, key=lambda n: -ta[n]):
        if ta[n] >= 0.05 or abs(ta[n] - tb.get(n, 0)) > 0.03:
            print(f"    {n:34} {ta[n]:6.2f} {tb.get(n, 0):6.2f}")
    if a is not None and b is not None:
        Image.fromarray(np.hstack([a, b]).astype(np.uint8)).save(out / f"{f}.jpg", quality=88)
