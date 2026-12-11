#!/usr/bin/env python3
"""OSOAA top-of-atmosphere reference over the sea (task ocean-0006).

OSOAA (Chami et al. 2015, Opt. Express 23, 27829; GPLv3) is run offline as an external
program, never linked. Version used: OSOAA V2.0 (CNES/RadiativeTransferCode-OSOAA,
commit 8e4914f, 2025-04-03), built with conda-forge gfortran 16.2.

    osoaa_ref.py prep       # atmosphere inputs from the atmosphere layer's reference (libRadtran)
    osoaa_ref.py check      # setup check: surface-only glint vs analytic Cox-Munk
    osoaa_ref.py run        # every case not yet on disk (resumable, parallel)
    osoaa_ref.py assemble   # tables into bench/refs/public/ocean/
    osoaa_ref.py all

Environment:
    STW_DATA     data root (default /data/stw); work files in $STW_DATA/refs/ocean/osoaa
    OSOAA_ROOT   OSOAA tree with exe/OSOAA_MAIN.exe (default /data/stw/tools/osoaa/src)
    STW_JOBS     parallel OSOAA processes (default 8)

Every case writes its own JSON under runs/ the moment it finishes (AGENTS.md: save as you
go) and deletes its working folder, so a rerun skips finished cases.

Physical setup (argued in layers/ocean/README.md, ocean-0006):
- Atmosphere: the atmosphere layer's reference (atmosphere-0002) moved to sea level: AFGL
  mid-latitude summer (afglms) Rayleigh optical depth, and OPAC "continental clean"
  aerosol scaled to AOD 0.082 at 550 nm. libRadtran 2.0.6 (uvspec verbose) supplies the
  Rayleigh and aerosol optical depths, the aerosol scale height and the ozone + NO2
  absorption optical depth at each wavelength; the aerosol phase matrix is the column
  scattering-weighted mixture of the OPAC components (libRadtran's own Mie tables, each
  layer at its afglms relative humidity), handed to OSOAA as external data (AER.Model 4).
- OSOAA has no gaseous absorption. The tables store OSOAA's radiance as computed and,
  separately, the ozone + NO2 optical depth; `toa_o3` applies the two-way direct
  transmittance exp(-tau (1/mu_s + 1/mu_v)), the standard ocean-colour approximation
  (absorbers above the scattering layers).
- Surface: OSOAA's isotropic Cox-Munk (sigma^2 = 0.003 + 0.00512 W), no shadowing, no
  foam, refractive index 1.34.
- Water: Case 1, homogeneous, 200 m deep, black bottom. OSOAA's phytoplankton model
  (Bricaud et al. 1998 absorption, Loisel and Morel 1998 scattering, Mie phase function of
  a Junge slope 4 population with relative index 1.05, OSOAA's demo values); CDOM set to
  the engine's Morel and Gentili 2009 form, a_y(440) = 0.065 Chl^0.63 exp(-0.018 * 40),
  spectral slope 0.018 /nm. The resulting IOPs (a, b, bb) are written to the table so a
  model can also be scored with matched IOPs.
- Vector RT (polarization on, OSOAA's default). Plane-parallel atmosphere.

Radiance unit: OSOAA's normalized radiance I = pi L / E0 (E0 extraterrestrial solar
irradiance on a surface normal to the beam, 1 au). TOA reflectance = I / cos(sza).
"""

import json
import math
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor, as_completed
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
OUT = REPO / "bench/refs/public/ocean"
WORK = Path(os.environ.get("STW_DATA", "/data/stw")) / "refs/ocean/osoaa"
OSOAA_ROOT = Path(os.environ.get("OSOAA_ROOT", "/data/stw/tools/osoaa/src"))
OSOAA_EXE = OSOAA_ROOT / "exe/OSOAA_MAIN.exe"
GFORTRAN_LIB = "/data/stw/tools/libradtran/env/lib"
JOBS = int(os.environ.get("STW_JOBS", "8"))
OSOAA_VERSION = "OSOAA V2.0 (github.com/CNES/RadiativeTransferCode-OSOAA commit 8e4914f, 2025-04-03)"

sys.path.insert(0, str(REPO / "layers/atmosphere/tools/reference"))

