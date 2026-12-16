#!/usr/bin/env python3
"""Display-space sky error vs clean-day photos (atmosphere-0013).

    python3 -I photo_de.py REGIONS.json

For each render in a regions.py output: CIEDE2000 of its sky_top and sky_ridge box medians
against the mean CIELAB of the clean-day photos' boxes (kind "photo"), and the ridge contrast
difference. Photos are only those screened clean (AERONET NEON_ONAQ AOD550 <= 0.05 that day).
"""
import json
import sys

import numpy as np

sys.path.insert(0, __file__.rsplit("/", 1)[0])
from compare_valley import de2000  # noqa: E402

r = json.load(open(sys.argv[1]))
ph = [v for v in r.values() if v["kind"] == "photo"]
ref = {k: np.mean([np.array(p[k]["lab"][:3]) for p in ph], 0) for k in ("sky_top", "sky_ridge")}
rc = np.mean([p["ridge_contrast_lin"] for p in ph])
print("photos", {k: v.round(1).tolist() for k, v in ref.items()}, "ridge_contrast", round(rc, 3))
for v in r.values():
    if v["kind"] != "render":
        continue
    d = {k: round(float(de2000(np.array(v[k]["lab"][:3]), ref[k])), 2) for k in ref}
    print(v["label"], d, "mean", round(sum(d.values()) / 2, 2), "ridge_contrast", v["ridge_contrast_lin"], "diff", round(v["ridge_contrast_lin"] - rc, 3))
