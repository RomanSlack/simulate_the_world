#!/usr/bin/env python3
"""Truncate the ELP/MPP02 lunar theory into a Rust table for stw-celestial.

Source theory: Chapront J., Francou G. (2003), "The lunar theory ELP revisited.
Introduction of new planetary perturbations", A&A 404, 735. Constants fitted to
lunar laser ranging (the theory's "LLR" set, icor = 0). The original files
(ELP_MAIN.S1-3, ELP_PERT.S1-3, ftp://cyrano-se.obspm.fr/pub/2_lunar_solutions/
2_elpmpp02/) were unreachable on 2026-12-11 (no route to host), so the input is
the pre-processed coefficient export of the MIT-licensed port
github.com/twjang/simple-elpmpp02-rs (src/bins/*.bin, LLR constants applied),
saved under $STW_DATA/raw/celestial/elpmpp02_twjang/ with sha256 below. The
full series reproduces JPL Horizons (DE441) to 0.105 arcsec over 1950-2050
(tools/moon_paths_check.py), which checks the export end to end.

Each export term is (A, f0, f1, f2, f3, f4): A sin(f0 + f1 T + ... + f4 T^4)
times T^it, T in Julian centuries TDB from J2000. A is in arcsec for the
longitude V and latitude U, km for the distance r (cosine terms were turned
into sines with a +pi/2 phase by the export). V is measured on the mean
ecliptic of date from the departure point; W1 (the Moon's mean longitude
polynomial) is added to V. Laskar's P, Q then rotate to the J2000 ecliptic.

Truncation: a term is kept when A * T_MAX^it >= EPS_ANGLE (arcsec, V and U) or
EPS_DIST (km, r). The script sweeps the thresholds, measures each against the
full 35,901-term series at random instants, and writes src/elpmpp02_moon.rs for
the chosen pair.

Run: python3 -I layers/celestial/tools/gen_elpmpp02.py [--sweep]
"""

import hashlib
import json
import math
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.join(os.environ.get("STW_DATA", "/data/stw"), "raw", "celestial", "elpmpp02_twjang")
OUT = os.path.join(HERE, "..", "src", "elpmpp02_moon.rs")

# Chosen truncation (see the sweep in layers/celestial/experiments.jsonl).
EPS_ANGLE = float(os.environ.get("ELP_EPS_ANGLE", "0.02"))  # arcsec
EPS_DIST = float(os.environ.get("ELP_EPS_DIST", "0.02"))  # km
T_MAX = 1.0  # centuries: thresholds sized for 1900 to 2100

AS = math.pi / 648000.0
A405, AELP = 384747.9613701725, 384747.980674318
# W1 polynomial (rad, rad/cy^k), LLR constants; equals the export's CONST_W[0..5].
W1 = [3.81034392032190893929e+00, 8.39968473020743294910e+03, -3.31919929752746043178e-05,
      3.20170955004737532337e-08, -1.53637455543611967059e-10]
P = [1.01803910000000003586e-05, 4.70204390000000004823e-07, -5.41736700000000015858e-10,
     -2.50794800000000008912e-12, 4.63485999999999974455e-15]
Q = [-1.13469001999999999472e-04, 1.23726739999999989995e-07, 1.26541700000000003609e-09,
     -1.37180800000000004512e-12, -3.20334000000000010177e-15]

SHA256 = {
    "coeff_main_0.bin": None, "coeff_main_1.bin": None, "coeff_main_2.bin": None,
    "coeff_perturb_0_0.bin": None, "coeff_perturb_0_1.bin": None, "coeff_perturb_0_2.bin": None,
    "coeff_perturb_0_3.bin": None, "coeff_perturb_1_0.bin": None, "coeff_perturb_1_1.bin": None,
    "coeff_perturb_1_2.bin": None, "coeff_perturb_2_0.bin": None, "coeff_perturb_2_1.bin": None,
    "coeff_perturb_2_2.bin": None, "coeff_perturb_2_3.bin": None,
}
MANIFEST = os.path.join(HERE, "elpmpp02_manifest.json")


def load():
    """{(iv, it): array (n, 6)}; iv 0 = V, 1 = U, 2 = r; it = power of T."""
    want = json.load(open(MANIFEST))["files"] if os.path.exists(MANIFEST) else {}
    series = {}
    for name in SHA256:
        path = os.path.join(SRC, name)
        data = open(path, "rb").read()
        digest = hashlib.sha256(data).hexdigest()
        if name in want and want[name]["sha256"] != digest:
            sys.exit(f"{name}: sha256 {digest} != manifest {want[name]['sha256']}")
        SHA256[name] = digest
        a = np.frombuffer(data, dtype="<f8").reshape(-1, 6)
        parts = name[:-4].split("_")
        iv = int(parts[2])
        it = int(parts[3]) if parts[1] == "perturb" else 0
        series[(iv, it)] = np.concatenate([series[(iv, it)], a]) if (iv, it) in series else a
    return series