WL = [float(w) for w in range(380, 781, 10)]  # includes 440, 550, 680
SZA = [10.0, 30.0, 60.0]
WIND = [2.0, 7.0, 12.0]
CHL = [0.1, 1.0]
VZA = [float(v) for v in range(0, 71, 5)]
RAZ = [float(a) for a in range(0, 181, 15)]
PHI_RUNS = [float(a) for a in range(0, 91, 15)]  # +VZA gives raz = phi, -VZA gives 180 - phi
N_SEA = 1.34
SEA_DEPTH_M = 200.0
AOD550 = 0.082
CDOM_SLOPE = 0.018
LEVELS = {"toa": 1, "boa": 3}  # OSOAA View.Level: 1 TOA, 3 sea surface 0+ (upwelling)

# Aerosol phase matrix angle grid handed to OSOAA (it accepts at most 200 angles).
PF_ANGLES = np.unique(np.concatenate([
    np.arange(0.0, 1.0, 0.1), np.arange(1.0, 3.0, 0.2), np.arange(3.0, 10.0, 0.5),
    np.arange(10.0, 40.0, 1.0), np.arange(40.0, 180.01, 2.0)]))
OPAC = Path("/data/stw/tools/libradtran/libRadtran-2.0.6/data/aerosol/OPAC/optprop")


def cdom_abs440(chl):
    return 0.065 * chl ** 0.63 * math.exp(-0.018 * 40.0)


# ---------------------------------------------------------------- prep

def uvspec_layers(wl):
    """Per-layer optical properties of the sea-level reference atmosphere at one wavelength."""
    import libradtran_ref as ref
    lines = [l for l in ref.common_lines(False) if not l.startswith("wavelength")]
    lines += [f"wavelength {wl} {wl}", "sza 30", "rte_solver disort", "number_of_streams 4", "verbose"]
    with tempfile.TemporaryDirectory(dir=ref.WORK) as tmp:
        r = subprocess.run([str(ref.UVSPEC)], input="\n".join(lines) + "\n", capture_output=True,
                           text=True, cwd=tmp)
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
        rows.append({"z_km": float(f[1]), "ray": float(f[2]), "aer_sca": float(aer[0]),
                     "aer_abs": float(aer[1]), "aer_g": float(aer[2]), "mol_abs": float(f[6])})
    rows.sort(key=lambda r: r["z_km"])
    for i, r in enumerate(rows):
        top = rows[i + 1]["z_km"] if i + 1 < len(rows) else r["z_km"] + 5.0
        r["dz_km"] = top - r["z_km"]
    return rows


def ground_coef(rows, key):
    """Coefficient (per km) at the bottom of the lowest layer, corrected with the local slope."""
    g0, g1 = rows[0], rows[1]
    val = (lambda r: r["ray"]) if key == "ray" else (lambda r: r["aer_sca"] + r["aer_abs"])
    b0, b1 = val(g0) / g0["dz_km"], val(g1) / g1["dz_km"]
    zc0, zc1 = g0["z_km"] + g0["dz_km"] / 2, g1["z_km"] + g1["dz_km"] / 2
    slope = math.log(b1 / b0) / (zc1 - zc0) if b1 > 0 and b0 > 0 else 0.0
    return b0 * math.exp(-slope * g0["dz_km"] / 2)


def rh_profile():
    """Relative humidity (%) of afglms vs altitude (km), over water (Buck 1981)."""
    a = np.loadtxt("/data/stw/tools/libradtran/libRadtran-2.0.6/data/atmmod/afglms.dat")[::-1]
    z, t, h2o = a[:, 0], a[:, 2], a[:, 6]
    e_hpa = h2o * 1e6 * 1.380649e-23 * t / 100.0
    tc = t - 273.15
    es = 6.1121 * np.exp((18.678 - tc / 234.5) * (tc / (257.14 + tc)))
    return z, np.clip(100.0 * e_hpa / es, 0.0, 99.0)


