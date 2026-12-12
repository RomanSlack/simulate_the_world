#!/usr/bin/env python3
"""Valley View sky metrics (atmosphere-0013): engine (valley-bench JSON) vs libRadtran (valley_ref.py).

    python3 -I compare_valley.py ENGINE.json [REF_CASE]   # REF_CASE default aod135 (the day)

Metrics (definitions in tasks/atmosphere/0013-valley-view-sky-sun-haze.md):
- sky_de2000_p95 / _median / _max: CIEDE2000 between engine and reference sky radiance on the
  view grid (zenith 0 to 89.5, relative azimuth 0 to 180 every 10 deg; points within 3 deg of
  the sun excluded, they belong to the disc and aureole metric). Both converted to CIELAB with
  one white: D65 chromaticity at Yn = the reference's global horizontal illuminance / pi
  (a white Lambertian card in the reference light). Absolute brightness errors therefore count.
- hue_diff_mean: mean CIELAB hue angle difference, engine minus reference, over grid points
  with reference chroma >= 5 (positive = more violet for a blue sky; atmosphere-0014).
- sky_lum_rmse: relative RMSE of luminance on the same grid.
- e_dir_err, e_dif_err: direct and diffuse horizontal illuminance, relative.
- targets: apparent contrast against the sky just above the ridge of an albedo-0.08 face lit by
  the global horizontal illuminance: C = (L0 T + L_in - L_sky) / L_sky (luminance), engine only
  (the reference is plane-parallel and has no finite paths); compared with the photos later.
"""
import json
import math
import sys
from pathlib import Path

import numpy as np

REF = Path("/data/stw/refs/valley-view/lrt/valley_ref.json")
M = np.array([[0.4124564, 0.3575761, 0.1804375], [0.2126729, 0.7151522, 0.0721750], [0.0193339, 0.1191920, 0.9503041]])
D65 = np.array([0.95047, 1.0, 1.08883])
YW = np.array([0.2126729, 0.7151522, 0.0721750])


def lab(rgb, yn):
    xyz = np.asarray(rgb) @ M.T / (yn * D65)
    f = np.where(xyz > (6 / 29) ** 3, np.cbrt(xyz), xyz / (3 * (6 / 29) ** 2) + 4 / 29)
    return np.stack([116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])], -1)


def de2000(a, b):
    L1, a1, b1 = a[..., 0], a[..., 1], a[..., 2]
    L2, a2, b2 = b[..., 0], b[..., 1], b[..., 2]
    C1, C2 = np.hypot(a1, b1), np.hypot(a2, b2)
    Cb = (C1 + C2) / 2
    G = 0.5 * (1 - np.sqrt(Cb**7 / (Cb**7 + 25**7)))
    a1p, a2p = (1 + G) * a1, (1 + G) * a2
    C1p, C2p = np.hypot(a1p, b1), np.hypot(a2p, b2)
    h1p, h2p = np.degrees(np.arctan2(b1, a1p)) % 360, np.degrees(np.arctan2(b2, a2p)) % 360
    dLp, dCp = L2 - L1, C2p - C1p
    dh = h2p - h1p
    dh = np.where(C1p * C2p == 0, 0, np.where(dh > 180, dh - 360, np.where(dh < -180, dh + 360, dh)))
    dHp = 2 * np.sqrt(C1p * C2p) * np.sin(np.radians(dh / 2))
    Lbp, Cbp = (L1 + L2) / 2, (C1p + C2p) / 2
    hs = h1p + h2p
    hbp = np.where(C1p * C2p == 0, hs, np.where(np.abs(h1p - h2p) > 180, np.where(hs < 360, (hs + 360) / 2, (hs - 360) / 2), hs / 2))
    T = 1 - 0.17 * np.cos(np.radians(hbp - 30)) + 0.24 * np.cos(np.radians(2 * hbp)) + 0.32 * np.cos(np.radians(3 * hbp + 6)) - 0.20 * np.cos(np.radians(4 * hbp - 63))
    SL = 1 + 0.015 * (Lbp - 50) ** 2 / np.sqrt(20 + (Lbp - 50) ** 2)
    SC, SH = 1 + 0.045 * Cbp, 1 + 0.015 * Cbp * T
    RT = -2 * np.sqrt(Cbp**7 / (Cbp**7 + 25**7)) * np.sin(np.radians(60 * np.exp(-(((hbp - 275) / 25) ** 2))))
    return np.sqrt((dLp / SL) ** 2 + (dCp / SC) ** 2 + (dHp / SH) ** 2 + RT * (dCp / SC) * (dHp / SH))


