"""Near-black line artefacts below the horizon in live-engine stills (rock1, 2026-12-12).

The vv009 regression: thin black wedges on the valley floor, different from run to run (the
forest stand's resolve, see journal 2026-12-12). A pixel counts if the DEM ray-cast from the
view's pose (dist.py) hits terrain there (2 px in from the DEM horizon) and its luminance
is under 0.45 x the median of the 9 px vertical window around it, where that median is
over 40 (8-bit mean of r, g, b). Such pixels form a line if their connected component is
over 40 px wide and at most 6 px tall. Runs differ, so pass several renders of the same
command: the check fails if any render has a line.

  python bench/mountains/holes.py VIEW RENDER [RENDER ...] [--json OUT]   (exit 1 on a line)
  bench/mountains/holes.sh VIEW N OUT_DIR [extra stw flags]                (N renders, then this)
"""
import argparse
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import score  # noqa: E402

MIN_W, MAX_H = 40, 6


def lines(img, ground):
    y = img.mean(-1)
    med = ndimage.median_filter(y, size=(9, 1))
    dark = (y < 0.45 * med) & (med > 40) & ground
    lab, _ = ndimage.label(dark)
    out = []
    for k, s in enumerate(ndimage.find_objects(lab)):
        if s is not None and s[1].stop - s[1].start > MIN_W and s[0].stop - s[0].start <= MAX_H:
            out.append({"row": s[0].start, "x0": s[1].start, "x1": s[1].stop, "px": int((lab[s] == k + 1).sum())})
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("view")
    ap.add_argument("renders", nargs="+")
    ap.add_argument("--json")
    a = ap.parse_args()
    dist = np.load(score.DATA / "derived/bench/mountains" / f"{a.view}_dist.npy")
    ground = ~ndimage.binary_dilation(~np.isfinite(dist), iterations=2)
    res = []
    for r in a.renders:
        im = Image.open(r).convert("RGB")
        if im.size != (dist.shape[1], dist.shape[0]):
            im = im.resize((dist.shape[1], dist.shape[0]), Image.NEAREST)
        found = lines(np.asarray(im).astype(np.float64), ground)
        res.append({"render": r, "lines": len(found), "px": sum(f["px"] for f in found), "where": found[:8]})
        print(f"{a.view} {r}: {len(found)} lines, {res[-1]['px']} px" + (f" (first at row {found[0]['row']}, x {found[0]['x0']}-{found[0]['x1']})" if found else ""))
    bad = sum(1 for x in res if x["lines"])
    print(f"{a.view}: {bad} of {len(res)} renders with near-black lines below the horizon")
    if a.json:
        Path(a.json).write_text(json.dumps({"view": a.view, "renders_with_lines": bad, "runs": res}, indent=1))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