def opac_component(name):
    import netCDF4
    d = netCDF4.Dataset(OPAC / f"{name}.mie.cdf")
    lam = np.array(d["wavelen"][:]) * 1000.0
    hum = np.array(d["hum"][:])
    ext = np.array(d["ext"][:])
    ssa = np.array(d["ssa"][:])
    nt = np.array(d["ntheta"][:])
    th = np.array(d["theta"][:])
    ph = np.array(d["phase"][:])
    # Phase matrix (P11, P12, P33, P34) resampled on PF_ANGLES for every (lambda, hum).
    pm = np.zeros((len(lam), len(hum), 4, len(PF_ANGLES)))
    for i in range(len(lam)):
        for j in range(len(hum)):
            for p in range(4):
                n = nt[i, j, p]
                x, y = th[i, j, p, :n][::-1], ph[i, j, p, :n][::-1]
                pm[i, j, p] = np.interp(PF_ANGLES, x, y)
    d.close()
    return {"lam": lam, "hum": hum, "ext": ext, "ssa": ssa, "pm": pm}


def interp2(comp, key, wl, rh):
    """Bilinear interpolation in wavelength and humidity (libRadtran interpolates linearly)."""
    lam, hum, v = comp["lam"], comp["hum"], comp[key]
    i = int(np.clip(np.searchsorted(lam, wl) - 1, 0, len(lam) - 2))
    wi = (wl - lam[i]) / (lam[i + 1] - lam[i])
    if len(hum) == 1:  # hydrophobic components (inso, soot) have one humidity
        return (1 - wi) * v[i, 0] + wi * v[i + 1, 0]
    j = int(np.clip(np.searchsorted(hum, rh) - 1, 0, len(hum) - 2))
    wj = (rh - hum[j]) / (hum[j + 1] - hum[j])
    return ((1 - wi) * (1 - wj) * v[i, j] + wi * (1 - wj) * v[i + 1, j]
            + (1 - wi) * wj * v[i, j + 1] + wi * wj * v[i + 1, j + 1])


def aerosol_mixture(comps, mass_rows, wl):
    """Column optical depth, single-scattering albedo, phase matrix of the OPAC mixture."""
    zr, rhr = rh_profile()
    zs = np.arange(0.05, 35.0, 0.1)
    zl = mass_rows[:, 0]
    tau_e = tau_s = 0.0
    pm = np.zeros((4, len(PF_ANGLES)))
    for z in zs:
        rh = float(np.interp(z, zr, rhr))
        for k, name in enumerate(["inso", "waso", "soot", "suso"]):
            m = float(np.interp(z, zl, mass_rows[:, k + 1]))
            if m <= 0.0:
                continue
            c = comps[name]
            e = m * float(interp2(c, "ext", wl, rh)) * 0.1  # km^-1 per (g/m^3) x g/m^3 x km
            s = e * float(interp2(c, "ssa", wl, rh))
            tau_e += e
            tau_s += s
            pm += s * interp2(c, "pm", wl, rh)
    pm /= tau_s
    return tau_e, tau_s / tau_e, pm


def asym(pm):
    mu = np.cos(np.radians(PF_ANGLES))
    w = np.sin(np.radians(PF_ANGLES))
    norm = np.trapezoid(pm[0] * w, np.radians(PF_ANGLES))
    return np.trapezoid(pm[0] * mu * w, np.radians(PF_ANGLES)) / norm, norm


