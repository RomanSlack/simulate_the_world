"""Reference photo statistics for the realism score (trees-conifer-0010).

    python refs.py [--check]

Segments every annotated photo of spike S5c's manifest (spikes/s5c-crown-density/
references-manifest.json, 14 used) plus this layer's additions
(eval/references-tc0010.json) with the shared `silhouette.photo_mask`, and writes
$STW_DATA/bench/refs/heldout/trees-conifer/refstats-tc0010.json (score with
TC_REFSTATS=refstats-tc0010.json). Adding the owner-supplied photos of
eval/references-tc0012.json (trees-conifer-0012) gives refstats-tc0012.json
(TC_REFSTATS=refstats-tc0012.json). refstats-s5c.json is never touched. --check only
verifies that the S5c photos reproduce refstats-s5c.json.

Photos are evaluation only: they live under $STW_DATA, never in git or the gallery,
never as textures, and the held-out ones are never used while climbing.
"""

import json
import math
import os
import sys
from pathlib import Path

import numpy as np
from PIL import Image

import silhouette as S

HERE = Path(__file__).parent
DATA = Path(os.environ.get("STW_DATA", "/data/stw"))
REFDIR = DATA / "bench" / "refs" / "heldout" / "trees-conifer"
MANIFESTS = [HERE.parents[2] / "spikes" / "s5c-crown-density" / "references-manifest.json", HERE / "references-tc0010.json", HERE / "references-tc0012.json"]


def rows_for(manifest):
    out = []
    for ann in json.loads(manifest.read_text())["photos"]:
        if "top_xy" not in ann or ann.get("exclude"):
            continue
        rgb = np.asarray(Image.open(REFDIR / ann["file"]).convert("RGB")).astype(np.float64) / 255.0
        m, thr = S.photo_mask(rgb, ann)
        Image.fromarray(((~m) * 255).astype(np.uint8)).save(REFDIR / "masks" / (Path(ann["file"]).stem + "-mask.png"))
        st = S.stats(m, tuple(ann.get("clean_rel", (0.0, 1.0))))
        st.update(file=ann["file"], species=ann["species"], split=ann["split"], otsu=thr, source=manifest.name)
        out.append(st)
        print(f"{ann['file']:14s} {st['split']:7s} clean {ann.get('clean_rel', [0, 1])} wh {st['crown_wh']:.3f} gaps {st['gap_lower']:.2f} {st['gap_mid']:.2f} {st['gap_upper']:.2f}")
    return out


def same(a, b):
    if isinstance(a, list):
        return all(same(x, y) for x, y in zip(a, b))
    if a is None or b is None or (isinstance(a, float) and math.isnan(a)):
        return (a is None or math.isnan(a)) and (b is None or (isinstance(b, float) and math.isnan(b)))
    return abs(a - b) < 1e-9 if isinstance(a, float) else a == b


def main():
    (REFDIR / "masks").mkdir(exist_ok=True)
    s5c = rows_for(MANIFESTS[0])
    old = {r["file"]: r for r in json.loads((REFDIR / "refstats-s5c.json").read_text())}
    bad = [r["file"] for r in s5c if any(not same(r[k], old[r["file"]][k]) for k in old[r["file"]] if k in r)]
    print("S5c photos reproduce refstats-s5c.json" if not bad and len(s5c) == len(old) else f"MISMATCH vs refstats-s5c.json: {bad}")
    if "--check" in sys.argv:
        return
    rows = s5c + rows_for(MANIFESTS[1])
    write(rows, "refstats-tc0010.json")
    write(rows + rows_for(MANIFESTS[2]), "refstats-tc0012.json")


def write(rows, name):
    out = REFDIR / name
    out.write_text(json.dumps(rows, indent=1).replace("NaN", "null"))
    for split in ("tune", "holdout"):
        sel = [r for r in rows if r["split"] == split]
        whole = [r for r in sel if r["fill_ratio"] is not None and not (isinstance(r["fill_ratio"], float) and math.isnan(r["fill_ratio"]))]
        med = [float(np.nanmedian([np.nan if r[k] is None else r[k] for r in sel])) for k in ("gap_lower", "gap_mid", "gap_upper")]
        print(f"{split}: {len(sel)} photos, {len(whole)} whole clean crowns, gap medians {med[0]:.3f} {med[1]:.3f} {med[2]:.3f}")
    print("wrote", out)


if __name__ == "__main__":
    main()
