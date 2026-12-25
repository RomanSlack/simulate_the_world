#!/usr/bin/env python3
"""Aerosol phase function of the reference atmosphere, and an analytic fit for the engine.

The engine used one Henyey-Greenstein lobe with the column asymmetry g = 0.685
(derive_params.py). The reference (libRadtran, OPAC continental clean) has the Mie phase
functions of four species (inso, waso, soot, suso), whose mixture has a diffraction peak
a few degrees wide that one HG lobe cannot have. This script:

1. Builds the column mixture phase function at the engine wavelengths from the OPAC Mie
   tables shipped with libRadtran (`data/aerosol/OPAC/optprop/*.mie.cdf`): per level, the
   species mass densities of the site profile (`$STW_DATA/refs/atmosphere/continental_clean_site.dat`)
   times the per-mass extinction and single-scattering albedo at the level's relative
   humidity (from the afglms profile, linear interpolation in humidity as libRadtran does),
   weighted by scattering and integrated over the column (trapezoid in z).
2. Checks the mixture's asymmetry parameter against derive_params.py's column g.
3. Fits P = w HG(g1) + (1 - w) HG(g2) in log space over 0 to 180 deg (weighted by
   sin(theta), plus a dense 0 to 10 deg region), per channel and for the green channel.

4. With --rust <file>, writes the mixture as the engine's phase table (src/phase_table.rs):
   N = 256 entries at theta_i = pi (i / (N - 1))^2, rgb in 1/sr (P11 / (4 pi)).

Usage: opac_phase.py [--table out.json] [--rust src/phase_table.rs]   prints JSON with the
fit and residuals.
"""

import json
import math
import os
import sys
from pathlib import Path

import numpy as np
from scipy.io import netcdf_file
from scipy.optimize import least_squares

LRT = Path(os.environ.get("STW_LIBRADTRAN", "/data/stw/tools/libradtran/libRadtran-2.0.6"))
WORK = Path(os.environ.get("STW_DATA", "/data/stw")) / "refs/atmosphere"
SPECIES = ["inso", "waso", "soot", "suso"]
WAVELENGTHS = [float(x) for x in os.environ.get("STW_ATMO_WL", "620,560,460,440").split(",")]
SITE_KM = 1.3


def relative_humidity():
    """RH (%) vs altitude above sea level (km) from the cut afglms profile."""
    rows = np.loadtxt(WORK / "afglms_cut_1300m.dat", comments="#")
    z, t, h2o = rows[:, 0], rows[:, 2], rows[:, 6]
    e = h2o * 1e6 * 1.380649e-23 * t  # Pa
    tc = t - 273.15
    es = 611.2 * np.exp(17.62 * tc / (243.12 + tc))  # Magnus over water (WMO 2008)
    rh = np.clip(100 * e / es, 0, 99)
    o = np.argsort(z)
    return z[o], rh[o]


def load_species(name):
    f = netcdf_file(LRT / f"data/aerosol/OPAC/optprop/{name}.mie.cdf", "r", mmap=False)
    v = {k: f.variables[k][:].copy() for k in ("wavelen", "hum", "ntheta", "theta", "phase", "ext", "ssa")}
    f.close()
    return v


def species_at(sp, wl_nm, rh):
    """(extinction per mass, ssa, theta grid deg ascending, P11 normalised so that the
    integral over mu is 2) at wavelength wl_nm and humidity rh, linear in both."""
    wl = sp["wavelen"] * 1e3
    i = int(np.clip(np.searchsorted(wl, wl_nm) - 1, 0, len(wl) - 2))
    fw = (wl_nm - wl[i]) / (wl[i + 1] - wl[i])
    hum = sp["hum"]
    if len(hum) == 1:
        js, fh = [0, 0], 0.0
    else:
        j = int(np.clip(np.searchsorted(hum, rh) - 1, 0, len(hum) - 2))
        js, fh = [j, j + 1], float(np.clip((rh - hum[j]) / (hum[j + 1] - hum[j]), 0, 1))
    grid = np.linspace(0, 180, 3601)
    ext = ssa = 0.0
    p = np.zeros_like(grid)
    for ii, wi in ((i, 1 - fw), (i + 1, fw)):
        for jj, wj in ((js[0], 1 - fh), (js[1], fh)):
            w = wi * wj
            if w == 0:
                continue
            n = int(sp["ntheta"][ii, jj, 0])
            th = sp["theta"][ii, jj, 0, :n][::-1]
            ph = sp["phase"][ii, jj, 0, :n][::-1]
            # Interpolate log P in theta (the tables are dense near 0 deg).
            p += w * np.exp(np.interp(grid, th, np.log(np.maximum(ph, 1e-30))))
            ext += w * sp["ext"][ii, jj]
            ssa += w * sp["ssa"][ii, jj]
    return ext, ssa, grid, p