def prep():
    import libradtran_ref as ref
    (WORK / "aer").mkdir(parents=True, exist_ok=True)
    rows = [l.split() for l in (ref.WORK / "continental_clean_sealevel.dat").read_text().splitlines()
            if l.strip() and not l.startswith("#")]
    mass = np.array([[float(x) for x in r] for r in rows])[::-1]  # ascending z
    comps = {n: opac_component(n) for n in ["inso", "waso", "soot", "suso"]}
    tau550_mix, _, _ = aerosol_mixture(comps, mass, 550.0)
    scale = AOD550 / tau550_mix
    out = {"description": "OSOAA atmosphere inputs (sea-level afglms + OPAC continental clean, AOD550 0.082)",
           "aod550_mixture_unscaled": tau550_mix, "mixture_scale": scale, "wavelengths": []}
    for wl in WL:
        lay = uvspec_layers(wl)
        ray = sum(r["ray"] for r in lay)
        aer_e = sum(r["aer_sca"] + r["aer_abs"] for r in lay)
        aer_s = sum(r["aer_sca"] for r in lay)
        aer_g = sum(r["aer_sca"] * r["aer_g"] for r in lay) / aer_s
        mol = sum(r["mol_abs"] for r in lay)
        h_ray = ray / ground_coef(lay, "ray")
        h_aer = aer_e / ground_coef(lay, "aer")
        tau, ssa, pm = aerosol_mixture(comps, mass, wl)
        tau *= scale
        g, norm = asym(pm)
        p11 = pm[0] * 2.0 / norm
        rec = {"wl_nm": wl, "rayleigh_tau": ray, "rayleigh_scale_height_km": h_ray,
               "o3_no2_tau": mol, "aerosol_tau_uvspec": aer_e, "aerosol_ssa_uvspec": aer_s / aer_e,
               "aerosol_g_uvspec": aer_g, "aerosol_scale_height_km": h_aer,
               "aerosol_tau": tau, "aerosol_ssa": ssa, "aerosol_g": g}
        # OSOAA external file: cross sections only matter as a ratio (AOT is given separately).
        # Optical depth and single-scattering albedo are libRadtran's column values (exact);
        # the phase matrix is this script's mixture (g within 0.004 of libRadtran's). The
        # mixture's own SSA is 0.008 to 0.011 lower (soot weight, humidity growth), recorded.
        rec["aerosol_ssa_mixture"] = ssa
        rec["aerosol_tau"] = aer_e
        rec["aerosol_ssa"] = aer_s / aer_e
        lines = [f"EXTINCTION_COEF : {1.0:.6E}", f"SCATTERING_COEF : {aer_s / aer_e:.6E}",
                 f"NB_LINES : {len(PF_ANGLES)}",
                 "Angle F11 -F12/F11 F22/F11 F33/F11 (OPAC continental clean column mixture, libRadtran Mie tables)"]
        for k in range(len(PF_ANGLES) - 1, -1, -1):
            f11 = p11[k]
            lines.append(f"{PF_ANGLES[k]:8.3f} {f11:.6E} {-pm[1][k] / pm[0][k]:.6E} {1.0:.6E} {pm[2][k] / pm[0][k]:.6E}")
        (WORK / f"aer/aer_{int(wl)}.txt").write_text("\n".join(lines) + "\n")
        out["wavelengths"].append(rec)
        print(f"prep {wl:.0f}: ray {ray:.4f} H {h_ray:.2f} | aer {tau:.4f} (uvspec {aer_e:.4f}) ssa {ssa:.4f} "
              f"({aer_s / aer_e:.4f}) g {g:.4f} ({aer_g:.4f}) H {h_aer:.2f} | o3+no2 {mol:.4f}", flush=True)
    (WORK / "atmosphere_inputs.json").write_text(json.dumps(out, indent=1))


def atm_inputs():
    d = json.loads((WORK / "atmosphere_inputs.json").read_text())
    return {r["wl_nm"]: r for r in d["wavelengths"]}


# ---------------------------------------------------------------- OSOAA runs

def angle_file():
    p = WORK / "user_vza.txt"
    if not p.exists():
        p.write_text("OUTPUT_GAUSS_ANGLES=0\n" + "".join(f"{v:.1f}\n" for v in VZA))
    return p


