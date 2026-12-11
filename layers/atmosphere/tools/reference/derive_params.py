#!/usr/bin/env python3
"""Derive the engine's 3-wavelength AtmosphereParams from the libRadtran reference atmosphere.

Reads uvspec's verbose per-layer optical properties at 680, 550 and 440 nm (the engine's
representative wavelengths) for the valley-floor atmosphere written by
`libradtran_ref.py prep`, and fits the engine's analytic profiles to them:

- Rayleigh: exponential. Scale height and coefficient chosen so both the ground value and
  the column above the ground match (two numbers, two unknowns).
- Aerosol: exponential above the local ground, same two-point fit at 550 nm; per-channel
  extinction from the column optical depth; single-scattering albedo from the column;
  asymmetry parameter g from the column (scattering-weighted), used with Henyey-Greenstein.
- Ozone (plus the small NO2 absorption, which uvspec reports in the same column): tent
  profile from 10 to 40 km above sea level, peak scaled to the column absorption.

Prints JSON; layers/atmosphere/src/params.rs copies the numbers into
`AtmosphereParams::natural_present_slc()` with this script named as the source.
"""

import json
import math
import subprocess
import sys
import tempfile

import libradtran_ref as ref

import os

# Engine wavelengths (red, green, blue); override with STW_ATMO_WL="630,550,445".
WAVELENGTHS = [float(x) for x in os.environ.get("STW_ATMO_WL", "680,550,440").split(",")]
OZONE_PEAK_KM, OZONE_HALF_WIDTH_KM = 25.0, 15.0


def layer_table(wl):
    lines = [l for l in ref.common_lines(True) if not l.startswith("wavelength")]
    lines += [f"wavelength {wl} {wl}", "sza 30", "rte_solver disort", "number_of_streams 4", "verbose"]
    with tempfile.TemporaryDirectory(dir=ref.WORK) as tmp:
        r = subprocess.run([str(ref.UVSPEC)], input="\n".join(lines) + "\n", capture_output=True, text=True, cwd=tmp)
    text = r.stderr + r.stdout
    start = text.index("*** optical_properties()")
    rows = []
    seen = False
    for line in text[start:].splitlines()[1:]:
        f = [x.strip() for x in line.split("|")]
        if len(f) < 7 or not f[0].isdigit():
            if seen and line.strip().startswith("sum"):
                break
            continue
        seen = True
        z = float(f[1])
        ray = float(f[2])
        aer = f[3].split()
        mol = float(f[6])
        rows.append({"z_km": z, "ray": ray, "aer_sca": float(aer[0]), "aer_abs": float(aer[1]),
                     "aer_g": float(aer[2]), "mol_abs": mol})
    # Rows are layers ordered top-down; row k spans z[k+1]..z[k]... the table prints the
    # layer's lower boundary as z. Layer thickness from consecutive lower boundaries.
    rows.sort(key=lambda r: r["z_km"])
    for i, r in enumerate(rows):
        top = rows[i + 1]["z_km"] if i + 1 < len(rows) else r["z_km"] + 5.0
        r["dz_km"] = top - r["z_km"]
    return rows


def fit_exp(ground_coef, column):
    """Exponential beta(h) = b0 exp(-h/H) with b0 = ground_coef and integral = column."""
    return column / ground_coef


def main():
    out = {"source": "libRadtran 2.0.6 verbose optical properties, afglms cut at 1.3 km, "
                     "OPAC continental_clean ground-relative, AOD550 0.082", "wavelengths_nm": WAVELENGTHS}
    tabs = {wl: layer_table(wl) for wl in WAVELENGTHS}
    ray_col, ray_g, aer_col, aer_sca, aer_g, aer_ground, o3_col = [], [], [], [], [], [], []
    for wl in WAVELENGTHS:
        t = tabs[wl]
        g0 = t[0]  # lowest layer, 1.3 to 2.0 km
        ray_col.append(sum(r["ray"] for r in t))
        aer_col.append(sum(r["aer_sca"] + r["aer_abs"] for r in t))
        aer_sca.append(sum(r["aer_sca"] for r in t))
        aer_g.append(sum(r["aer_sca"] * r["aer_g"] for r in t) / max(aer_sca[-1], 1e-30))
        o3_col.append(sum(r["mol_abs"] for r in t))
        # Ground coefficients (per km) from the lowest layer; correct the layer mean to its
        # bottom with the local exponential slope from the next layer.
        g1 = t[1]
        for key, dst in (("ray", ray_g), ("aer", aer_ground)):
            v0 = g0["ray"] if key == "ray" else g0["aer_sca"] + g0["aer_abs"]
            v1 = g1["ray"] if key == "ray" else g1["aer_sca"] + g1["aer_abs"]
            b0, b1 = v0 / g0["dz_km"], v1 / g1["dz_km"]
            zc0, zc1 = g0["z_km"] + g0["dz_km"] / 2, g1["z_km"] + g1["dz_km"] / 2
            slope = math.log(b1 / b0) / (zc1 - zc0) if b1 > 0 and b0 > 0 else 0.0
            dst.append(b0 * math.exp(-slope * g0["dz_km"] / 2))
    # Scale heights are fitted at 550 nm (the green channel), also for spectral runs.
    i550 = min(range(len(WAVELENGTHS)), key=lambda i: abs(WAVELENGTHS[i] - 550.0))
    h_ray = fit_exp(ray_g[i550], ray_col[i550])
    h_aer = fit_exp(aer_ground[i550], aer_col[i550])
    site = ref.SITE_ALT_KM
    out["rayleigh_scale_height_m"] = h_ray * 1e3
    # Sea-level coefficient so that beta(site) and the column above the site both match.
    out["rayleigh_scattering_sea_level_per_m"] = [c / h_ray * math.exp(site / h_ray) * 1e-3 for c in ray_col]
    out["mie_scale_height_m"] = h_aer * 1e3
    out["mie_extinction_ground_per_m"] = [c / h_aer * 1e-3 for c in aer_col]
    out["mie_scattering_ground_per_m"] = [s / h_aer * 1e-3 for s in aer_sca]
    out["mie_g"] = aer_g
    out["ozone_absorption_peak_per_m"] = [c / OZONE_HALF_WIDTH_KM * 1e-3 for c in o3_col]
    out["ozone_peak_altitude_m"] = OZONE_PEAK_KM * 1e3
    out["ozone_half_width_m"] = OZONE_HALF_WIDTH_KM * 1e3
    out["columns_above_ground"] = {"rayleigh_tau": ray_col, "aerosol_tau": aer_col, "aerosol_scattering_tau": aer_sca,
                                   "molecular_absorption_tau": o3_col}
    out["ground_coefficients_per_km"] = {"rayleigh": ray_g, "aerosol_extinction": aer_ground}
    json.dump(out, sys.stdout, indent=1)
    print()


if __name__ == "__main__":
    main()
