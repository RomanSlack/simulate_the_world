#!/usr/bin/env python3
"""camera-optics-0012: path radiance of a black target over the slant path to vv014's darkest
shade, relative to the sky at 20 deg, from libRadtran (the method of lighting-gi's
vv014_path_lrt.py: L_path(A->B) = L(A, dir) - T(A, B) L(B, dir), DISORT 16 streams
pseudospherical, plane-parallel, T from the zenith direct beam with delta-M off).

Geometry from vv014_depth.py: the photo's darkest 1% in the shaded north slope (right third)
lie at 2.34 to 2.79 km (median 2.55), view elevation 10.7 deg, azimuth about 153.8 deg.
Camera 5 m above 1508.4 m. Sun from the NOAA formula at 2008-06-12T00:52Z.

    nice -n 19 python3 -I vv014_path_ratio.py
"""
import json
import math
import sys
import tempfile
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import sky_color_lrt as sc  # noqa: E402

lr = sc.lr
VIEW_AZ, EL, SKY_EL = 153.8, 10.7, 20.0
DIST_KM = [2.3, 2.55, 2.8]
EYE_KM = 0.005
GROUND_KM = 1.5084
AODS = [0.0, 0.03, 0.05, 0.068, 0.10]


def b_height(d, el):
    e = math.radians(el)
    return d * math.sin(e) + (d * math.cos(e)) ** 2 / (2 * 6371.0)


def main():
    lat, lon, _, t, _, _, _, _ = sc.VIEWS["vv014"]
    sel, saz = sc.noaa_sun(t, lat, lon)
    levels = sorted({EYE_KM} | {round(EYE_KM + b_height(d, EL), 6) for d in DIST_KM})
    umu = sorted(-math.sin(math.radians(e)) for e in (EL, SKY_EL))
    out = {"sun_el": sel, "sun_az": saz, "view_az": VIEW_AZ, "el": EL, "dist_km": DIST_KM, "rows": []}
    for aod in AODS:
        w = sc.setup(GROUND_KM, max(aod, 0.001))
        base = lr.common_lines(True)
        if aod == 0.0:
            base = [l for l in base if not l.startswith("aerosol")]
        lv = "zout " + " ".join(f"{z:.6f}" for z in levels)
        rad = base + [f"sza {90 - sel:.5f}", "phi0 0", "umu " + " ".join(f"{u:.8f}" for u in umu), f"phi {(VIEW_AZ - saz) % 360:.4f}",
                      lv, "rte_solver disort", "number_of_streams 16", "pseudospherical"]
        tr = base + ["sza 0", lv, "rte_solver disort", "number_of_streams 16", "deltam off", "output_user lambda zout edir"]
        with tempfile.TemporaryDirectory(dir=w) as tmp:
            _, o_rad = lr.run_uvspec(rad, tmp)
            _, o_tr = lr.run_uvspec(tr, tmp)
        nz, nu = len(levels), len(umu)
        rows = [l.split() for l in o_rad.splitlines() if l.strip()]
        per = 2 + nu
        R = np.zeros((len(lr.WL), nz, nu))
        for i in range(len(lr.WL)):
            for k in range(nz):
                b = (i * nz + k) * per
                for u in range(nu):
                    R[i, k, u] = float(rows[b + 2 + u][2])
        T = np.array([[float(x) for x in l.split()] for l in o_tr.splitlines() if l.strip()])[:, 2].reshape(len(lr.WL), nz)
        ia = levels.index(EYE_KM)
        ue, us = umu.index(-math.sin(math.radians(EL))), umu.index(-math.sin(math.radians(SKY_EL)))
        _, sky = lr.to_rgb(R[:, ia, us])
        for d in DIST_KM:
            ib = levels.index(round(EYE_KM + b_height(d, EL), 6))
            tt = np.exp(-np.log(T[:, ib] / T[:, ia]) / math.sin(math.radians(EL)))  # dtau eye -> B along the slant
            lp = R[:, ia, ue] - tt * R[:, ib, ue]
            _, p = lr.to_rgb(lp)
            out["rows"].append({"aod550": aod, "d_km": d, "path_rgb": p.tolist(), "sky20_rgb": sky.tolist(),
                                "path_over_sky_G": float(p[1] / sky[1]), "path_BG": float(p[2] / p[1]), "path_RG": float(p[0] / p[1])})
            print(f"AOD {aod:.3f} d {d:.2f} km: path/sky20 G {p[1] / sky[1]:.4f}  path R/G {p[0] / p[1]:.2f} B/G {p[2] / p[1]:.2f}  (D65 basis)", flush=True)
    (sc.ROOT / "vv014_path_ratio.json").write_text(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