def base_args(root, wl, sza, wind, chl, atm, surface_only=False):
    db = WORK / "db"
    for sub in ("MIE_AER", "MIE_HYD", "SURF"):
        (db / sub).mkdir(parents=True, exist_ok=True)
    a = ["-OSOAA.ResRoot", str(root), "-OSOAA.Log", "Main.Log", "-OSOAA.Wa", f"{wl / 1000:.5f}",
         "-ANG.Thetas", f"{sza:.2f}", "-ANG.Rad.UserAngFile", str(angle_file()),
         "-SEA.Dir", str(db / "SURF"), "-SEA.Ind", f"{N_SEA:.3f}", "-SEA.Wind", f"{wind:.1f}",
         "-SEA.SurfAlb", "0.0", "-SEA.BotType", "1", "-SEA.BotAlb", "0.0",
         "-HYD.ResFile.IOP", "IOP_HYD.txt"]
    if surface_only:
        # Near-empty atmosphere and black water: OSOAA returns NaN with no scatterer at all in
        # the atmosphere (seen for MOT 0 and 1e-4), so a Rayleigh optical depth of 0.001 is
        # kept (direct-beam loss 0.2 to 0.4%, corrected; its path radiance is about 1e-4 of
        # the glint). 1 m of pure water at 750 nm (a_w 2.5 /m) returns no measurable light.
        a += ["-AP.MOT", f"{CHECK_MOT:.5f}", "-AP.HR", "8.0", "-AER.AOTref", "0.0",
              "-AER.Waref", f"{wl / 1000:.5f}", "-PHYTO.Chl", "0.0", "-SED.Csed", "0.0",
              "-YS.Abs440", "0.0", "-DET.Abs440", "0.0", "-SEA.Depth", "1.0"]
        return a
    a += ["-AP.MOT", f"{atm['rayleigh_tau']:.5f}", "-AP.HR", f"{atm['rayleigh_scale_height_km']:.3f}",
          "-AP.HA", f"{atm['aerosol_scale_height_km']:.3f}",
          "-AER.Waref", f"{wl / 1000:.5f}", "-AER.AOTref", f"{atm['aerosol_tau']:.5f}",
          "-AER.Model", "4", "-AER.ExtData", str(WORK / f"aer/aer_{int(wl)}.txt"),
          "-AER.DirMie", str(db / "MIE_AER"),
          "-PHYTO.Chl", f"{chl:.5f}", "-PHYTO.ProfilType", "1", "-SED.Csed", "0.0",
          "-YS.Abs440", f"{cdom_abs440(chl):.5f}", "-YS.Swa", f"{CDOM_SLOPE:.5f}",
          "-DET.Abs440", "0.0", "-SEA.Depth", f"{SEA_DEPTH_M:.2f}",
          "-HYD.DirMie", str(db / "MIE_HYD"), "-HYD.Model", "1",
          "-PHYTO.JD.slope", "4.0", "-PHYTO.JD.rmin", "0.01", "-PHYTO.JD.rmax", "200.",
          "-PHYTO.JD.MRwa", "1.05", "-PHYTO.JD.MIwa", "-0.000", "-PHYTO.JD.rate", "1.0"]
    return a


def osoaa(args):
    env = dict(os.environ, OSOAA_ROOT=str(OSOAA_ROOT),
               LD_LIBRARY_PATH=GFORTRAN_LIB + ":" + os.environ.get("LD_LIBRARY_PATH", ""))
    # OSOAA writes surface-matrix scratch files (RES_MAT_INTERFACE_TAW, 151 MB, and others)
    # into its working directory: each run gets its own, or parallel runs corrupt each other.
    root = Path(args[args.index("-OSOAA.ResRoot") + 1])
    root.mkdir(parents=True, exist_ok=True)
    r = subprocess.run([str(OSOAA_EXE)] + args, capture_output=True, text=True, env=env, cwd=root)
    if r.returncode != 0 or "ERROR" in r.stdout:
        raise RuntimeError("OSOAA failed: " + r.stdout[-2000:] + r.stderr[-2000:])
    return r.stdout


def parse_vs_vza(path):
    """{signed VZA: I} from an OSOAA vsVZA file."""
    out = {}
    data = False
    for line in Path(path).read_text().splitlines():
        f = line.split()
        if f[:3] == ["VZA", "SCA_ANG", "I"]:
            data = True
            continue
        if data and len(f) >= 3:
            v = float(f[0])
            key = -0.0 if f[0].startswith("-") else v
            out[(math.copysign(1.0, key), abs(v))] = float(f[2])
    return out


def run_views(root, base):
    """I[level][vza][raz] for the full view grid, reusing OSOAA's binary Fourier file."""
    res = {lev: np.full((len(VZA), len(RAZ)), np.nan) for lev in LEVELS}
    for phi in PHI_RUNS:
        for lev, code in LEVELS.items():
            name = f"vza_{lev}_{int(phi)}.txt"
            osoaa(base + ["-OSOAA.View.Phi", f"{phi:.1f}", "-OSOAA.View.Level", str(code),
                          "-OSOAA.ResFile.vsVZA", name])
            vals = parse_vs_vza(root / "Standard_outputs" / name)
            for iv, v in enumerate(VZA):
                pos = vals.get((1.0, v))
                neg = vals.get((-1.0, v), pos if v == 0.0 else None)
                res[lev][iv, RAZ.index(phi)] = pos
                res[lev][iv, RAZ.index(180.0 - phi)] = neg
    return res


