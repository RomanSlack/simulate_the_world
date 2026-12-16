#!/usr/bin/env python3
"""camera-optics-0013 gates from cam13_shots.sh output:
- grey card: AWB gains identical with and without the shadow chroma;
- midtone chroma: mean C* of pixels at display L* 40-70 (on vs off) within 2%;
- shadow change: mean C* at L* < 15 (on vs off);
- Dive stills: mean absolute code difference, space pixels (all channels < 3) unchanged.

    python3 -I cam13_gates.py OUT
"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
from dull_metrics import lab_img  # noqa: E402
from frame_to_radiance import srgb_to_lin  # noqa: E402

o = Path(sys.argv[1])


def img(p):
    return np.asarray(Image.open(p).convert("RGB")).astype(float) / 255


def chroma_bands(a):
    lab = lab_img(srgb_to_lin(a))
    L, C = lab[..., 0], np.hypot(lab[..., 1], lab[..., 2])
    return {k: (float(C[m].mean()) if m.sum() > 100 else float("nan"), int(m.sum()))
            for k, m in (("L<8", L < 8), ("L8-15", (L >= 8) & (L < 15)), ("L15-40", (L >= 15) & (L < 40)), ("L40-70", (L >= 40) & (L < 70)))}


res = {}
for v in ("vv014", "vv003", "owner"):
    off, on = img(o / "off" / f"{v}_auto.png"), img(o / "on" / f"{v}_auto.png")
    wb = [json.loads([l for l in open(o / d / f"{v}_auto.stats.jsonl") if '"type":"frame"' in l][-1])["wb"] for d in ("off", "on")]
    a, b = chroma_bands(off), chroma_bands(on)
    res[v] = {"wb_off": wb[0], "wb_on": wb[1], "C_off": a, "C_on": b,
              "C_ratio": {k: round(b[k][0] / a[k][0], 4) for k in a}}
    print(v, "wb equal:", np.allclose(wb[0], wb[1], rtol=1e-6), " C* on/off:", res[v]["C_ratio"], " px:", {k: a[k][1] for k in a})
for f in sorted((o / "orbit").glob("shot-*.ppm")):
    a, b = img(o / "orbit_off" / f.name), img(f)
    space = (a.max(-1) < 3 / 255)
    d = np.abs(a - b) * 255
    res[f.name] = {"mean_abs_code": float(d.mean()), "max_code": float(d.max()), "space_px": float(space.mean()),
                   "space_max_code_diff": float(d[space].max()) if space.any() else 0.0,
                   "space_changed_frac": float((d[space].max(-1) > 0.5).mean()) if space.any() else 0.0, "C": {k: (round(x[0], 2), round(y[0], 2)) for (k, x), y in zip(chroma_bands(a).items(), chroma_bands(b).values())}}
    print(f.name, {k: (round(v, 3) if isinstance(v, float) else v) for k, v in res[f.name].items()})
(o / "gates.json").write_text(json.dumps(res, indent=1))
