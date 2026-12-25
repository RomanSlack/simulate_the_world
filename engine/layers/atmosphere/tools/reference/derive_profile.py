#!/usr/bin/env python3
"""Layered (tabulated) density profiles of the Natural Present sky (atmosphere-0006).

The engine's single exponentials miss the reference atmosphere where it matters for the
limb and twilight: the exponential Rayleigh fit is 1.6x too dense at 30 km and 2.4x at
50 km (the limb from orbit 2 to 2.5x too bright above 36 km), and the 2.84 km aerosol
exponential has none of OPAC's free-tropospheric and stratospheric aerosol (8x the
exponential at 20 km), which lights the twilight glow (experiments.jsonl, atmosphere-0009).

This script tabulates the reference's own vertical structure on a 1 km grid, 0 to 100 km:

- Rayleigh: relative air number density of afglms (what uvspec's Rayleigh scales with),
  log-linear between the afglms levels, 1 at sea level. Altitude above sea level.
- Ozone (+ NO2, uvspec reports them as one molecular absorption): relative O3 number
  density of afglms, linear between levels, peak 1. Altitude above sea level.
- Aerosol: extinction at 550 nm per km from uvspec's verbose layer optical properties of
  the sea-level atmosphere (OPAC continental clean, AOD 0.082, placed above the model
  surface), 1 at the ground. Height above the local ground. Layer means are put on the
  1 km nodes as the geometric mean of the two layers meeting there.

Per-channel coefficients at density 1 keep libRadtran's columns exactly: coefficient =
column above sea level / the engine's own integral of the table (log-linear cells, linear
for ozone), so the analytic fit's two-number trade-off (ground value vs column) is gone.
Molecular absorption is matched above the valley floor instead (see below).

Writes `src/profile_table.rs` with --rust; prints JSON (coefficients, columns, a check of
the site columns above 1.3 km). Needs libRadtran (`libradtran_ref.py prep` inputs). CPU,
a few seconds.
"""

import json
import math
import subprocess
import sys
import tempfile

import numpy as np

import libradtran_ref as ref

WAVELENGTHS = [620.0, 560.0, 460.0, 440.0]
TOP_KM = 100
N = TOP_KM + 1
LN_FLOOR = -30.0  # ln of "no aerosol" (above OPAC's 35 km top)


def layers(wl, site):
    lines = [l for l in ref.common_lines(site) if not l.startswith("wavelength")]
    lines += [f"wavelength {wl} {wl}", "sza 30", "rte_solver disort", "number_of_streams 4", "verbose"]
    with tempfile.TemporaryDirectory(dir=ref.WORK) as tmp:
        r = subprocess.run([str(ref.UVSPEC)], input="\n".join(lines) + "\n", capture_output=True, text=True, cwd=tmp)
    text = r.stderr + r.stdout
    start = text.index("*** optical_properties()")
    rows, seen = [], False
    for line in text[start:].splitlines()[1:]:
        f = [x.strip() for x in line.split("|")]
        if len(f) < 7 or not f[0].isdigit():
            if seen and line.strip().startswith("sum"):
                break
            continue
        seen = True
        aer = f[3].split()
        rows.append({"z": float(f[1]), "ray": float(f[2]), "aer_sca": float(aer[0]), "aer_ext": float(aer[0]) + float(aer[1]),
                     "mol_abs": float(f[6])})
    rows.sort(key=lambda r: r["z"])
    for i, r in enumerate(rows):
        r["dz"] = (rows[i + 1]["z"] if i + 1 < len(rows) else r["z"] + 5.0) - r["z"]
    return rows


def afglms():
    a = np.loadtxt(ref.LRT / "data/atmmod/afglms.dat")[::-1]  # ascending z
    return a[:, 0], a[:, 3], a[:, 4]


def table():
    z, air, o3 = afglms()
    k = np.arange(N, dtype=float)
    ray = np.exp(np.interp(k, z, np.log(air)) - math.log(air[0]))
    oz = np.interp(k, z, o3)
    oz = oz / oz.max()
    sea = layers(550.0, False)
    beta = np.array([r["aer_ext"] / r["dz"] for r in sea])
    zb = np.array([r["z"] for r in sea])
    zt = zb + np.array([r["dz"] for r in sea])
    ln_aer = np.full(N, LN_FLOOR)
    for i in range(N):
        below = [b for b, lo, hi in zip(beta, zb, zt) if lo < k[i] <= hi + 1e-9]
        above = [b for b, lo, hi in zip(beta, zb, zt) if lo - 1e-9 <= k[i] < hi]
        vals = [v for v in below[:1] + above[:1] if v > 0]
        if vals:
            ln_aer[i] = float(np.mean(np.log(vals)))
    ln_aer = ln_aer - ln_aer[0]
    return np.log(ray), ln_aer, oz