def parse_iops(root):
    """Surface IOPs: total absorption a, water scattering b_w, particle b_p and bb_p (1/m)."""
    adv = root / "Advanced_outputs"
    prof = [l.split() for l in (adv / "PROFILE_SEA.txt").read_text().splitlines()]
    prof = [f for f in prof if len(f) == 6 and f[0].isdigit()]
    z1, t1 = float(prof[2][1]), float(prof[2][2])
    z0, t0 = float(prof[1][1]), float(prof[1][2])
    c = (t1 - t0) / (z1 - z0)
    mol_pc, phy_pc = float(prof[2][3]), float(prof[2][4])
    rows = []
    for line in (adv / "IOP_HYD.txt").read_text().splitlines():
        f = line.split()
        if len(f) == 10:
            try:
                rows.append([float(x) for x in f])
            except ValueError:
                pass
    b_p, bb_p = rows[0][1], rows[0][2]
    b_w = c * mol_pc
    return {"c": c, "a": c * (1.0 - mol_pc - phy_pc), "b_w": b_w, "b_p": b_p, "bb_p": bb_p,
            "b_p_from_profile": c * phy_pc}


def case_key(wl, sza, wind, chl):
    return f"wl{int(wl)}_sza{int(sza)}_w{int(wind)}_chl{chl:g}"


def run_case(case):
    wl, sza, wind, chl = case
    key = case_key(*case)
    dst = WORK / "runs" / f"{key}.json"
    if dst.exists():
        return key, "skip"
    root = WORK / "tmp" / key
    shutil.rmtree(root, ignore_errors=True)
    atm = atm_inputs()[wl]
    base = base_args(root, wl, sza, wind, chl, atm)
    res = run_views(root, base)
    iops = parse_iops(root)
    rec = {"wl_nm": wl, "sza_deg": sza, "wind_m_s": wind, "chl_mg_m3": chl, "iops_surface": iops,
           "I_toa": res["toa"].tolist(), "I_boa": res["boa"].tolist()}
    tmp = dst.with_suffix(".tmp")
    tmp.write_text(json.dumps(rec))
    tmp.rename(dst)
    shutil.rmtree(root, ignore_errors=True)
    return key, "done"


def all_cases():
    return [(wl, s, w, c) for wl in WL for s in SZA for w in WIND for c in CHL]


def run():
    (WORK / "runs").mkdir(parents=True, exist_ok=True)
    (WORK / "tmp").mkdir(parents=True, exist_ok=True)
    cases = all_cases()
    # OSOAA caches Mie tables (per wavelength) and surface matrices (per wind and sun) in
    # shared folders without locking. Warm the caches in stages so no two concurrent jobs
    # ever create the same file: one job, then one per (sun, wind) at 550 nm, then one per
    # wavelength at (30 deg, 7 m/s), then everything.
    stages = [[(550.0, 30.0, 7.0, 0.1)],
              [(550.0, s, w, 0.1) for s in SZA for w in WIND],
              [(wl, 30.0, 7.0, 0.1) for wl in WL],
              cases]
    for stage in stages:
        todo = [c for c in stage if not (WORK / "runs" / f"{case_key(*c)}.json").exists()]
        if not todo:
            continue
        print(f"run: stage of {len(todo)} cases, {JOBS} jobs", flush=True)
        with ProcessPoolExecutor(JOBS) as ex:
            futs = {ex.submit(run_case, c): c for c in todo}
            for n, f in enumerate(as_completed(futs), 1):
                try:
                    key, st = f.result()
                    print(f"  [{n}/{len(todo)}] {key} {st}", flush=True)
                except Exception as e:  # keep going; the case is retried on the next run
                    print(f"  [{n}/{len(todo)}] {case_key(*futs[f])} FAILED {str(e)[:300]}", flush=True)


# ---------------------------------------------------------------- setup check