def evaluate(series, t, mask=None):
    """V, U (rad) and r (km) at times t (centuries), optionally per-term masks."""
    tp = np.stack([t ** k for k in range(5)])
    out = [np.zeros_like(t) for _ in range(3)]
    for key, a in series.items():
        iv, it = key
        if mask is not None:
            a = a[mask[key]]
        if len(a) == 0:
            continue
        for lo in range(0, len(a), 4000):  # bounded memory
            b = a[lo:lo + 4000]
            out[iv] += (b[:, :1] * np.sin(b[:, 1:6] @ tp)).sum(0) * t ** it
    v = out[0] * AS + np.polyval(W1[::-1], t)
    return v, out[1] * AS, out[2] * A405 / AELP


def keep_mask(series, eps_angle, eps_dist):
    return {k: np.abs(a[:, 0]) * T_MAX ** k[1] >= (eps_dist if k[0] == 2 else eps_angle)
            for k, a in series.items()}


def errors(series, mask, t):
    v0, u0, r0 = evaluate(series, t)
    v1, u1, r1 = evaluate(series, t, mask)
    # angle between the two directions (small-angle form is exact enough here)
    da = np.hypot((v1 - v0) * np.cos(u0), u1 - u0) / AS
    dr = np.abs(r1 - r0)
    return da, dr


def sweep(series):
    rng = np.random.default_rng(20261211)
    spans = {"1900-2100": rng.uniform(-1.0, 1.0, 3000), "1000-3000": rng.uniform(-10.0, 10.0, 3000)}
    results = []
    for eps_a, eps_d in [(1.0, 1.0), (0.3, 0.3), (0.1, 0.1), (0.05, 0.05), (0.03, 0.03),
                         (0.02, 0.02), (0.01, 0.01), (0.005, 0.005)]:
        mask = keep_mask(series, eps_a, eps_d)
        n = {f"{k[0]}{k[1]}": int(m.sum()) for k, m in mask.items()}
        row = {"eps_angle_arcsec": eps_a, "eps_dist_km": eps_d, "terms": int(sum(m.sum() for m in mask.values())),
               "terms_by_series": n}
        for name, t in spans.items():
            da, dr = errors(series, mask, t)
            row[name] = {"angle_max_arcsec": round(float(da.max()), 4),
                         "angle_rms_arcsec": round(float(np.sqrt((da ** 2).mean())), 4),
                         "dist_max_km": round(float(dr.max()), 4)}
        print(json.dumps(row), flush=True)
        results.append(row)
    return results


def fmt(x):
    s = repr(float(x))
    return s if ("e" in s or "." in s) else s + ".0"


def write_rust(series, mask):
    names = {0: "LON", 1: "LAT", 2: "DIST"}
    lines = [
        "// Generated by layers/celestial/tools/gen_elpmpp02.py. Do not edit.",
        "//! ELP/MPP02 (Chapront and Francou 2003, LLR constants), truncated:",
        f"//! terms with A * |T|^it >= {EPS_ANGLE} arcsec (longitude, latitude) or",
        f"//! {EPS_DIST} km (distance) at |T| = {T_MAX} century. Each term is",
        "//! [A, f0, f1, f2, f3, f4]: A sin(f0 + f1 T + f2 T^2 + f3 T^3 + f4 T^4),",
        "//! T in Julian centuries TDB from J2000; A in arcsec or km.",
        "",
        "pub(crate) type Term = [f64; 6];",
        "",
    ]
    total = 0
    for iv in range(3):
        for it in range(4):
            key = (iv, it)
            if key not in series:
                continue
            a = series[key][mask[key]]
            # largest first (summing smallest first would be marginally more
            # accurate, but every term is far above f64 rounding)
            a = a[np.argsort(-np.abs(a[:, 0]))]
            total += len(a)
            lines.append(f"pub(crate) static {names[iv]}_T{it}: [Term; {len(a)}] = [")
            for row in a:
                lines.append("    [" + ", ".join(fmt(x) for x in row) + "],")
            lines.append("];")
            if it == 0:
                # Terms used for the velocity (light time): |A| >= 1 arcsec or 1 km.
                n_rate = int((np.abs(a[:, 0]) >= 1.0).sum())
                lines.append(f"pub(crate) const {names[iv]}_T0_RATE_TERMS: usize = {n_rate};")
            lines.append("")
    with open(OUT, "w") as f:
        f.write("\n".join(lines))
    return total


def main():
    series = load()
    print("terms in full series:", sum(len(a) for a in series.values()))
    if not os.path.exists(MANIFEST):
        json.dump({"source": "github.com/twjang/simple-elpmpp02-rs src/bins (MIT), ELP/MPP02 LLR constants",
                   "theory": "Chapront and Francou 2003, A&A 404, 735",
                   "path": "$STW_DATA/raw/celestial/elpmpp02_twjang/",
                   "files": {k: {"sha256": v} for k, v in SHA256.items()}}, open(MANIFEST, "w"), indent=1)
    if "--sweep" in sys.argv:
        sweep(series)
        return
    mask = keep_mask(series, EPS_ANGLE, EPS_DIST)
    rng = np.random.default_rng(20261211)
    for name, span in (("1900-2100", 1.0), ("1000-3000", 10.0)):
        da, dr = errors(series, mask, rng.uniform(-span, span, 3000))
        print(f"{name}: truncation angle max {da.max():.4f} arcsec rms {np.sqrt((da**2).mean()):.4f}, "
              f"distance max {dr.max():.4f} km")
    n = write_rust(series, mask)
    print(f"wrote {OUT}: {n} terms")


if __name__ == "__main__":
    main()
