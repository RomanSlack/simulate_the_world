#!/usr/bin/env python3
"""Images of examples/clouds_bench.rs (clouds-0006).

  bench_images.py png DIR [DEST]   every DIR/*.ppm to PNG (DEST defaults to DIR)
  bench_images.py flip DIR         clouds.temporal_err: FLIP (LDR, default viewing
                                   conditions) of temporal-NNNNN.ppm and nohist-NNNNN.ppm
                                   against ref-NNNNN.ppm; per frame the mean over the
                                   image and over cloud pixels (mask-NNNNN.pgm, T < 0.98,
                                   upsampled 2x); p95 over frames. Writes DIR/flip.json.

Needs numpy and Pillow; `flip` needs flip_evaluator (pip install flip-evaluator).
"""
import json
import pathlib
import sys

import numpy as np
from PIL import Image


def load(p):
    return np.asarray(Image.open(p).convert("RGB"), dtype=np.float32) / 255.0


def to_png(d, dest):
    dest.mkdir(parents=True, exist_ok=True)
    for p in sorted(d.glob("*.ppm")):
        Image.open(p).save(dest / (p.stem + ".png"), optimize=True)
        print(dest / (p.stem + ".png"))


def flip(d):
    import flip_evaluator as fe

    rows = []
    for ref in sorted(d.glob("ref-*.ppm")):
        n = ref.stem.split("-")[1]
        r = load(ref)
        m = np.asarray(Image.open(d / f"mask-{n}.pgm"), dtype=np.uint8) > 0
        m = np.repeat(np.repeat(m, 2, axis=0), 2, axis=1)[: r.shape[0], : r.shape[1]]
        row = {"frame": int(n), "cloud_px_frac": float(m.mean())}
        for tag in ("temporal", "nohist"):
            t = load(d / f"{tag}-{n}.ppm")
            emap, mean, _ = fe.evaluate(r, t, "LDR", applyMagma=False)
            emap = np.asarray(emap).reshape(r.shape[:2])
            row[tag] = float(mean)
            row[tag + "_cloud"] = float(emap[m].mean()) if m.any() else None
        rows.append(row)
        print(row)

    def p95(k):
        v = [x[k] for x in rows if x[k] is not None]
        return float(np.percentile(v, 95)) if v else None

    out = {
        "frames": len(rows),
        "temporal_err_p95": p95("temporal"),
        "nohist_err_p95": p95("nohist"),
        "temporal_err_cloud_p95": p95("temporal_cloud"),
        "nohist_err_cloud_p95": p95("nohist_cloud"),
        "temporal_err_mean": float(np.mean([x["temporal"] for x in rows])),
        "rows": rows,
    }
    (d / "flip.json").write_text(json.dumps(out, indent=1))
    print({k: v for k, v in out.items() if k != "rows"})


if __name__ == "__main__":
    cmd, d = sys.argv[1], pathlib.Path(sys.argv[2])
    if cmd == "png":
        to_png(d, pathlib.Path(sys.argv[3]) if len(sys.argv) > 3 else d)
    elif cmd == "flip":
        flip(d)
    else:
        sys.exit(__doc__)
