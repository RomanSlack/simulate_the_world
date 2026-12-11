#!/usr/bin/env python3
"""Score `ocean.toa_radiance_err` (task ocean-0006): candidate TOA radiance over the sea vs
the OSOAA reference `bench/refs/public/ocean/osoaa_toa.json`.

    score_toa.py CANDIDATE.json [--variant NAME] [--out RESULT.json]

Candidate format: {"axes": {...same keys as the reference, any subset of wl_nm...},
"includes_ozone": bool, "I_toa": I[wl][sza][wind][chl][vza][raz]} or, instead of
"I_toa", "variants": {name: I[...]} (every variant is scored unless --variant is given).
Unit: I = pi L / E0, as in the reference. `layers/ocean/src/bin/ocean-toa.rs` writes one.

Classification of each (wavelength, geometry) sample by the share of the TOA signal that is
direct sun glint, f_g = I_glint T_dir / I_ref, with I_glint the analytic isotropic Cox-Munk
glint (the reference's own surface model) and T_dir = exp(-tau (1/mu_s + 1/mu_v)) with the
reference's Rayleigh, aerosol and ozone optical depths:
    in glint   f_g >= 0.10
    off glint  f_g <  0.01
    transition otherwise (reported, not gated)

Gate (spec targets, provisional; interpretation recorded in layers/ocean/README.md):
mean |relative error| <= 10% off glint and <= 15% in glint, over all wavelengths scored.
p95 and signed bias are reported alongside.

When the candidate includes ozone absorption (the engine does), the reference is multiplied
by the two-way ozone + NO2 transmittance exp(-tau_o3 (1/mu_s + 1/mu_v)) (OSOAA is gas-free).
"""

import argparse
import json
import math
import sys
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from osoaa_ref import cox_munk_I  # noqa: E402

REPO = HERE.parents[2]
REF = REPO / "bench/refs/public/ocean/osoaa_toa.json"
IN_GLINT, OFF_GLINT = 0.10, 0.01
TARGET_OFF, TARGET_IN = 0.10, 0.15


def load(p):
    return json.loads(Path(p).read_text())


def reference_views(ref, wls, with_ozone):
    """Reference I and glint share f_g on the candidate's wavelengths, same layout."""
    ax = ref["axes"]
    sza, wind, chl, vza, raz = (ax[k] for k in ("sza_deg", "wind_m_s", "chl_mg_m3", "vza_deg", "raz_deg"))
    pw = {r["wl_nm"]: r for r in ref["per_wavelength"]}
    toa = np.array(ref["I_toa"])
    i_ref = np.zeros((len(wls), len(sza), len(wind), len(chl), len(vza), len(raz)))
    f_g = np.zeros_like(i_ref)
    for iw, wl in enumerate(wls):
        j = ax["wl_nm"].index(wl)
        r = pw[wl]
        tau_all = r["rayleigh_tau"] + r["aerosol_tau"] + r["o3_no2_tau"]
        for i_s, s in enumerate(sza):
            for i_v, v in enumerate(vza):
                m = 1.0 / math.cos(math.radians(s)) + 1.0 / math.cos(math.radians(v))
                t_o3 = math.exp(-r["o3_no2_tau"] * m) if with_ozone else 1.0
                t_dir = math.exp(-tau_all * m)
                for i_w, w in enumerate(wind):
                    for i_r, a in enumerate(raz):
                        g = cox_munk_I(s, v, a, w) * t_dir
                        for i_c in range(len(chl)):
                            ir = toa[j, i_s, i_w, i_c, i_v, i_r] * t_o3
                            i_ref[iw, i_s, i_w, i_c, i_v, i_r] = ir
                            f_g[iw, i_s, i_w, i_c, i_v, i_r] = g / ir
    return i_ref, f_g


def stats(rel):
    a = np.abs(rel)
    if a.size == 0:
        return None
    return {"n": int(a.size), "mean_abs": float(a.mean()), "p95_abs": float(np.percentile(a, 95)),
            "max_abs": float(a.max()), "bias": float(rel.mean())}