def main():
    eng = json.loads(Path(sys.argv[1]).read_text())
    case = sys.argv[2] if len(sys.argv) > 2 else "aod135"
    ref = json.loads(REF.read_text())
    r = ref["cases"][case]
    vza, raz = np.array(ref["meta"]["vza_deg"]), np.array(ref["meta"]["raz_deg"])
    assert np.allclose(vza, eng["vza_deg"]) and np.allclose(raz, eng["raz_deg"])
    er, ee = np.array(r["rgb"]), np.array(eng["rgb"])
    sz = math.radians(90 - ref["meta"]["sun_el_deg"])
    Z, A = np.meshgrid(np.radians(vza), np.radians(raz), indexing="ij")
    cosang = np.cos(Z) * math.cos(sz) + np.sin(Z) * math.sin(sz) * np.cos(A)
    keep = np.degrees(np.arccos(np.clip(cosang, -1, 1))) > 3.0
    eg_ref = np.array(r["edir_rgb"]) + np.array(r["edn_rgb"])
    yn = float(eg_ref @ YW) / math.pi
    lr, le = lab(er, yn), lab(ee, yn)
    de = de2000(lr, le)[keep]
    dh = (np.degrees(np.arctan2(le[..., 2], le[..., 1]) - np.arctan2(lr[..., 2], lr[..., 1])) + 180) % 360 - 180
    cm = keep & (np.hypot(lr[..., 1], lr[..., 2]) >= 5)
    yr, ye = (er @ YW)[keep], (ee @ YW)[keep]
    ed_e, ef_e = np.array(eng["edir_rgb"]) @ YW, np.array(eng["edn_rgb"]) @ YW
    ed_r, ef_r = np.array(r["edir_rgb"]) @ YW, np.array(r["edn_rgb"]) @ YW
    eg_e = ed_e + ef_e
    tg = []
    for t in eng["targets"]:
        tr, lin, sky = np.array(t["transmittance_rgb"]), np.array(t["inscatter_rgb"]), np.array(t["sky_above_rgb"])
        l0 = 0.08 * (np.array(eng["edir_rgb"]) + np.array(eng["edn_rgb"])) / math.pi
        L = l0 * tr + lin
        tg.append({"name": t["name"], "d_km": t["distance_km"], "contrast": round(float((L @ YW - sky @ YW) / (sky @ YW)), 4),
                   "T_green": round(float(tr[1]), 4), "haze_fraction": round(float((lin @ YW) / (L @ YW)), 4)})
    out = {"engine": sys.argv[1], "ref_case": case, "engine_aod": eng["aod550"], "n": int(keep.sum()),
           "sky_de2000_p95": round(float(np.percentile(de, 95)), 3), "sky_de2000_median": round(float(np.median(de)), 3),
           "sky_de2000_max": round(float(de.max()), 3), "hue_diff_mean": round(float(dh[cm].mean()), 2), "sky_lum_rmse": round(float(np.sqrt(np.mean(((ye - yr) / yr) ** 2))), 4),
           "e_dir_lx": [round(683 * ed_e), round(683 * ed_r)], "e_dif_lx": [round(683 * ef_e), round(683 * ef_r)],
           "e_dir_err": round(float(ed_e / ed_r - 1), 4), "e_dif_err": round(float(ef_e / ef_r - 1), 4),
           "diffuse_fraction": [round(float(ef_e / eg_e), 4), round(float(ef_r / (ed_r + ef_r)), 4)], "targets": tg}
    print(json.dumps(out))


if __name__ == "__main__":
    main()
