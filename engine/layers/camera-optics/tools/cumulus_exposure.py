#!/usr/bin/env python3
"""Where cameras put cumulus, against engine views (camera-optics-0016). Evaluation only.

    cumulus_exposure.py ENGINE.jpg...

Clouds = near-neutral, bright pixels in the top half of the frame, the same rule for photos and
renders. Prints display codes and stops over the meter through the inverted CAMERA_CURVE. Photos:
daytime cumulus with land in the frame from $STW_DATA/refs/valley-view/clouds.
"""
import json, os, re, sys
from pathlib import Path

import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from camera_fit import apply_curve, encode, srgb_decode  # noqa: E402

REFS = Path(os.environ.get("STW_DATA", "/data/stw")) / "refs/valley-view/clouds"
LATE = ("c91120760", "c91983450", "c92632", "c87767169", "c87767364", "c46489894")  # evening light
CURVE = re.search(r"CAMERA_CURVE: \[f32; 15\] =\s*\[(.*?)\];", (HERE / "../src/pass.rs").read_text(), re.S)[1]
STOPS = np.arange(-9, 4.5, 0.01)
TONE = np.ravel(apply_curve(2.0**STOPS, np.array([float(v) for v in CURVE.split(",") if v.strip()] + [1.0])))


def cloud(path):
    a = np.asarray(Image.open(path).convert("RGB").resize((640, 427)), float)[:213]
    y = srgb_decode(a / 255) @ np.array([0.2126, 0.7152, 0.0722])
    m = (np.ptp(a, axis=-1) / np.maximum(a.max(-1), 1) < 0.18) & (y > 0.18)
    if m.mean() < 0.04:
        return None
    q = np.percentile(y[m], [25, 50, 75, 95])
    return [*(255 * encode(q)).round(), np.interp(q[1], TONE, STOPS), (y > 0.97).mean()]


if __name__ == "__main__":
    rows = []
    for m in map(json.loads, open(REFS / "manifest.jsonl")):
        t = m.get("tags", {})
        if t.get("terrain_in_frame") == "yes" and t.get("sun_in_frame") != "yes" and not any(k in m["file"] for k in LATE):
            rows.append(cloud(REFS / m["file"]))
    rows = np.array([r for r in rows if r])
    print("cloud code p25 p50 p75 p95, median in stops over the meter, share of the frame clipped")
    for name, r in zip(("p10", "p50", "p90"), np.percentile(rows, [10, 50, 90], 0)):
        print(f"{len(rows)} photos {name}", np.round(r, 3).tolist())
    for p in sys.argv[1:]:
        r = cloud(p)
        print(p, "no cloud" if r is None else np.round(r, 3).tolist())