def integral(ln_d, lo, hi, linear=False):
    """The engine's integral of a 1 km node table over [lo, hi] km (log-linear cells)."""
    s = 0.0
    xs = np.linspace(lo, hi, 20001)
    v = np.interp(xs, np.arange(N), ln_d)
    v = v if linear else np.exp(v)
    s = np.trapezoid(v, xs)
    return float(s)


def main():
    ln_ray, ln_aer, oz = table()
    sea = {wl: layers(wl, False) for wl in WAVELENGTHS}
    site = {wl: layers(wl, True) for wl in WAVELENGTHS}
    col = lambda rows, key: sum(r[key] for r in rows)
    i_ray, i_aer, i_oz = integral(ln_ray, 0, TOP_KM), integral(ln_aer, 0, TOP_KM), integral(oz, 0, TOP_KM, True)
    out = {"source": "libRadtran 2.0.6, afglms, OPAC continental clean AOD550 0.082 (derive_profile.py)",
           "wavelengths_nm": WAVELENGTHS,
           "rayleigh_scattering_per_m": [col(sea[w], "ray") / i_ray * 1e-3 for w in WAVELENGTHS],
           "mie_extinction_per_m": [col(sea[w], "aer_ext") / i_aer * 1e-3 for w in WAVELENGTHS],
           "mie_scattering_per_m": [col(sea[w], "aer_sca") / i_aer * 1e-3 for w in WAVELENGTHS],
           # Molecular absorption from the site column: at 630 nm part of it (not ozone) sits in
           # the lowest 1.3 km, so the ozone shape cannot keep both the sea-level and the site
           # column; the valley sky is the primary scene (sea level is then 5.4% low in red,
           # an optical depth of 0.002).
           "ozone_absorption_per_m": [col(site[w], "mol_abs") / integral(oz, 1.3, TOP_KM, True) * 1e-3 for w in WAVELENGTHS],
           "columns_sea_level": {k: [col(sea[w], k) for w in WAVELENGTHS] for k in ("ray", "aer_ext", "aer_sca", "mol_abs")}}
    # Site check: the same table and coefficients above the valley floor (Rayleigh and ozone
    # from 1.3 km above sea level, aerosol from the local ground) against uvspec's site run.
    s_ray = integral(ln_ray, 1.3, TOP_KM)
    s_aer = integral(ln_aer, 0, TOP_KM - 1.3)
    s_oz = integral(oz, 1.3, TOP_KM, True)
    out["site_column_ratio_engine_over_uvspec"] = {
        "ray": [out["rayleigh_scattering_per_m"][i] * 1e3 * s_ray / col(site[w], "ray") for i, w in enumerate(WAVELENGTHS)],
        "aer_ext": [out["mie_extinction_per_m"][i] * 1e3 * s_aer / col(site[w], "aer_ext") for i, w in enumerate(WAVELENGTHS)],
        "mol_abs": [out["ozone_absorption_per_m"][i] * 1e3 * s_oz / col(site[w], "mol_abs") for i, w in enumerate(WAVELENGTHS)],
    }
    out["relative_density_at_km"] = {str(h): [float(np.exp(ln_ray[h])), float(np.exp(ln_aer[h])), float(oz[h])] for h in (0, 2, 5, 10, 20, 30, 50, 80)}
    if "--rust" in sys.argv:
        path = sys.argv[sys.argv.index("--rust") + 1]
        rows = "\n".join(f"        [{ln_ray[i]:.6e}, {ln_aer[i]:.6e}, {oz[i]:.6e}]," for i in range(N))
        src = f"""//! Generated by `layers/atmosphere/tools/reference/derive_profile.py --rust`; do not edit.
//! Layered density profile of the Natural Present sky (atmosphere-0006): libRadtran 2.0.6
//! afglms air and ozone number densities and OPAC continental clean aerosol extinction
//! (AOD 0.082 at 550 nm, placed above the local ground), on a 1 km grid from 0 to 100 km.
//! Per node: ln(Rayleigh density, 1 at sea level), ln(aerosol density, 1 at the ground),
//! ozone density (peak 1). Rayleigh and ozone by altitude above sea level, aerosol by
//! height above the local ground.

use crate::params::DensityProfile;

pub static AFGLMS_OPAC_CONTINENTAL_CLEAN: DensityProfile = DensityProfile {{
    source: "afglms + OPAC continental clean, libRadtran 2.0.6 (derive_profile.py)",
    nodes: [
{rows}
    ],
}};
"""
        with open(path, "w") as f:
            f.write(src)
    json.dump(out, sys.stdout, indent=1)
    print()


if __name__ == "__main__":
    main()