def cox_munk_I(sza, vza, raz, wind, n=N_SEA):
    """Analytic isotropic Cox-Munk glint, no shadowing, as OSOAA's I = pi L / E0 = rho mu_s.

    raz = 0: the sensor looks toward the sun's azimuth (specular plane, glint side).
    """
    ts, tv, ph = map(math.radians, (sza, vza, raz))
    s = np.array([math.sin(ts), 0.0, math.cos(ts)])               # toward the sun
    v = np.array([-math.sin(tv) * math.cos(ph), -math.sin(tv) * math.sin(ph), math.cos(tv)])  # toward the sensor
    h = s + v
    h /= np.linalg.norm(h)
    cos_b = h[2]
    sig2 = 0.003 + 0.00512 * wind
    p = math.exp(-(1.0 - cos_b ** 2) / cos_b ** 2 / sig2) / (math.pi * sig2)
    ci = float(np.dot(s, h))
    st = math.sqrt(max(0.0, 1.0 - ci * ci)) / n
    ct = math.sqrt(1.0 - st * st)
    rs = ((ci - n * ct) / (ci + n * ct)) ** 2
    rp = ((n * ci - ct) / (n * ci + ct)) ** 2
    f = 0.5 * (rs + rp)
    rho = math.pi * f * p / (4.0 * math.cos(ts) * math.cos(tv) * cos_b ** 4)
    return rho * math.cos(ts)


CHECK_MOT = 0.001
CHECK_WL = 750.0
CHECK_GEOMETRIES = [  # (sza, wind, vza, raz): specular point and two off-specular points in the lobe
    (30.0, 7.0, 30.0, 0.0),
    (60.0, 12.0, 50.0, 15.0),
    (10.0, 2.0, 15.0, 0.0),
    (30.0, 7.0, 45.0, 30.0),
    (60.0, 2.0, 60.0, 0.0),
]


def check():
    rows = []
    for sza, wind, vza, raz in CHECK_GEOMETRIES:
        key = f"check_sza{int(sza)}_w{int(wind)}"
        root = WORK / "tmp" / key
        shutil.rmtree(root, ignore_errors=True)
        base = base_args(root, CHECK_WL, sza, wind, 0.0, None, surface_only=True)
        phi = raz if raz <= 90 else 180.0 - raz
        osoaa(base + ["-OSOAA.View.Phi", f"{phi:.1f}", "-OSOAA.View.Level", "1",
                      "-OSOAA.ResFile.vsVZA", "chk.txt"])
        vals = parse_vs_vza(root / "Standard_outputs/chk.txt")
        i_os = vals[(1.0 if raz <= 90 else -1.0, vza)]
        i_cm = cox_munk_I(sza, vza, raz, wind) * math.exp(
            -CHECK_MOT * (1.0 / math.cos(math.radians(sza)) + 1.0 / math.cos(math.radians(vza))))
        rows.append({"sza_deg": sza, "wind_m_s": wind, "vza_deg": vza, "raz_deg": raz,
                     "I_osoaa": i_os, "I_cox_munk": i_cm, "rel_err": i_os / i_cm - 1.0})
        print(f"check sza {sza:4.0f} W {wind:4.1f} vza {vza:4.0f} raz {raz:4.0f}: OSOAA {i_os:.6f} "
              f"Cox-Munk {i_cm:.6f} rel {i_os / i_cm - 1:+.4%}", flush=True)
        shutil.rmtree(root, ignore_errors=True)
    out = {"description": "Setup check: OSOAA surface-only glint (Rayleigh optical depth 0.001 and no aerosol, "
                          "black water: 1 m pure water at 750 nm) vs analytic isotropic Cox-Munk (sigma^2 = "
                          "0.003 + 0.00512 W, n 1.34, no shadowing) times the direct transmittance "
                          "exp(-0.001 (1/mu_s + 1/mu_v))",
           "criterion": "|rel_err| <= 0.02 at three geometries", "osoaa_version": OSOAA_VERSION, "rows": rows}
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "osoaa_glint_check.json").write_text(json.dumps(out, indent=1) + "\n")


# ---------------------------------------------------------------- assemble

