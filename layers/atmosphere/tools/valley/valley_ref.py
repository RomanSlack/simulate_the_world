#!/usr/bin/env python3
"""libRadtran sky reference for the Valley View (atmosphere-0013). Offline, evaluation only.

    python3 -I valley_ref.py run        # DISORT cases not yet on disk (resumable)
    python3 -I valley_ref.py assemble   # Rec.709 tables -> $STW_DATA/refs/valley-view/lrt/valley_ref.json

Reuses tools/reference/libradtran_ref.py (same gases, OPAC continental clean mass profile from
the local ground, Kurucz 5 nm solar, CIE 1931 to Rec.709) with:
- sun at 2012-06-25 21:00 UTC over 40.7036 N 111.8910 W: elevation 64.42 deg (NOAA formula;
  celestial's DE440 value agrees to 0.01 deg, see the task file),
- aerosol optical depth at 550 nm per case: 0.082 (the engine's Natural Present preset),
  0.068 and 0.098 (AERONET NEON_ONAQ June-July median and 75th percentile, 597 days),
  0.135 (MERRA-2 via NASA POWER hourly at 20:30 and 21:30 UTC, 0.14 and 0.13),
- Lambertian ground albedo 0.10 (terrain-0011's regional albedo here is 0.112/0.093/0.061),
- a finer view grid (zenith 0 to 89.5, relative azimuth 0 to 180 every 10 deg).
Each case is written as JSON the moment it finishes.
"""
import json
import math
import sys
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "reference"))
import libradtran_ref as lr  # noqa: E402

SUN_EL = 64.42
ALBEDO = 0.10
CASES = {"aod050": 0.050, "aod082": 0.082, "aod068": 0.068, "aod098": 0.098, "aod135": 0.135}
VZA = [float(z) for z in range(0, 90, 5)] + [89.5]
RAZ = [float(a) for a in range(0, 181, 10)]
ROOT = Path(lr.WORK).parent / "valley-view/lrt"


def setup(case):
    w = ROOT / case
    (w / "runs").mkdir(parents=True, exist_ok=True)
    lr.WORK = w
    lr.AOD550 = CASES[case]
    lr.ALBEDO = ALBEDO
    lr.VZA = VZA
    lr.RAZ = RAZ
    return w


def run_one(case):
    w = setup(case)
    dst = w / "disort.json"
    if dst.exists():
        return case, "cached"
    if not (w / "continental_clean_site.dat").exists():
        lr.prep()
    import tempfile
    with tempfile.TemporaryDirectory(dir=w) as tmp:
        lines = lr.common_lines(True) + [
            f"sza {90.0 - SUN_EL}", "phi0 0",
            "umu " + " ".join(f"{-math.cos(math.radians(z)):.8f}" for z in VZA),
            "phi " + " ".join(f"{a:.1f}" for a in RAZ),
            "zout sur", "rte_solver disort", "number_of_streams 16", "pseudospherical",
        ]
        inp, out = lr.run_uvspec(lines, tmp)
    edir, edn, rad = lr.parse_disort(out, len(VZA), len(RAZ))
    res = {"case": case, "aod550": CASES[case], "albedo": ALBEDO, "sun_el": SUN_EL,
           "edir": edir.tolist(), "edn": edn.tolist(), "radiance": rad.tolist(), "uvspec_input": inp}
    tmpf = dst.with_suffix(".tmp")
    tmpf.write_text(json.dumps(res))
    tmpf.rename(dst)
    return case, "done"


def assemble():
    out = {"meta": {"generator": "layers/atmosphere/tools/valley/valley_ref.py", "sun_el_deg": SUN_EL, "albedo": ALBEDO,
                    "vza_deg": VZA, "raz_deg": RAZ, "raz_convention": "0 = towards the sun",
                    "units": "radiance W m-2 sr-1 per linear Rec.709 channel; irradiance W m-2 per channel; Y luminance-weighted (x683 for cd/m2, lx)"},
           "cases": {}}
    for case in CASES:
        d = json.loads((ROOT / case / "disort.json").read_text())
        rad = np.array(d["radiance"])  # [wl][umu][phi]
        xyz, rgb = lr.to_rgb(np.moveaxis(rad, 0, -1))
        _, edir = lr.to_rgb(np.array(d["edir"]))
        _, edn = lr.to_rgb(np.array(d["edn"]))
        exyz_dir, _ = lr.to_rgb(np.array(d["edir"]))
        exyz_dn, _ = lr.to_rgb(np.array(d["edn"]))
        out["cases"][case] = {"aod550": d["aod550"], "rgb": rgb.tolist(), "Y": xyz[..., 1].tolist(),
                              "edir_rgb": edir.tolist(), "edn_rgb": edn.tolist(),
                              "edir_Y": float(exyz_dir[1]), "edn_Y": float(exyz_dn[1])}
        print(case, "E_dir", round(683 * exyz_dir[1]), "lx  E_diff", round(683 * exyz_dn[1]), "lx  diffuse fraction",
              round(exyz_dn[1] / (exyz_dir[1] + exyz_dn[1]), 4))
    p = ROOT / "valley_ref.json"
    p.write_text(json.dumps(out))
    print("wrote", p)


if __name__ == "__main__":
    if sys.argv[1] == "run":
        with ProcessPoolExecutor(4) as ex:
            for r in ex.map(run_one, list(CASES)):
                print(*r, flush=True)
    elif sys.argv[1] == "assemble":
        assemble()
