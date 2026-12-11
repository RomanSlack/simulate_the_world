"""`lakes.colour_err`: Great Salt Lake nadir Rrs from the IOP set vs the Landsat reference.

  colour_err.py score [--set gsl_open] [--variant engine|prior]
      Engine metric. The IOP set (layers/water-lakes/iop_sets.json) at its June
      chlorophyll, nadir, OLI-band Rrs, vs the June reference
      (bench/refs/public/lakes/gsl_rrs_reference.json): relative error per band
      |model - ref| / ref against (a) all June scenes, (b) held-out even-year June scenes.
      Target <= 25% per band. Also a per-scene diagnostic over all months: the same set
      with each scene's measured surface chlorophyll, median absolute percent difference.
      `--variant prior` replaces the set's CDOM and minerals by the Case-1 prior
      (Morel and Gentili 2009 CDOM from chlorophyll, no minerals).
  colour_err.py calibrate
      Fit a_g440 and c_min of gsl_open on odd-year scenes (all months, each with its own
      measured chlorophyll, least squares in log Rrs over bands 2 to 4); report the
      held-out even-year scenes. Prints the fitted values; they are copied into
      iop_sets.json by hand with their provenance.

Chlorophyll per scene: USGS surface (<= 1 m) chlorophyll a (corrected for pheophytin) on
the matched salinity date; else the median of all 2013 to 2024 surface samples in that
calendar month (gsl_ref.py chl table).
"""

import argparse
import csv
import json
import os
import statistics as st
import sys
from datetime import date

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import lake_iops as L  # noqa: E402

REPO = L.REPO
PUB = os.path.join(REPO, "bench", "refs", "public", "lakes")
BANDS = ("B2", "B3", "B4")
TARGET = 0.25


def reference():
    return json.load(open(os.path.join(PUB, "gsl_rrs_reference.json")))


def month_chl():
    """Per-date and per-month medians of USGS surface chlorophyll a, Gilbert Bay, 2013 to 2024."""
    import gsl_ref
    by_m, by_d = {}, {}
    path = os.path.join(gsl_ref.RAW, "gsl_chl_2013_2024.csv")
    for d, _, v, _ in gsl_ref.surface_rows(path):
        by_m.setdefault(int(d[5:7]), []).append(v)
        by_d.setdefault(d, []).append(v)
    return {"month": {m: float(np.median(v)) for m, v in by_m.items()},
            "date": {date.fromisoformat(d): float(np.median(v)) for d, v in by_d.items()}}


def scene_chl(e, mchl):
    """Nearest surface chlorophyll sample within 10 days of the scene; else the calendar-month
    median; else the nearest month that has samples."""
    d0 = date.fromisoformat(e["date"])
    near = min(mchl["date"], key=lambda d: abs((d - d0).days))
    if abs((near - d0).days) <= 10:
        return mchl["date"][near], "measured"
    months = mchl["month"]
    m = min(months, key=lambda k: min(abs(k - e["month"]), 12 - abs(k - e["month"])))
    return months[m], "month_median" if m == e["month"] else f"month_{m:02d}_median"


def june_chl(sets):
    return sets["gsl_open"]["chl"]["value"]


def apd(m, r):
    return abs(m - r) / abs(r)


def per_scene(p_base, scenes, mchl):
    rows = []
    for e in scenes:
        c, src = scene_chl(e, mchl)
        m = L.band_rrs(dict(p_base, chl=c))
        rows.append({"date": e["date"], "chl": c, "chl_src": src,
                     **{b: (m[b], e[f"rrs_{b}"]) for b in BANDS}})
    return rows


def summarize(rows):
    return {b: float(np.median([apd(*r[b]) for r in rows])) for b in BANDS} if rows else None


