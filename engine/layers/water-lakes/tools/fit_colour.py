"""Fit each lake's IOP set to its measured June colour (water-lakes-0009).

Free parameters: mineral load c_min (g/m^3) and CDOM a_g(440) (1/m); chlorophyll stays at the
set's measured value. Least squares in log OLI-band Rrs (B2, B3, B4), Nelder-Mead.

- gsl_open: Landsat 8/9 C2 L2 June scenes at natural salinity (13 to 17 wt%,
  bench/refs/public/lakes/gsl_rrs_reference.json, water-lakes-0004). Train 2015 and 2021,
  held out 2022 (the bloom June, as in colour_err.py). HLS June 2020 to 2022 over Gilbert Bay
  is a cross-check only: those years were above the natural salinity range.
- utah_lake_turbid_today: HLS v2.0 June 2020 to 2022 (lake_hls.py), held out 2023.

Prints the fitted values and per-band errors; they are copied into iop_sets.json by hand
(value, prior, source).

Usage: python -I fit_colour.py
"""
import json
import os
import sys

import numpy as np
from scipy.optimize import minimize

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import lake_iops as L  # noqa: E402
import lake_hls  # noqa: E402

REF = os.path.join(L.REPO, "bench", "refs", "public", "lakes", "gsl_rrs_reference.json")
B = ("B2", "B3", "B4")


def gsl_targets():
    r = json.load(open(REF))
    june = [s for s in r["per_scene"] if s["month"] == 6]
    tr = [s for s in june if s["year"] != 2022]
    ho = [s for s in june if s["year"] == 2022]
    med = lambda ss: np.array([np.median([s[f"rrs_{b}"] for s in ss]) for b in B])  # noqa: E731
    return med(tr), med(ho), len(tr), len(ho)


def utah_targets():
    rows = [json.loads(x) for x in open(lake_hls.OUT)]
    rows = [r for r in rows if r["box"] == "utah_lake" and "rho_bgr" in r]
    tr = np.array([r["rho_bgr"] for r in rows if r["date"][:4] != "2023"]) / np.pi
    ho = np.array([r["rho_bgr"] for r in rows if r["date"][:4] == "2023"]) / np.pi
    return np.median(tr, axis=0), np.median(ho, axis=0), len(tr), len(ho)


def fit(entry, target, free_anap=False):
    def pars(x):
        o = {"c_min": float(np.exp(x[0])), "a_g440": float(np.exp(x[1]))}
        if free_anap:
            o["a_nap443_per_g"] = float(np.exp(x[2]))
        return o

    def model(x):
        br = L.band_rrs(L.params(entry, **pars(x)))
        return np.array([br[b] for b in B])

    x0 = [max(entry["c_min"]["value"], 0.1), max(entry["a_g440"]["value"], 0.01)] + ([L.A_NAP_443] if free_anap else [])
    x0 = np.log(x0)
    res = minimize(lambda x: float(np.sum((np.log(model(x)) - np.log(target)) ** 2)), x0, method="Nelder-Mead",
                   options={"xatol": 1e-4, "fatol": 1e-10, "maxiter": 2000})
    return pars(res.x), model(res.x), model(x0)


def main():
    sets = L.load_sets()
    out = {}
    for name, (tr, ho, ntr, nho), src, free in (
        ("gsl_open", gsl_targets(), "Landsat C2 L2 June at natural salinity, train 2015+2021, held out 2022", False),
        ("utah_lake_turbid_today", utah_targets(), "HLS v2.0 June 2020-2022 over 40.17-40.27 N 111.86-111.76 W, held out 2023", True),
    ):
        f, m, m0 = fit(sets[name], tr, free)
        err = lambda ref, mod: [round(float(abs(a - b) / b), 3) for a, b in zip(mod, ref)]  # noqa: E731
        out[name] = {**{k: round(v, 5) for k, v in f.items()}, "train_scenes": ntr, "held_out_scenes": nho,
                     "target_train": [round(float(x), 5) for x in tr], "target_held_out": [round(float(x), 5) for x in ho],
                     "model": [round(float(x), 5) for x in m], "prior_model": [round(float(x), 5) for x in m0],
                     "err_train": err(tr, m), "err_held_out": err(ho, m), "prior_err_held_out": err(ho, m0),
                     "secchi_m": round(L.secchi_m(L.params(sets[name], **f)), 2), "source": src}
    print(json.dumps(out, indent=1))
    # Values are copied into iop_sets.json by hand with their provenance (as colour_err.py calibrate).


if __name__ == "__main__":
    main()
