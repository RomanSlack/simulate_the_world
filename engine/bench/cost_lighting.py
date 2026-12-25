"""bench/cost_lighting.py OUT: counts per pixel (cnt* runs) and equality and p50 of the others against `base`."""
import json, sys, statistics as st
from pathlib import Path
import numpy as np
W, H = 1920, 1080
C = ["horizon pages tested", "march steps", "march height reads", "page table probes", "contact steps", "of them same texel", "levels fallen back", "sun left before contact"]
def ld(d, e, t, c): return np.fromfile(next(d.glob("*" + e)), t).reshape(H, W, c)
def p50(d, k):
    v = [json.loads(x)["passes"].get(k, 0) for x in open(d / "stats.jsonl") if '"gpu"' in x][-80:-1]
    return st.median(v) if v else 0
for v in sorted(x for x in Path(sys.argv[1]).iterdir() if x.is_dir() and not x.name.startswith("tab-")):
    print("==", v.name)
    runs = {d.name: d for d in sorted(v.iterdir()) if list(d.glob("*.sunvis.f32"))}
    for n, d in runs.items():
        if not n.startswith("cnt"): continue
        s = ld(d, ".sunvis.f32", "<f4", 1)[..., 0]
        print(n, "sky share %.3f" % (s < 0).mean())
        for i, c in enumerate(C):
            q = s[i // 4::2, i % 4::4]; q = q[q >= 0]
            print("   %-26s mean %7.2f  p50 %5.0f  p95 %5.0f  max %5.0f  share>0 %.3f" % (c, q.mean(), np.median(q), np.percentile(q, 95), q.max(), (q > 0).mean()))
    b = runs.get("base")
    for n, d in runs.items():
        if n.startswith("cnt") or b is None: continue
        t = " ".join("%s %.3f" % (k.split(".")[1], p50(d, k)) for k in ("lighting.sun", "lighting.local"))
        o = []
        for e, ty, c in ((".sunvis.f32", "<f4", 1), (".skyvis.u8x4", "u1", 4), (".hdr.f16x4", "<f2", 4)):
            x, y = ld(d, e, ty, c)[..., :3].astype("f8"), ld(b, e, ty, c)[..., :3].astype("f8")
            z = np.abs(np.nan_to_num(x) - np.nan_to_num(y))
            if c == 4 and ty == "<f2": z = z / np.maximum(np.nan_to_num(np.abs(y)).mean(), 1e-9)
            o.append("%s mean %.6f max %.4f changed %.5f" % (e.split(".")[1], z.mean(), z.max(), (z.max(-1) > (1e-3 if ty != "u1" else 0)).mean()))
        print("%-9s p50 ms: %s | %s" % (n, t, " | ".join(o)))
    for n, d in runs.items():
        h = [json.loads(x)["passes"].get("app.horizon_pages", 0) for x in open(d / "stats.jsonl") if '"gpu"' in x]
        if h: print("%-9s horizon pages ms: p50 %.3f p99 %.3f max %.3f, frames over 0.02 ms %d of %d" % (n, st.median(h), sorted(h)[int(len(h) * .99)], max(h), sum(x > 0.02 for x in h), len(h)))
