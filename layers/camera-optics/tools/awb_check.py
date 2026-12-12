#!/usr/bin/env python3
"""camera-optics-0011: which white balance did the cameras apply, against the engine AWB?

    python3 -I awb_check.py SHOTS_DIR      # dull_shots.sh output (<view>_auto.png, .stats.jsonl)

Per view:
- Light: libRadtran global horizontal irradiance (sky_color_lrt.py, the day's AOD), Rec.709
  under D65. Full neutralisation gains G/R and G/B, against the engine's AWB gains.
- Gains implied by the sky: the sky's colour (Rec.709, D65) is physics (libRadtran; Rayleigh
  only gives the bluest possible). The photo shows camera_gain x sky, so the camera's
  B/G gain = photo sky B/G / libRadtran sky B/G (same for R/G), at the elevations where the
  frame is sky. Upper bound on blue gain from the day's AOD, lower bound from Rayleigh only.
- Vegetation b/r (linear, region rules of dull_metrics): photo, engine after AWB, engine
  before AWB, and the engine with the camera gains implied by the sky.
- Bare/rock and concrete: median linear R/G and B/G and a*, b* in the photo (a neutral grey
  under a fully balanced camera reads R/G = B/G = 1; concrete and quartzite are slightly warm).
"""
import json
import sys
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from dull_metrics import load, lab_img, regions  # noqa: E402
from frame_to_radiance import inv_dorf, srgb_to_lin  # noqa: E402
import sky_color_lrt as sc  # noqa: E402


def main():
    shots = Path(sys.argv[1])
    out = {}
    for view in sc.VIEWS:
        st = [json.loads(l) for l in open(shots / f"{view}_auto.stats.jsonl") if '"type":"frame"' in l][-1]
        wb = np.array(st["wb"])
        day = json.loads((sc.ROOT / f"{view}_day.json").read_text())
        ray = json.loads((sc.ROOT / f"{view}_rayleigh.json").read_text())
        light = np.array(day["grey_light_rgb"])
        full = light[1] / light  # gains that neutralise the libRadtran grey-card light
        rep = json.loads((sc.ROOT / "report.json").read_text())[view]
        # implied camera gains from the sky (photo DoRF-linear rows of sky_color_lrt report)
        imp_b, imp_r = [], []
        for i, row in enumerate(rep):
            if row["BG_photo_dorf"] is None:
                continue
            for src, lst in ((day, "day"), (ray, "ray")):
                s = np.array(src["sky_rgb"][i])
                g = np.array(src["grey_light_rgb"])
                # row["BG_photo_dorf"] is photo B/G; libRadtran raw sky B/G = s[2]/s[1]
                imp_b.append((lst, row["el"], row["BG_photo_dorf"] / (s[2] / s[1])))
                imp_r.append((lst, row["el"], row["RG_photo_dorf"] / (s[0] / s[1])))
        e = load(shots / f"{view}_auto.png")
        p = load(sc.PHOTOS / f"{view}.jpg")
        e_c = inv_dorf(e)  # sensor fraction after AWB
        p_l = inv_dorf(np.minimum(p, 0.999))
        re_ = regions(lab_img(srgb_to_lin(e)))
        rp = regions(lab_img(srgb_to_lin(p)))
        r = {"wb_engine": wb.round(3).tolist(), "wb_full_libradtran": full.round(3).tolist(),
             "implied_from_sky_B": [(a, b, round(c, 3)) for a, b, c in imp_b],
             "implied_from_sky_R": [(a, b, round(c, 3)) for a, b, c in imp_r]}
        if rp["veg"].sum() > 500 and re_["veg"].sum() > 500:
            pv = np.median(p_l[rp["veg"]], 0)
            ev = np.median(e_c[re_["veg"]], 0)
            r["veg_b_over_r"] = {"photo": round(pv[2] / pv[0], 3), "engine_awb": round(ev[2] / ev[0], 3),
                                 "engine_no_awb": round(ev[2] / ev[0] * wb[0] / wb[2], 3)}
        if rp["rock"].sum() > 500:
            pr = np.median(p_l[rp["rock"]], 0)
            lab = lab_img(srgb_to_lin(p))[rp["rock"]]
            r["photo_rock"] = {"R/G": round(pr[0] / pr[1], 3), "B/G": round(pr[2] / pr[1], 3),
                               "a": round(float(np.median(lab[:, 1])), 1), "b": round(float(np.median(lab[:, 2])), 1)}
        out[view] = r
        print(view, json.dumps(r))
    (sc.ROOT / "awb_check.json").write_text(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