def score(ref, cand_axes, cand_i, with_ozone):
    for k in ("sza_deg", "wind_m_s", "chl_mg_m3", "vza_deg", "raz_deg"):
        if list(map(float, cand_axes[k])) != list(map(float, ref["axes"][k])):
            raise SystemExit(f"axis {k} differs from the reference")
    wls = [float(w) for w in cand_axes["wl_nm"]]
    i_ref, f_g = reference_views(ref, wls, with_ozone)
    cand = np.array(cand_i, dtype=float)
    rel = cand / i_ref - 1.0
    classes = {"off_glint": f_g < OFF_GLINT, "transition": (f_g >= OFF_GLINT) & (f_g < IN_GLINT),
               "in_glint": f_g >= IN_GLINT}
    out = {"per_wavelength": {}, "all": {}}
    for iw, wl in enumerate(wls):
        out["per_wavelength"][f"{wl:g}"] = {c: stats(rel[iw][m[iw]]) for c, m in classes.items()}
    for c, m in classes.items():
        out["all"][c] = stats(rel[m])
    off, ing = out["all"]["off_glint"], out["all"]["in_glint"]
    out["gate"] = {"off_glint_mean_abs": off["mean_abs"], "target_off": TARGET_OFF,
                   "in_glint_mean_abs": ing["mean_abs"], "target_in": TARGET_IN,
                   "pass": bool(off["mean_abs"] <= TARGET_OFF and ing["mean_abs"] <= TARGET_IN)}
    # Worst geometries for diagnosis.
    worst = np.argsort(-np.abs(rel).ravel())[:10]
    ax = ref["axes"]
    names = [wls, ax["sza_deg"], ax["wind_m_s"], ax["chl_mg_m3"], ax["vza_deg"], ax["raz_deg"]]
    out["worst"] = []
    for k in worst:
        idx = np.unravel_index(k, rel.shape)
        out["worst"].append({"wl": names[0][idx[0]], "sza": names[1][idx[1]], "wind": names[2][idx[2]],
                             "chl": names[3][idx[3]], "vza": names[4][idx[4]], "raz": names[5][idx[5]],
                             "rel": float(rel[idx]), "f_glint": float(f_g[idx]),
                             "I_ref": float(i_ref[idx]), "I_cand": float(cand[idx])})
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("candidate")
    ap.add_argument("--variant")
    ap.add_argument("--out")
    ap.add_argument("--reference", default=str(REF))
    a = ap.parse_args()
    ref = load(a.reference)
    cand = load(a.candidate)
    with_ozone = bool(cand.get("includes_ozone", False))
    if "variants" in cand:
        items = {k: v for k, v in cand["variants"].items() if a.variant in (None, k)}
    else:
        items = {"candidate": cand["I_toa"]}
    res = {"metric": "ocean.toa_radiance_err", "reference": str(Path(a.reference).relative_to(REPO))
           if Path(a.reference).is_relative_to(REPO) else a.reference,
           "candidate": a.candidate, "includes_ozone": with_ozone,
           "classes": {"in_glint": f"f_g >= {IN_GLINT}", "off_glint": f"f_g < {OFF_GLINT}"},
           "results": {k: score(ref, cand["axes"], v, with_ozone) for k, v in items.items()}}
    for k, r in res["results"].items():
        g = r["gate"]
        print(f"{k}: off glint mean |rel| {g['off_glint_mean_abs']:.4f} (p95 {r['all']['off_glint']['p95_abs']:.4f}, "
              f"bias {r['all']['off_glint']['bias']:+.4f}); in glint {g['in_glint_mean_abs']:.4f} "
              f"(p95 {r['all']['in_glint']['p95_abs']:.4f}, bias {r['all']['in_glint']['bias']:+.4f}); "
              f"{'PASS' if g['pass'] else 'FAIL'}")
        for wl, d in r["per_wavelength"].items():
            print(f"   {wl} nm: off {d['off_glint']['mean_abs']:.4f} ({d['off_glint']['bias']:+.4f})  "
                  f"in {d['in_glint']['mean_abs'] if d['in_glint'] else float('nan'):.4f}")
    if a.out:
        Path(a.out).write_text(json.dumps(res, indent=1) + "\n")


if __name__ == "__main__":
    main()
