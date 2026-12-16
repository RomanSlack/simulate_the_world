#!/usr/bin/env python3
"""Gallery figures for atmosphere-0004 (sky-view LUT and composite).

Usage: sky_figures.py <render_dir> <out.jpg> [--title TEXT]

Reads the frames written by `sky-bench render <dir>` (color.hdr read back, linear
Rec.709 radiance, pre_exposure 1) and writes a contact sheet. Exposure per frame from its
median luminance (a stand-in for camera-optics' auto exposure), Narkowicz ACES fit, sRGB.
"""
import json
import sys
from pathlib import Path

import numpy as np

import compare as C


def main():
    d = Path(sys.argv[1])
    out = Path(sys.argv[2])
    meta = json.loads((d / "frames.json").read_text())
    w, h = meta["size"]
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    frames = meta["frames"]
    cols = 2
    rows = (len(frames) + cols - 1) // cols
    fig, axes = plt.subplots(rows, cols, figsize=(cols * 4.8, rows * 2.95), facecolor="black")
    for ax in axes.flat:
        ax.set_axis_off()
    for k, f in enumerate(frames):
        img = np.fromfile(d / f"{f['name']}.f32", dtype=np.float32).reshape(h, w, 3)
        y = img @ C.LUMA
        # Median over lit pixels: from orbit, space is exactly black.
        exposure = 0.18 / max(float(np.median(y[y > 0])), 1e-12)
        ax = axes.flat[k]
        ax.imshow(C.tonemap(img, exposure))
        ax.set_title(f"{f['name']}: sun {f['sun_elevation_deg']:+g} deg, median Y {np.median(y):.3g} W m-2 sr-1",
                     color="white", fontsize=7)
    fig.suptitle(sys.argv[sys.argv.index("--title") + 1] if "--title" in sys.argv else
                 "atmosphere.composite from the Salt Lake Valley floor (no terrain, no sun disc)", color="white", fontsize=8)
    fig.tight_layout()
    fig.savefig(out, dpi=100, facecolor="black", pil_kwargs={"quality": 87})
    print(json.dumps({"figure": str(out)}))


if __name__ == "__main__":
    main()
