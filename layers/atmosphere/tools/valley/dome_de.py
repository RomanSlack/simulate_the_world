#!/usr/bin/env python3
"""Sky colour error of the CPU dome (`sky-bench cpu-dome`) vs the libRadtran dome tables, per
sun elevation, in CIEDE2000 (atmosphere-0014: is a colour fix safe at low sun and twilight?).

    python3 -I dome_de.py ENGINE_DOME.json

Reference: bench/refs/public/atmosphere/sky_dome_slc.json (AOD 0.082, albedo 0.3): DISORT for
sun >= 2 deg, MYSTIC at -4 deg. White as compare_valley.py: D65 at the reference's global
horizontal illuminance / pi; at -4 deg (no DISORT irradiance) the 99th percentile of the
reference sky luminance. Points within 3 deg of the sun excluded. Also the mean CIELAB hue
difference (engine minus reference) over points with chroma >= 5, the "violet" offset.
"""
import json
import math
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_valley import YW, de2000, lab  # noqa: E402

REF = Path(__file__).resolve().parents[4] / "bench/refs/public/atmosphere/sky_dome_slc.json"


def main():
    eng = json.loads(Path(sys.argv[1]).read_text())
    ref = json.loads(REF.read_text())
    vza, raz = np.array(ref["meta"]["vza_deg"]), np.array(ref["meta"]["raz_deg"])
    out = {}
    for e, ent in ref["dome"].items():
        src = "disort" if "disort" in ent else "mystic"
        r = np.array(ent[src]["rgb"], dtype=float)
        x = np.array(eng["dome"][e]["rgb"])
        sz = math.radians(90 - float(e))
        Z, A = np.meshgrid(np.radians(vza), np.radians(raz), indexing="ij")
        cosang = np.cos(Z) * math.cos(sz) + np.sin(Z) * math.sin(sz) * np.cos(A)
        keep = (np.degrees(np.arccos(np.clip(cosang, -1, 1))) > 3.0) & np.isfinite(r).all(-1)
        if src == "disort":
            yn = float((np.array(ent[src]["edir_rgb"]) + np.array(ent[src]["edn_rgb"])) @ YW) / math.pi
        else:
            yn = float(np.percentile((r @ YW)[keep], 99))
        lr, le = lab(r, yn), lab(x, yn)
        de = de2000(lr, le)[keep]
        hr = np.degrees(np.arctan2(lr[..., 2], lr[..., 1]))
        he = np.degrees(np.arctan2(le[..., 2], le[..., 1]))
        dh = (he - hr + 180) % 360 - 180
        cm = keep & (np.hypot(lr[..., 1], lr[..., 2]) >= 5)
        out[e] = {"ref": src, "de_p95": round(float(np.percentile(de, 95)), 3), "de_median": round(float(np.median(de)), 3),
                  "hue_diff_mean": round(float(dh[cm].mean()), 2) if cm.any() else None,
                  "lum_rmse": round(float(np.sqrt(np.mean((((x @ YW) - (r @ YW)) / (r @ YW))[keep] ** 2))), 4)}
    print(json.dumps(out))


if __name__ == "__main__":
    main()
