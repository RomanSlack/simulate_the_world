#!/usr/bin/env python3
"""RGB-only error of the engine (spec open question 2, atmosphere-0004).

Usage: spectral_compare.py <spectral_engine.json>

Input from `sky-bench spectral`: the engine model (CPU path: CPU LUTs and the f64 ray
march) run at 81 wavelengths, 380 to 780 nm every 5 nm, with parameters fitted per
wavelength by derive_params.py and the OPAC phase function per wavelength from
opac_phase.py, and the same model at the engine's 3 wavelengths (630/550/445). Spectral
radiance is converted to Rec.709 exactly as the reference is (Kurucz 5 nm solar spectrum,
CIE 1931 2 deg, 5 nm rectangle rule, libradtran_ref.to_rgb). Then:

- rgb_only: 3-wavelength engine vs spectral engine (what three channels cost by itself)
- model_spectral: spectral engine vs libRadtran (what remains with no RGB error)
- model_rgb3: 3-wavelength engine vs libRadtran (the shipping configuration, CPU path)

This is the measurement Bruneton's spectral-vs-3-wavelength comparison was meant to give,
done with the engine's own model rather than Bruneton 2017's code (same method: precompute
at N wavelengths, integrate against the CIE functions).
"""
import json
import sys
from pathlib import Path

import numpy as np

import compare as C
import libradtran_ref as R


def stats(eng, ref, vza, raz, e):
    a = C.dome_stats(eng, ref, vza, raz, e)
    return {k: round(v, 4) if isinstance(v, float) else v for k, v in a.items()}


def main():
    d = json.loads(Path(sys.argv[1]).read_text())
    ref = json.loads((C.REF / "sky_dome_slc.json").read_text())
    meta = ref["meta"]
    vza, raz = np.array(meta["vza_deg"]), np.array(meta["raz_deg"])
    solar = np.array(meta["solar_toa_spectral"])  # mW m-2 nm-1
    sun_rgb = np.array(meta["solar_toa_rgb_w_m2"])
    assert np.allclose(d["wavelengths_nm"], R.WL)
    out = {"per_elevation": {}}
    agg = {k: [] for k in ("rgb_only", "model_spectral", "model_rgb3")}
    tw = {k: [] for k in ("rgb_only", "model_spectral", "model_rgb3")}
    for k, e in enumerate(d["elevations_deg"]):
        spec = np.array(d["spectral"][k]) * solar  # [vza][raz][wl] mW m-2 nm-1 sr-1
        _, rgb_spec = R.to_rgb(spec)
        rgb3 = np.array(d["rgb3_per_unit_irradiance"][k]) * sun_rgb
        entry = ref["dome"][f"{e:g}"]
        src = "disort" if (e >= 5 and "disort" in entry) else "mystic"
        r = np.array(entry[src]["rgb"], dtype=float)
        row = {"reference": src,
               "rgb_only": stats(rgb3, rgb_spec, vza, raz, e),
               "model_spectral": stats(rgb_spec, r, vza, raz, e),
               "model_rgb3": stats(rgb3, r, vza, raz, e)}
        out["per_elevation"][f"{e:g}"] = row
        bucket = agg if e >= 5 else tw
        for key in bucket:
            bucket[key].append(row[key])
    for name, b in (("sky_sun_ge_5", agg), ("twilight_-4_2", tw)):
        out[name] = {key: {"lum_rel_rmse": round(float(np.sqrt(np.mean([s["lum_rel_rmse"] ** 2 for s in v]))), 4),
                           "duv_mean": round(float(np.mean([s["duv_mean"] for s in v])), 4)} for key, v in b.items()}
    print(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