def cmd_score(a):
    sets = L.load_sets()
    s = sets[a.set]
    p = L.params(s)
    if a.variant == "prior":
        p.update(a_g440=0.065 * p["chl"] ** 0.63 * np.exp(-0.018 * 40.0), c_min=0.0, bbp_chl555=0.0)
    ref = reference()
    m = L.band_rrs(p)
    out = {"set": a.set, "variant": a.variant, "params": p, "model_band_rrs": m,
           "model_secchi_m": L.secchi_m(p, ref["groups"]["june"]["sun_zenith_deg_median"])}
    jun = [e for e in ref["per_scene"] if e["month"] == 6]
    for name, sel in (("june_all", jun), ("june_even_years_heldout", [e for e in jun if e["year"] % 2 == 0])):
        if not sel:
            continue
        r = {b: float(np.median([e[f"rrs_{b}"] for e in sel])) for b in BANDS}
        err = {b: (m[b] - r[b]) / r[b] for b in BANDS}
        out[name] = {"n_scenes": len(sel), "ref": r, "signed_rel_err": err,
                     "pass": all(abs(v) <= TARGET for v in err.values())}
    mchl = month_chl()
    rows = per_scene(p, ref["per_scene"], mchl)
    out["per_scene_all_months_median_apd"] = summarize(rows)
    out["per_scene_even_years_median_apd"] = summarize([r for r, e in zip(rows, ref["per_scene"]) if e["year"] % 2 == 0])
    out["per_scene_june_median_apd"] = summarize([r for r, e in zip(rows, ref["per_scene"]) if e["month"] == 6])
    print(json.dumps(out, indent=1))
    if a.json:
        json.dump(out, open(a.json, "w"), indent=1)


def cmd_calibrate(a):
    from scipy.optimize import minimize
    sets = L.load_sets()
    p0 = L.params(sets["gsl_open"])
    if a.nap_a443 is not None:
        p0["a_nap443_per_g"] = a.nap_a443
    ref = reference()
    mchl = month_chl()
    train = [e for e in ref["per_scene"] if e["year"] % 2 == 1]
    test = [e for e in ref["per_scene"] if e["year"] % 2 == 0]
    chl_t = [scene_chl(e, mchl)[0] for e in train]
    names = ["a_g440", "c_min"] + (["bbp_chl555"] if a.fit_bbp_chl else [])

    def unpack(x):
        return dict(p0, chl=None, **{k: float(v) for k, v in zip(names, np.exp(x))})

    def loss(x):
        q = unpack(x)
        s = 0.0
        for e, c in zip(train, chl_t):
            m = L.band_rrs(dict(q, chl=c))
            for b in BANDS:
                s += np.log(max(m[b], 1e-6) / max(e[f"rrs_{b}"], 1e-6)) ** 2
        return s

    starts = [[ag, cm] + ([k] if a.fit_bbp_chl else []) for ag in (0.05, 0.5, 2.0) for cm in (0.5, 5.0, 30.0)
              for k in ((1e-4, 1e-3) if a.fit_bbp_chl else (None,))]
    best = min((minimize(loss, np.log(s0), method="Nelder-Mead", options={"xatol": 1e-4, "fatol": 1e-8, "maxiter": 2000})
                for s0 in starts), key=lambda r: r.fun)
    p = unpack(best.x)
    p.pop("chl")
    meas = [e for e in test if scene_chl(e, mchl)[1] == "measured"]
    out = {"fitted": {k: p[k] for k in names}, "n_train": len(train), "n_test": len(test),
           "train_years": sorted({e["year"] for e in train}), "test_years": sorted({e["year"] for e in test}),
           "train_median_apd": summarize(per_scene(p, train, mchl)),
           "test_median_apd": summarize(per_scene(p, test, mchl)),
           "n_test_measured_chl": len(meas),
           "test_measured_chl_median_apd": summarize(per_scene(p, meas, mchl)),
           "rms_log_train": float(np.sqrt(best.fun / (3 * len(train))))}
    print(json.dumps(out, indent=1))
    if a.json:
        json.dump(out, open(a.json, "w"), indent=1)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["score", "calibrate"])
    ap.add_argument("--set", default="gsl_open")
    ap.add_argument("--variant", default="engine", choices=["engine", "prior"])
    ap.add_argument("--json", default="")
    ap.add_argument("--fit-bbp-chl", action="store_true", help="also fit chlorophyll-linked backscatter bbp_chl555 (m^2/mg)")
    ap.add_argument("--nap-a443", type=float, default=None, help="override mineral a*(443), m^2/g (0 = non-absorbing carbonate)")
    a = ap.parse_args()
    {"score": cmd_score, "calibrate": cmd_calibrate}[a.cmd](a)


if __name__ == "__main__":
    main()