def mixture(wl_nm):
    prof = np.loadtxt(WORK / "continental_clean_site.dat", comments="#")
    z_rel = prof[:, 0]
    mass = prof[:, 1:]
    zr, rh_prof = relative_humidity()
    sps = {s: load_species(s) for s in SPECIES}
    o = np.argsort(z_rel)
    z_rel, mass = z_rel[o], mass[o]
    sca_levels, ext_levels, p_levels = [], [], []
    for z, m in zip(z_rel, mass):
        rh = float(np.interp(z + SITE_KM, zr, rh_prof))
        sca_t, ext_t, p_t = 0.0, 0.0, 0.0
        for k, s in enumerate(SPECIES):
            ext, ssa, grid, p = species_at(sps[s], wl_nm, rh)
            e = ext * m[k]
            sca_t += e * ssa
            ext_t += e
            p_t = p_t + e * ssa * p
        sca_levels.append(sca_t)
        ext_levels.append(ext_t)
        p_levels.append(p_t)
    sca_levels, ext_levels = np.array(sca_levels), np.array(ext_levels)
    p_levels = np.array(p_levels)
    sca_col = np.trapezoid(sca_levels, z_rel)
    p = np.trapezoid(p_levels, z_rel, axis=0) / sca_col
    mu = np.cos(np.radians(grid))
    norm = -np.trapezoid(p, mu)  # mu decreases along grid
    p = p * 2 / norm
    g = -np.trapezoid(p * mu, mu) / 2
    return {"theta_deg": grid, "p11": p, "g": g, "ssa_col": sca_col / np.trapezoid(ext_levels, z_rel),
            "ext_col": np.trapezoid(ext_levels, z_rel)}


def hg(g, c):
    k = 1 + g * g - 2 * g * c
    return (1 - g * g) / (k * np.sqrt(k))  # normalised so the integral over mu is 2


def model(x, c):
    w, g1, g2 = x
    return w * hg(g1, c) + (1 - w) * hg(g2, c)


def fit(theta, p):
    th = np.radians(theta)
    c = np.cos(th)
    # Weight: solid angle (sin theta) for the sky as a whole, plus a floor so the aureole
    # (0 to 10 deg, where sin is small) is fitted as well.
    wgt = np.sqrt(np.sin(th) + 0.05)
    lp = np.log(p)

    def res(x):
        return wgt * (np.log(model(x, c)) - lp)

    best = None
    for x0 in ([0.2, 0.95, 0.6], [0.1, 0.9, 0.5], [0.3, 0.97, 0.65]):
        r = least_squares(res, x0, bounds=([0.0, 0.5, -0.5], [1.0, 0.999, 0.95]))
        if best is None or r.cost < best.cost:
            best = r
    x = best.x
    m = model(x, c)
    rel = m / p - 1
    sel = lambda a, b: (theta >= a) & (theta <= b)
    g_fit = x[0] * x[1] + (1 - x[0]) * x[2]
    out = {"w": float(x[0]), "g1": float(x[1]), "g2": float(x[2]), "g_fit": float(g_fit),
           "max_rel_err_0_3deg": float(np.max(np.abs(rel[sel(0, 3)]))),
           "max_rel_err_3_180deg": float(np.max(np.abs(rel[sel(3, 180)]))),
           "rms_rel_err_sin_weighted": float(np.sqrt(np.sum(rel ** 2 * np.sin(th)) / np.sum(np.sin(th))))}
    hg1 = hg(0.685, c)
    out["single_hg_0685_ratio_at"] = {f"{a}": float(hg1[int(a * 20)] / p[int(a * 20)]) for a in (0, 1, 2, 5, 10, 30, 90, 150, 180)}
    out["fit_ratio_at"] = {f"{a}": float(m[int(a * 20)] / p[int(a * 20)]) for a in (0, 1, 2, 5, 10, 30, 90, 150, 180)}
    return out


RUST_N = 256


def write_rust(path, mixtures):
    th = np.pi * (np.arange(RUST_N) / (RUST_N - 1)) ** 2
    cols = []
    for m in mixtures:
        grid = np.radians(m["theta_deg"])
        cols.append(np.exp(np.interp(th, grid, np.log(m["p11"]))) / (4 * np.pi))
    lines = ["//! Generated by `layers/atmosphere/tools/reference/opac_phase.py --rust`; do not edit.",
             "//! Aerosol phase function of the Natural Present sky: OPAC continental clean (Hess et al.",
             "//! 1998) Mie tables from libRadtran 2.0.6, species mixed by scattering over the site",
             "//! column at the afglms humidity, at the engine wavelengths "
             + "/".join(f"{w:g}" for w in WAVELENGTHS) + " nm.",
             "//! Entry i is at scattering angle pi (i / 255)^2; one column per band, 1/sr.",
             "",
             "use crate::params::MiePhaseTable;",
             "",
             "pub static OPAC_CONTINENTAL_CLEAN: MiePhaseTable = MiePhaseTable {",
             '    source: "OPAC continental clean, libRadtran 2.0.6 Mie tables, Salt Lake site column (opac_phase.py)",',
             "    values: ["]
    for i in range(RUST_N):
        lines.append("        [" + ", ".join(f"{c[i]:.6e}" for c in cols) + "],")
    lines += ["    ],", "};", ""]
    Path(path).write_text("\n".join(lines))


def main():
    res = {"source": "OPAC continental clean Mie tables (libRadtran data/aerosol/OPAC/optprop), site profile, "
                     "column scattering-weighted", "wavelengths_nm": WAVELENGTHS, "channels": []}
    table = {}
    mixtures = []
    for wl in WAVELENGTHS:
        m = mixture(wl)
        mixtures.append(m)
        f = fit(m["theta_deg"], m["p11"])
        f.update({"wavelength_nm": wl, "g_column": float(m["g"]), "ssa_column": float(m["ssa_col"])})
        res["channels"].append(f)
        table[wl] = m["p11"][::10].tolist()  # every 0.5 deg
    print(json.dumps(res, indent=1))
    if "--rust" in sys.argv:
        write_rust(sys.argv[sys.argv.index("--rust") + 1], mixtures)
    if "--table" in sys.argv:
        out = Path(sys.argv[sys.argv.index("--table") + 1])
        out.write_text(json.dumps({"theta_deg": np.linspace(0, 180, 361).tolist(),
                                   "p11_integral_mu_2": {f"{k:g}": v for k, v in table.items()}}))


if __name__ == "__main__":
    main()