def assemble():
    atm = atm_inputs()
    missing = [case_key(*c) for c in all_cases() if not (WORK / "runs" / f"{case_key(*c)}.json").exists()]
    if missing:
        print(f"assemble: {len(missing)} cases missing, e.g. {missing[:3]}")
        sys.exit(1)
    shape = (len(WL), len(SZA), len(WIND), len(CHL), len(VZA), len(RAZ))
    toa = np.zeros(shape)
    boa = np.zeros(shape)
    iops = {k: np.zeros((len(WL), len(CHL))) for k in ("a", "b_w", "b_p", "bb_p")}
    for c in all_cases():
        d = json.loads((WORK / "runs" / f"{case_key(*c)}.json").read_text())
        idx = (WL.index(c[0]), SZA.index(c[1]), WIND.index(c[2]), CHL.index(c[3]))
        toa[idx] = np.array(d["I_toa"])
        boa[idx] = np.array(d["I_boa"])
        for k in iops:
            iops[k][idx[0], idx[3]] = d["iops_surface"][k]
    assert np.isfinite(toa).all() and np.isfinite(boa).all()
    meta = {
        "id": "osoaa_toa_ocean",
        "metric": "ocean.toa_radiance_err",
        "generator": "layers/ocean/tools/osoaa_ref.py (OSOAA run offline as an external program; GPLv3, never linked)",
        "osoaa_version": OSOAA_VERSION,
        "unit": "I = pi L / E0 (OSOAA normalized radiance, 1/sr x pi); TOA reflectance = I / cos(sza)",
        "axes": {"wl_nm": WL, "sza_deg": SZA, "wind_m_s": WIND, "chl_mg_m3": CHL, "vza_deg": VZA, "raz_deg": RAZ},
        "raz_convention": "raz 0: sensor on the anti-solar side, line of sight toward the sun's azimuth "
                          "(specular plane; the glint centre is at vza = sza, raz = 0)",
        "layout": "I[wl][sza][wind][chl][vza][raz], nested lists, 5 significant digits",
        "levels": {"I_toa": "top of atmosphere, OSOAA gas-free",
                   "I_boa": "just above the sea surface (0+), upwelling: water-leaving + reflected sky + glint"},
        "ozone": "OSOAA has no gas absorption. Apply T = exp(-o3_no2_tau (1/mu_s + 1/mu_v)) to I_toa (two-way "
                 "direct transmittance; ozone lies above the scattering). o3_no2_tau from libRadtran crs, afglms.",
        "inputs": {
            "atmosphere": "afglms Rayleigh optical depth at sea level (libRadtran 2.0.6), OPAC continental clean "
                          "aerosol scaled to AOD 0.082 at 550 nm (atmosphere-0002 reference), exponential profiles "
                          "with the fitted scale heights; aerosol phase matrix: column OPAC mixture (external data)",
            "rayleigh_depolarization": 0.0279,
            "surface": "isotropic Cox-Munk, sigma^2 = 0.003 + 0.00512 W, no shadowing, no foam",
            "n_sea": N_SEA,
            "water": "Case 1, homogeneous, depth 200 m, black bottom; OSOAA phytoplankton model (Bricaud 1998 "
                     "absorption, Loisel and Morel 1998 scattering, Junge slope 4.0 Mie phase function, n 1.05, "
                     "r 0.01 to 200 um); CDOM a_y(440) = 0.065 Chl^0.63 exp(-0.72), slope 0.018 /nm; no detritus, "
                     "no minerals",
            "polarization": "vector RT (I of the Stokes vector)",
            "osoaa_defaults": "Gauss angles: OSOAA defaults (48 radiance, 40 Mie), IGmax 100, aerosol and "
                              "hydrosol phase function truncation on",
        },
        "per_wavelength": [{**atm[w], "a_total_chl": [iops["a"][i, j] for j in range(len(CHL))],
                            "b_w": iops["b_w"][i, 0],
                            "b_p_chl": [iops["b_p"][i, j] for j in range(len(CHL))],
                            "bb_p_chl": [iops["bb_p"][i, j] for j in range(len(CHL))]}
                           for i, w in enumerate(WL)],
    }

    def r5(a):
        return json.loads(json.dumps(np.vectorize(lambda x: float(f"{x:.5g}"))(a).tolist()))

    meta["I_toa"] = r5(toa)
    meta["I_boa"] = r5(boa)
    OUT.mkdir(parents=True, exist_ok=True)
    p = OUT / "osoaa_toa.json"
    p.write_text(json.dumps(meta, separators=(",", ":")) + "\n")
    print(f"assemble: {p} {p.stat().st_size / 1e6:.2f} MB")


if __name__ == "__main__":
    cmd = sys.argv[1] if len(sys.argv) > 1 else "all"
    if cmd in ("prep", "all"):
        prep()
    if cmd in ("check", "all"):
        check()
    if cmd in ("run", "all"):
        run()
    if cmd in ("assemble", "all"):
        assemble()
