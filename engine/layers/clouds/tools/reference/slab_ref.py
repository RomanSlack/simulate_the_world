#!/usr/bin/env python3
"""Cloud slab and Mie phase references for the clouds layer (task clouds-0002).

Offline only: libRadtran (GPL) runs as an external program, never linked.

    python3 slab_ref.py mie       # libRadtran `mie` (MIEV0) tables per droplet radius, 380 to 780 nm
    python3 slab_ref.py phase     # independent Mie (miepython) at 0.1 deg, J&dE fits, cross-check vs libRadtran
    python3 slab_ref.py run       # uvspec DISORT 32-stream slab cases (resumable, one JSON per case)
    python3 slab_ref.py mc        # independent CPU Monte Carlo slab, tau 16, sun 0 deg (cross-check)
    python3 slab_ref.py assemble  # golden tables in bench/refs/public/clouds
    python3 slab_ref.py plot      # gallery figures
    python3 slab_ref.py all

Environment:
    STW_LIBRADTRAN  libRadtran 2.0.6 tree (default /data/stw/tools/libradtran/libRadtran-2.0.6),
                    the install built by atmosphere-0002 (reused, not rebuilt)
    STW_DATA        data root (default /data/stw); work files go to $STW_DATA/refs/clouds
    STW_JOBS        parallel processes (default 12)

Every expensive unit (one Mie table, one uvspec case, one MC run) is written to disk the
moment it finishes and skipped on rerun (AGENTS.md: save as you go).
"""

import json
import math
import os
import subprocess
import sys
import time
from concurrent.futures import ProcessPoolExecutor, as_completed
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[3]
OUT = REPO / "bench/refs/public/clouds"
GALLERY = REPO / "gallery/2026-12-10"
LRT = Path(os.environ.get("STW_LIBRADTRAN", "/data/stw/tools/libradtran/libRadtran-2.0.6"))
LRT_ENV_LIB = Path("/data/stw/tools/libradtran/env/lib")  # netcdf/gsl shared libs of the conda env
DATA = Path(os.environ.get("STW_DATA", "/data/stw"))
WORK = DATA / "refs/clouds"
ATMO_WORK = DATA / "refs/atmosphere"  # atmosphere-0002 inputs (reference atmosphere)
JOBS = int(os.environ.get("STW_JOBS", "12"))

# ---- case definition (task clouds-0002 acceptance criteria) ----------------------------
RADII = [8.5, 10.0, 11.8]  # effective radius, um (Han, Rossow and Lacis 1994: land 8.5, ocean 11.8)
GAMMA_ALPHA = 7.0  # n(r) ~ r^7 exp(-10 r / r_eff): effective variance 1 / (alpha + 3) = 0.1
# Optical depth at 550 nm. The criteria ask for 1, 4, 16, 64; 10, 32, 100 and 128 are added
# because spike S9 found the octave model fails in thick cloud and clouds-0008 must fit a
# replacement over tau 10 to 100+ (cumulus cores reach tau 45 to 100).
TAUS = [1.0, 4.0, 10.0, 16.0, 32.0, 64.0, 100.0, 128.0]
# Sun zenith. The criteria ask for 0 and 60; 30 is added (the Mitsuba scenes use sun
# elevations 30 and 60 deg, S9's valley view 35 deg).
SZAS = [0.0, 30.0, 60.0]
WL = [float(w) for w in range(380, 781, 10)]  # includes 440, 550 and 680
WL_RGB = [680.0, 550.0, 440.0]
CLOUD_BOTTOM_KM, CLOUD_TOP_KM = 2.0, 3.0
STREAMS = 32
# Radiance outputs. umu < 0: downwelling (looking up), umu > 0: upwelling (looking down).
# The 10 deg view is not in the criteria; it sits next to nadir so tables are not
# singular for sun 0 (glory at exactly 180 deg) and to give the fitter a second point.
# 30, 45 and 75 deg are not in the criteria; they give a fitting script the angular shape.
VZA = [0.0, 10.0, 30.0, 45.0, 60.0, 75.0]
RAZ = [0.0, 45.0, 90.0, 135.0, 180.0]  # libRadtran phi - phi0; the scattering angle of every entry is tabulated
ATMO_CASE = dict(r=10.0, tau=16.0, sza=60.0)  # the one case with the atmosphere reference atmosphere on

MIE_DIR = WORK / "mie"
RUN_DIR = WORK / "runs"
MC_DIR = WORK / "mc"


def lrt_env():
    env = dict(os.environ)
    env["LD_LIBRARY_PATH"] = f"{LRT_ENV_LIB}:{env.get('LD_LIBRARY_PATH', '')}"
    return env


def rtag(r):
    return f"r{r:04.1f}"


def mie_file(r):
    return MIE_DIR / f"wc_mie_{rtag(r)}.cdf"


def mie_files(r):
    """The combined 41-wavelength table if it exists, else the per-wavelength tables."""
    if mie_file(r).exists():
        return [mie_file(r)]
    return [MIE_DIR / rtag(r) / f"wl{int(w)}.cdf" for w in WL]


# ---- stage 1: libRadtran Mie tables -------------------------------------------------------


def mie_one(r, w=None):
    """One libRadtran `mie` run: gamma(alpha 7) droplets of r_eff r, water, at wavelength w
    (or all of 380 to 780 nm when w is None)."""
    out = mie_file(r) if w is None else MIE_DIR / rtag(r) / f"wl{int(w)}.cdf"
    if out.exists():
        return f"{out.name} exists"
    d = MIE_DIR / rtag(r) / ("all" if w is None else f"run{int(w)}")
    d.mkdir(parents=True, exist_ok=True)
    w0, w1 = (WL[0], WL[-1]) if w is None else (w, w)
    inp = "\n".join(
        [
            "mie_program MIEV0",
            "refrac water",
            f"r_eff {r} {r} 1",
            f"distribution gamma {GAMMA_ALPHA}",
            f"wavelength {w0} {w1}",
            "wavelength_step 10",
            "nmom 4000",  # Legendre terms; mie warns if too few (x up to ~1,000 at 380 nm)
            "nmom_netcdf 4000",
            "nthetamax 1000",
            "output_user netcdf",
            "verbose",
        ]
    )
    (d / "mie.inp").write_text(inp + "\n")
    t0 = time.time()
    with open(d / "mie.inp") as fi, open(d / "mie.out", "w") as fo, open(d / "mie.err", "w") as fe:
        subprocess.run([str(LRT / "bin/mie")], stdin=fi, stdout=fo, stderr=fe, cwd=d, env=lrt_env(), check=True)
    (d / f"wc.gamma_{GAMMA_ALPHA:05.1f}.mie.cdf").rename(out)
    return f"{out.name} {time.time() - t0:.0f} s"


def stage_mie():
    """One job per (radius, wavelength) so the slow short wavelengths run in parallel.
    `slab_ref.py mie 11.8` limits the run to one radius."""
    radii = [float(x) for x in sys.argv[2:]] or RADII
    jobs = [(r, w) for r in radii if not mie_file(r).exists() for w in WL]
    with ProcessPoolExecutor(JOBS) as ex:
        for f in as_completed([ex.submit(mie_one, r, w) for r, w in jobs]):
            print(f.result(), flush=True)


def load_mie(r):
    """libRadtran mie netcdf -> dict (wavelength in nm, Legendre chi_l without the 2l+1 factor)."""
    import netCDF4

    out = dict(wl=[], ext=[], ssa=[], gg=[], refre=[], refim=[], chi=[], theta=[], phase=[])
    for fn in mie_files(r):
        d = netCDF4.Dataset(str(fn))
        wl = np.round(np.array(d["wavelen"][:]) * 1000.0, 3)
        out["wl"] += list(wl)
        for k, v in (("ext", "ext"), ("ssa", "ssa"), ("gg", "gg")):
            out[k] += list(np.array(d[v][:, 0]))
        out["refre"] += list(np.array(d["refre"][:]))
        out["refim"] += list(np.array(d["refim"][:]))
        for i in range(len(wl)):
            k = int(d["nmom"][i, 0, 0])
            pm = np.array(d["pmom"][i, 0, 0, :k], dtype=np.float64)
            out["chi"].append(pm / (2 * np.arange(k) + 1))
            n = int(d["ntheta"][i, 0, 0])
            th = np.array(d["theta"][i, 0, 0, :n], dtype=np.float64)
            ph = np.array(d["phase"][i, 0, 0, :n], dtype=np.float64)
            o = np.argsort(th)  # stored from 180 deg down to 0
            out["theta"].append(th[o])
            out["phase"].append(ph[o])
        d.close()
    for k in ("wl", "ext", "ssa", "gg", "refre", "refim"):
        out[k] = np.array(out[k])
    return out


def wl_index(m, w):
    return int(np.argmin(np.abs(m["wl"] - w)))


def scat_angle_deg(sza, vza, raz, looking_up):
    """Scattering angle of a radiance sample. libRadtran convention (checked against the MC,
    which works in explicit vectors): phi - phi0 = 0 means the sensor looks towards the sun's
    azimuth. looking_up: transmitted (downwelling) radiance seen from below."""
    t0, tv, dp = map(math.radians, (sza, vza, raz))
    umu = -math.cos(tv) if looking_up else math.cos(tv)
    c = math.sin(t0) * math.sin(tv) * math.cos(dp) - math.cos(t0) * umu
    return math.degrees(math.acos(max(-1.0, min(1.0, c))))


# ---- stage 2: independent Mie at 0.1 deg, J&dE fits -----------------------------------------

THETA = np.round(np.arange(0, 1801) * 0.1, 1)  # 0 to 180 deg every 0.1 deg
PHASE_DIR = WORK / "phase"


def _mie_kernels():
    from numba import njit, prange

    @njit(cache=True)
    def mie_one_sphere(m, x, mu, acc, wgt):
        """BHMIE (Bohren and Huffman 1983) for one sphere; adds wgt * (|S1|^2 + |S2|^2) / 2
        into acc and returns Qsca."""
        nstop = int(x + 4.0 * x ** (1.0 / 3.0) + 2.0)
        y = m * x
        nmx = int(max(nstop, abs(y))) + 15
        D = np.zeros(nmx + 1, dtype=np.complex128)
        for n in range(nmx, 0, -1):
            D[n - 1] = n / y - 1.0 / (D[n] + n / y)
        nang = mu.shape[0]
        S1 = np.zeros(nang, dtype=np.complex128)
        S2 = np.zeros(nang, dtype=np.complex128)
        pi0 = np.zeros(nang)
        pi1 = np.ones(nang)
        psi0, psi1 = math.cos(x), math.sin(x)
        chi0, chi1 = -math.sin(x), math.cos(x)
        xi1 = complex(psi1, -chi1)
        qsca = 0.0
        for n in range(1, nstop + 1):
            psi = (2.0 * n - 1.0) / x * psi1 - psi0
            chi = (2.0 * n - 1.0) / x * chi1 - chi0
            xi = complex(psi, -chi)
            da = D[n] / m + n / x
            db = m * D[n] + n / x
            an = (da * psi - psi1) / (da * xi - xi1)
            bn = (db * psi - psi1) / (db * xi - xi1)
            qsca += (2.0 * n + 1.0) * (abs(an) ** 2 + abs(bn) ** 2)
            fn = (2.0 * n + 1.0) / (n * (n + 1.0))
            for j in range(nang):
                tau = n * mu[j] * pi1[j] - (n + 1.0) * pi0[j]
                S1[j] += fn * (an * pi1[j] + bn * tau)
                S2[j] += fn * (an * tau + bn * pi1[j])
                p2 = ((2.0 * n + 1.0) * mu[j] * pi1[j] - (n + 1.0) * pi0[j]) / n
                pi0[j] = pi1[j]
                pi1[j] = p2
            psi0, psi1 = psi1, psi
            chi0, chi1 = chi1, chi
            xi1 = complex(psi1, -chi1)
        for j in range(nang):
            acc[j] += wgt * 0.5 * (abs(S1[j]) ** 2 + abs(S2[j]) ** 2)
        return qsca * 2.0 / (x * x)

    @njit(parallel=True, cache=True)
    def mie_dist(m, k, radii, weights, mu, nblk):
        acc = np.zeros((nblk, mu.shape[0]))
        csca = np.zeros(nblk)
        nr = radii.shape[0]
        for b in prange(nblk):
            for i in range(b, nr, nblk):
                q = mie_one_sphere(m, k * radii[i], mu, acc[b], weights[i])
                csca[b] += weights[i] * math.pi * radii[i] ** 2 * q
        return acc.sum(axis=0), csca.sum()

    return mie_dist


def mie_phase_dist(r_eff, wl_nm, n_re, n_im, dx=0.05):
    """Phase function p(theta) [1/sr, integral 1] of gamma(alpha 7) droplets on THETA.
    Same size distribution, cut-off (0.2 um to 5 r_eff) and refractive index as libRadtran's
    mie run; independent Mie code (BHMIE in numba)."""
    mie_dist = _mie_kernels()
    k = 2 * math.pi / (wl_nm * 1e-3)  # 1/um
    r = np.arange(0.2, 5 * r_eff, dx / k)
    w = r**GAMMA_ALPHA * np.exp(-(GAMMA_ALPHA + 3) * r / r_eff)
    w *= (dx / k) / w.sum()
    # BH convention: m = n + ik with k > 0 absorbing
    acc, csca = mie_dist(complex(n_re, n_im), k, r, w, np.cos(np.radians(THETA)), 64)
    return acc / (k * k) / csca  # dCsca/dOmega / Csca


def integ_sphere(theta_deg, f):
    """Integral of f(theta) over the sphere (trapezoid in theta)."""
    t = np.radians(theta_deg)
    return float(np.trapezoid(2 * math.pi * f * np.sin(t), t))


def hg(mu, g):
    return (1 - g * g) / (4 * math.pi * (1 + g * g - 2 * g * mu) ** 1.5)


def draine(mu, g, a):
    return hg(mu, g) * (1 + a * mu * mu) / (1 + a * (1 + 2 * g * g) / 3)


def jde(mu, g_hg, g_d, alpha, w_d):
    return (1 - w_d) * hg(mu, g_hg) + w_d * draine(mu, g_d, alpha)


def jde_published(d_um):
    """Jendersie and d'Eon 2023 fits, droplet diameter d in um (valid 5 to 50 um)."""
    return dict(
        g_hg=math.exp(-0.0990567 / (d_um - 1.67154)),
        g_d=math.exp(-2.20679 / (d_um + 3.91029) - 0.428934),
        alpha=math.exp(3.62489 - 8.29288 / (d_um + 5.52825)),
        w_d=math.exp(-0.599085 / (d_um - 0.641583) - 0.665888),
    )


def phase_errors(p_ref, p_fit):
    """Fit quality on THETA: rms and max of log10 ratio (uniform in theta, the shape at all
    angles), misplaced energy 0.5 * integral |p_fit - p_ref| dOmega (0 = perfect, 1 = disjoint),
    and asymmetry parameters."""
    lr = np.log10(p_fit / p_ref)
    mu = np.cos(np.radians(THETA))
    return dict(
        log10_rms=float(np.sqrt(np.mean(lr**2))),
        log10_max=float(np.max(np.abs(lr))),
        misplaced_energy=float(0.5 * integ_sphere(THETA, np.abs(p_fit - p_ref))),
        g_ref=integ_sphere(THETA, p_ref * mu),
        g_fit=integ_sphere(THETA, p_fit * mu),
    )


def fit_jde(p_ref, x0):
    from scipy.optimize import least_squares

    mu = np.cos(np.radians(THETA))
    lp = np.log(p_ref)

    def res(v):
        return np.log(jde(mu, *v)) - lp

    sol = least_squares(res, [x0["g_hg"], x0["g_d"], x0["alpha"], x0["w_d"]],
                        bounds=([0.0, 0.0, 0.0, 0.0], [0.9999, 0.9999, 5000.0, 1.0]))
    return dict(zip(["g_hg", "g_d", "alpha", "w_d"], map(float, sol.x)))


def stage_phase():
    PHASE_DIR.mkdir(parents=True, exist_ok=True)
    summary = {}
    for r in RADII:
        m = load_mie(r)
        for w in WL_RGB:
            key = f"{rtag(r)}_wl{int(w)}"
            f = PHASE_DIR / f"{key}.npy"
            i = wl_index(m, w)
            if not f.exists():
                t0 = time.time()
                p = mie_phase_dist(r, w, m["refre"][i], m["refim"][i])
                np.save(f, p)
                print(f"{key}: {time.time() - t0:.0f} s", flush=True)
            p = np.load(f)
            # cross-check against libRadtran MIEV0 at libRadtran's own angles
            th, ph = m["theta"][i], m["phase"][i] / (4 * math.pi)  # libRadtran P11 integrates to 4 pi
            ours = np.exp(np.interp(th, THETA, np.log(p)))
            rel = ours / ph - 1
            pub = jde_published(2 * r)
            fit = fit_jde(p, pub)
            mu = np.cos(np.radians(THETA))
            summary[key] = dict(
                r_eff_um=r, wavelength_nm=w, refrac=[float(m["refre"][i]), float(m["refim"][i])],
                norm_integral=integ_sphere(THETA, p), g=integ_sphere(THETA, p * mu),
                g_libradtran=float(m["gg"][i]), ext_per_lwc_km_g_m3=float(m["ext"][i]), ssa=float(m["ssa"][i]),
                vs_libradtran_rel_diff=dict(median_abs=float(np.median(np.abs(rel))), p95_abs=float(np.percentile(np.abs(rel), 95)),
                                            max_abs=float(np.max(np.abs(rel))), n_angles=int(len(th))),
                jde_published=dict(params=pub, err=phase_errors(p, jde(mu, *pub.values()))),
                jde_fitted=dict(params=fit, err=phase_errors(p, jde(mu, *fit.values()))),
            )
            s = summary[key]
            print(f"{key}: g {s['g']:.4f} (lrt {s['g_libradtran']:.4f}), vs lrt median {s['vs_libradtran_rel_diff']['median_abs']:.4f} "
                  f"p95 {s['vs_libradtran_rel_diff']['p95_abs']:.4f}; JdE misplaced: pub {s['jde_published']['err']['misplaced_energy']:.4f} "
                  f"fit {s['jde_fitted']['err']['misplaced_energy']:.4f}", flush=True)
    (PHASE_DIR / "summary.json").write_text(json.dumps(summary, indent=1))


# ---- stage 3: uvspec DISORT slab cases ------------------------------------------------------


def case_list():
    cases = [dict(r=r, tau=t, sza=z, atmo=False) for r in RADII for t in TAUS for z in SZAS]
    # "gas": Rayleigh and O3/NO2 on, no aerosol (DISORT intensity correction from all Mie moments);
    # "aerosol": plus OPAC continental clean. libRadtran's OPAC tables do not carry all phase
    # moments, and the moment-based intensity correction that wc_file moments requires refuses
    # them, so this case runs without intensity correction: its fluxes are exact, its radiances
    # carry DISORT's 32-stream delta-M error (quantified against the "gas" case in the README).
    cases += [dict(ATMO_CASE, atmo="gas"), dict(ATMO_CASE, atmo="aerosol")]
    return cases


def case_name(c):
    return f"{rtag(c['r'])}_tau{c['tau']:05.1f}_sza{c['sza']:02.0f}" + (f"_atmo-{c['atmo']}" if c["atmo"] else "")


def layer_file(r, tau):
    """wc_file moments layer file: wavelength, extinction (1/km, slab 1 km thick, scaled so
    tau(550) = tau), ssa, Legendre chi_l. All moments are given (up to ~1,300), so DISORT's
    intensity correction reconstructs the full Mie phase function."""
    f = WORK / "layers" / f"{rtag(r)}_tau{tau:05.1f}.dat"
    if f.exists():
        return f
    f.parent.mkdir(parents=True, exist_ok=True)
    m = load_mie(r)
    i550 = wl_index(m, 550.0)
    lines = []
    for i, w in enumerate(m["wl"]):
        e = tau * m["ext"][i] / m["ext"][i550] / (CLOUD_TOP_KM - CLOUD_BOTTOM_KM)
        lines.append(" ".join([f"{w:.1f}", f"{e:.8e}", f"{m['ssa'][i]:.10f}"] + [f"{x:.7e}" for x in m["chi"][i]]))
    f.write_text("\n".join(lines) + "\n")
    return f


SITE_KM = 1.3  # Salt Lake Valley floor: the atmosphere-0002 profile starts here


def shifted_atmosphere():
    """afglms_cut_1300m.dat with z - 1.3 km. uvspec refuses wc_file moments when the profile
    does not start at 0 ('altitude currently not implemented'), so the same profile is
    relabelled to start at 0; the cloud is then placed at 0.7 to 1.7 km (2 to 3 km a.s.l.)."""
    f = WORK / "afglms_cut_1300m_z0.dat"
    if not f.exists():
        out = []
        for ln in (ATMO_WORK / "afglms_cut_1300m.dat").read_text().splitlines():
            t = ln.split()
            if ln.startswith("#") or not t:
                out.append(ln)
            else:
                out.append(f"{float(t[0]) - SITE_KM:11.3f} " + " ".join(t[1:]))
        f.write_text("\n".join(out) + "\n")
    return f


def uvspec_input(c):
    lf = layer_file(c["r"], c["tau"])
    off = SITE_KM if c["atmo"] else 0.0
    prof = WORK / "layers" / f"profile_{rtag(c['r'])}_tau{c['tau']:05.1f}{'_atmo' if c['atmo'] else ''}.dat"
    prof.write_text(f"{CLOUD_TOP_KM - off:.3f} NULL\n{CLOUD_BOTTOM_KM - off:.3f} {lf}\n")
    umu = sorted([-math.cos(math.radians(v)) for v in VZA] + [math.cos(math.radians(v)) for v in VZA])
    L = [f"data_files_path {LRT}/data/"]
    if c["atmo"]:
        L += [
            f"atmosphere_file {shifted_atmosphere()}",
            "mol_abs_param crs",
        ]
        if c["atmo"] == "aerosol":
            L += ["aerosol_default", f"aerosol_species_file {ATMO_WORK}/continental_clean_site.dat inso waso soot suso"]
        L += [
            "albedo 0.3",
            "pseudospherical",
            # above surface (1.3 km): ground, cloud base 2 km, cloud top 3 km, top of atmosphere
            "zout 0.0 0.7 1.7 toa",
        ]
    else:
        L += [
            f"atmosphere_file {LRT}/data/atmmod/afglus.dat",  # only the vertical grid is used
            "mol_abs_param crs",
            "no_absorption mol",
            "no_scattering mol",
            "albedo 0",
            f"zout {CLOUD_BOTTOM_KM} {CLOUD_TOP_KM}",
        ]
    L += [
        f"source solar {WORK}/flat_solar_10nm.dat per_nm",  # F0 = 1000 at every wavelength
        f"wavelength {WL[0]} {WL[-1]}",
        f"wc_file moments {prof}",
        "disort_intcor off" if c["atmo"] == "aerosol" else "disort_intcor moments",
        f"sza {c['sza']}",
        "phi0 0",
        "umu " + " ".join(f"{u:.8f}" for u in umu),
        "phi " + " ".join(f"{p:.1f}" for p in RAZ),
        "rte_solver disort",
        f"number_of_streams {STREAMS}",
        "quiet",
    ]
    return "\n".join(L) + "\n", umu


def parse_uvspec(text, nzout, numu):
    toks = [ln.split() for ln in text.strip().splitlines() if ln.strip()]
    blocks, i = [], 0
    while i < len(toks):
        head = [float(x) for x in toks[i]]
        uu = np.array([[float(x) for x in toks[i + 2 + k][2:]] for k in range(numu)])
        blocks.append((head, uu))
        i += 2 + numu
    nwl = len(blocks) // nzout
    res = []
    for iz in range(nzout):
        bl = [blocks[iw * nzout + iz] for iw in range(nwl)]
        res.append(dict(wl=[b[0][0] for b in bl], edir=[b[0][1] for b in bl], edn=[b[0][2] for b in bl],
                        eup=[b[0][3] for b in bl], uu=np.array([b[1] for b in bl])))  # uu[wl, umu, phi]
    return res


def run_case(c):
    name = case_name(c)
    out = RUN_DIR / f"{name}.json"
    if out.exists():
        return f"{name} exists"
    inp, umu = uvspec_input(c)
    (RUN_DIR / f"{name}.inp").write_text(inp)
    t0 = time.time()
    p = subprocess.run([str(LRT / "bin/uvspec")], input=inp, capture_output=True, text=True, env=lrt_env())
    if p.returncode != 0:
        raise RuntimeError(f"{name}: uvspec failed\n{p.stderr[-2000:]}")
    nz = 4 if c["atmo"] else 2
    lev = parse_uvspec(p.stdout, nz, len(umu))
    F0 = 1000.0
    mu0 = math.cos(math.radians(c["sza"]))
    top, bot = (lev[2], lev[1]) if c["atmo"] else (lev[1], lev[0])
    iu_up = {v: int(np.argmin(np.abs(np.array(umu) - math.cos(math.radians(v))))) for v in VZA}
    iu_dn = {v: int(np.argmin(np.abs(np.array(umu) + math.cos(math.radians(v))))) for v in VZA}

    def rad(level, iu):
        return [[(level["uu"][:, iu[v], j] / F0).tolist() for j in range(len(RAZ))] for v in VZA]

    res = dict(
        case=c, name=name, seconds=round(time.time() - t0, 2), wl_nm=top["wl"],
        # fluxes / (mu0 F0): at the cloud top and base (pure case: F0 arrives unattenuated)
        R_flux=[u / (mu0 * F0) for u in top["eup"]],
        T_dir=[d / (mu0 * F0) for d in bot["edir"]],
        T_dif=[d / (mu0 * F0) for d in bot["edn"]],
        L_reflected=rad(top, iu_up),  # radiance / F0 (1/sr), diffuse only: [vza][raz][wl]
        L_transmitted=rad(bot, iu_dn),
    )
    if c["atmo"]:
        res["levels_above_ground_km"] = [0.0, 0.7, 1.7, "toa"]
        res["toa"] = dict(R_flux=[u / (mu0 * F0) for u in lev[3]["eup"]], L_up=rad(lev[3], iu_up))
        res["ground"] = dict(E_dir=[d / (mu0 * F0) for d in lev[0]["edir"]], E_dif=[d / (mu0 * F0) for d in lev[0]["edn"]],
                             L_down=rad(lev[0], iu_dn))
    out.write_text(json.dumps(res))
    return f"{name} {res['seconds']} s"


def stage_run():
    RUN_DIR.mkdir(parents=True, exist_ok=True)
    for r in RADII:  # write layer files once, before the pool
        for t in TAUS:
            layer_file(r, t)
    with ProcessPoolExecutor(JOBS) as ex:
        for f in as_completed([ex.submit(run_case, c) for c in case_list()]):
            print(f.result(), flush=True)


# ---- stage 4: independent Monte Carlo slab ---------------------------------------------------

MC_CASES = [  # (r, tau, sza, photons); the first is the acceptance cross-check
    (10.0, 16.0, 0.0, 40_000_000),
    (10.0, 16.0, 60.0, 4_000_000),
    (10.0, 64.0, 0.0, 1_000_000),
    (10.0, 1.0, 60.0, 10_000_000),
]
MC_SEED = 20261210


def _mc_kernel():
    from numba import njit, prange

    M64 = np.uint64(0xFFFFFFFFFFFFFFFF)

    @njit(cache=True)
    def rng(state):
        # splitmix64 step; returns (new_state, uniform in (0, 1))
        state = (state + np.uint64(0x9E3779B97F4A7C15)) & M64
        z = state
        z = ((z ^ (z >> np.uint64(30))) * np.uint64(0xBF58476D1CE4E5B9)) & M64
        z = ((z ^ (z >> np.uint64(27))) * np.uint64(0x94D049BB133111EB)) & M64
        z = z ^ (z >> np.uint64(31))
        return state, (float(z >> np.uint64(11)) + 0.5) / 9007199254740992.0

    @njit(parallel=True, cache=True)
    def mc(T, mu0, ssa, inv_cdf, p_tab, dth, views, nphot, nbatch, seed):
        """Plane-parallel slab of optical depth T, black below, sun from above at cos zenith
        mu0 (sun azimuth +x). Analog transport with weight *= ssa, radiance by the local
        estimate at every collision. views[k] = propagation direction of the radiance.
        Returns per-batch sums: R, Tdir, Tdif, L[k]."""
        nv = views.shape[0]
        out = np.zeros((nbatch, 3 + nv))
        per = nphot // nbatch
        nic = inv_cdf.shape[0] - 1
        for b in prange(nbatch):
            st = np.uint64(seed) * np.uint64(1000003) + np.uint64(b) * np.uint64(0x632BE59BD9B4E019)
            acc = np.zeros(3 + nv)
            for _ in range(per):
                h = T
                dx, dy, dz = -math.sqrt(1 - mu0 * mu0), 0.0, -mu0
                w = 1.0
                ncol = 0
                while True:
                    st, u = rng(st)
                    hn = h - math.log(u) * dz
                    if hn >= T:
                        acc[0] += w
                        break
                    if hn <= 0.0:
                        if ncol == 0:
                            acc[1] += w
                        else:
                            acc[2] += w
                        break
                    h = hn
                    ncol += 1
                    w *= ssa
                    for k in range(nv):
                        vz = views[k, 2]
                        path = (T - h) / vz if vz > 0 else h / (-vz)
                        if path < 40.0:
                            c = dx * views[k, 0] + dy * views[k, 1] + dz * vz
                            th = math.acos(min(1.0, max(-1.0, c))) / dth
                            i = min(int(th), p_tab.shape[0] - 2)
                            f = th - i
                            p = p_tab[i] * (1 - f) + p_tab[i + 1] * f
                            acc[3 + k] += w * p * math.exp(-path) / abs(vz)
                    st, u = rng(st)
                    x = u * nic
                    i = min(int(x), nic - 1)
                    th = inv_cdf[i] + (inv_cdf[i + 1] - inv_cdf[i]) * (x - i)
                    st, u = rng(st)
                    ph = 2 * math.pi * u
                    ct, stt = math.cos(th), math.sin(th)
                    cp, sp = math.cos(ph), math.sin(ph)
                    if abs(dz) > 0.99999:
                        sgn = 1.0 if dz > 0 else -1.0
                        dx, dy, dz = stt * cp, stt * sp, sgn * ct
                    else:
                        den = math.sqrt(1 - dz * dz)
                        ndx = stt * (dx * dz * cp - dy * sp) / den + dx * ct
                        ndy = stt * (dy * dz * cp + dx * sp) / den + dy * ct
                        ndz = -stt * cp * den + dz * ct
                        nn = math.sqrt(ndx * ndx + ndy * ndy + ndz * ndz)
                        dx, dy, dz = ndx / nn, ndy / nn, ndz / nn
            out[b] = acc
        return out

    return mc


def mc_phase_tables(r, w):
    """Fine phase table and inverse CDF from libRadtran's phase function (the same optical
    properties DISORT gets), log-linear between libRadtran's angles."""
    m = load_mie(r)
    i = wl_index(m, w)
    th, ph = m["theta"][i], m["phase"][i]
    fine = np.linspace(0, 180, 180_001)
    p = np.exp(np.interp(fine, th, np.log(ph)))
    p /= integ_sphere(fine, p)
    t = np.radians(fine)
    pdf = 2 * math.pi * p * np.sin(t)
    cdf = np.concatenate([[0], np.cumsum(0.5 * (pdf[1:] + pdf[:-1]) * np.diff(t))])
    cdf /= cdf[-1]
    u = np.linspace(0, 1, 1 << 20)
    inv = np.interp(u, cdf, t)
    return p, inv, math.radians(fine[1] - fine[0]), float(m["ssa"][i])


def mc_views(sza):
    views, meta = [], []
    for side in ("reflected", "transmitted"):
        for v in VZA:
            for raz in RAZ:
                if v == 0.0 and raz != 0.0:
                    continue
                tv, dp = math.radians(v), math.radians(raz)
                umu = math.cos(tv) if side == "reflected" else -math.cos(tv)
                # propagation direction = minus the view vector; the view points towards the sun azimuth at raz 0
                views.append([-math.sin(tv) * math.cos(dp), -math.sin(tv) * math.sin(dp), umu])
                meta.append(dict(side=side, vza=v, raz=raz, scat_angle=scat_angle_deg(sza, v, raz, side == "transmitted")))
    return np.array(views), meta


def stage_mc():
    MC_DIR.mkdir(parents=True, exist_ok=True)
    mc = _mc_kernel()
    for r, tau, sza, n in MC_CASES:
        name = f"{rtag(r)}_tau{tau:05.1f}_sza{sza:02.0f}_wl550"
        out = MC_DIR / f"{name}.json"
        if out.exists():
            print(f"{name} exists")
            continue
        p, inv, dth, ssa = mc_phase_tables(r, 550.0)
        views, meta = mc_views(sza)
        mu0 = math.cos(math.radians(sza))
        nb = 64
        t0 = time.time()
        sums = mc(tau, mu0, ssa, inv, p, dth, views, n, nb, MC_SEED)
        per = n // nb
        est = sums / per  # per-batch means
        est[:, 3:] *= mu0  # radiance / F0
        mean, se = est.mean(axis=0), est.std(axis=0, ddof=1) / math.sqrt(nb)
        res = dict(r_eff_um=r, tau550=tau, sza=sza, wavelength_nm=550.0, photons=per * nb, seed=MC_SEED,
                   seconds=round(time.time() - t0, 1),
                   R_flux=[mean[0], se[0]], T_dir=[mean[1], se[1]], T_dif=[mean[2], se[2]],
                   radiance=[dict(m, L=[mean[3 + k], se[3 + k]]) for k, m in enumerate(meta)])
        out.write_text(json.dumps(res, indent=1))
        print(f"{name}: {res['seconds']} s, R {mean[0]:.5f} +- {se[0]:.5f}", flush=True)


# ---- stage 5: assemble golden tables -----------------------------------------------------------


def load_runs():
    return {case_name(c): json.loads((RUN_DIR / f"{case_name(c)}.json").read_text()) for c in case_list()}


def sig(x, n=5):
    return float(f"{x:.{n}g}")


def stage_assemble():
    OUT.mkdir(parents=True, exist_ok=True)
    runs = load_runs()
    wl = runs[case_name(case_list()[0])]["wl_nm"]
    meta = dict(
        source="libRadtran 2.0.6 uvspec, DISORT (rte_solver disort), 32 streams, plane-parallel; atmosphere case pseudo-spherical",
        task="clouds-0002", generator="layers/clouds/tools/reference/slab_ref.py",
        cloud=f"homogeneous water slab {CLOUD_BOTTOM_KM} to {CLOUD_TOP_KM} km, gamma size distribution alpha {GAMMA_ALPHA} "
              "(effective variance 0.1), Mie from libRadtran mie (MIEV0, refrac water), all Legendre moments via wc_file moments, "
              "disort_intcor moments (except the 'aerosol' atmosphere case: disort_intcor off)",
        tau="optical depth at 550 nm; other wavelengths scaled by the Mie extinction ratio",
        pure_cases="Rayleigh, gas absorption and aerosol off, black ground (albedo 0)",
        atmo_case="AFGL mid-latitude summer cut at 1.3 km (Salt Lake Valley floor), Rayleigh, O3/NO2 cross-sections, "
                  "ground albedo 0.3 (atmosphere-0002 inputs); 'aerosol' adds OPAC continental clean (AOD 0.082) and runs without "
                  "DISORT intensity correction (libRadtran refuses moment-based correction with OPAC tables), so its radiances are "
                  "less accurate than its fluxes; cloud 2 to 3 km above sea level; "
                  "R_flux and L_reflected at the cloud top, toa block at the top of the atmosphere, all / (mu0 F0_toa)",
        normalisation="F0 = 1 at every wavelength (flat source). R_flux = upward flux at cloud top / (mu0 F0); "
                      "T_dir, T_dif = direct and diffuse downward flux at cloud base / (mu0 F0); L = radiance / F0 in 1/sr, "
                      "diffuse only (the direct beam is a delta and not included). BRF = pi L / mu0.",
        geometry="vza = view zenith angle of the sensor (0 = looking straight down at the top for reflected, straight up from "
                 "below for transmitted). raz = libRadtran phi - phi0: 0 means the sensor looks towards the sun's azimuth "
                 "(forward-scattering side). scat_angle_deg[side][vza][raz] gives the single-scattering angle of each entry.",
        index_order="L_reflected[vza][raz][wl], L_transmitted[vza][raz][wl]",
    )
    out = dict(meta=meta, wl_nm=wl, radii_um=RADII, tau550=TAUS, sza_deg=SZAS, vza_deg=VZA, raz_deg=RAZ, cases=[])
    for c in case_list():
        rr = runs[case_name(c)]
        e = dict(r_eff_um=c["r"], tau550=c["tau"], sza_deg=c["sza"], atmosphere=c["atmo"],
                 scat_angle_deg={s: [[round(scat_angle_deg(c["sza"], v, a, s == "transmitted"), 3) for a in RAZ] for v in VZA]
                                 for s in ("reflected", "transmitted")})
        for k in ("R_flux", "T_dir", "T_dif"):
            e[k] = [sig(x) for x in rr[k]]
        for k in ("L_reflected", "L_transmitted"):
            e[k] = [[[sig(x) for x in rr[k][i][j]] for j in range(len(RAZ))] for i in range(len(VZA))]
        if c["atmo"]:
            e["toa"] = dict(R_flux=[sig(x) for x in rr["toa"]["R_flux"]],
                            L_up=[[[sig(x) for x in rr["toa"]["L_up"][i][j]] for j in range(len(RAZ))] for i in range(len(VZA))])
            e["ground"] = dict(E_dir=[sig(x) for x in rr["ground"]["E_dir"]], E_dif=[sig(x) for x in rr["ground"]["E_dif"]])
        out["cases"].append(e)
    (OUT / "slab_disort.json").write_text(json.dumps(out, separators=(",", ":")))

    # flat CSV at the three engine wavelengths, pure cases: one row per (case, quantity, direction)
    rows = ["r_eff_um,tau550,sza_deg,quantity,vza_deg,raz_deg,scat_angle_deg,v680,v550,v440"]
    iw = [wl.index(w) for w in WL_RGB]
    for e in out["cases"]:
        if e["atmosphere"]:
            continue
        base = f"{e['r_eff_um']},{e['tau550']},{e['sza_deg']}"
        for k in ("R_flux", "T_dir", "T_dif"):
            rows.append(f"{base},{k},,,," + ",".join(str(e[k][i]) for i in iw))
        for k, s in (("L_reflected", "reflected"), ("L_transmitted", "transmitted")):
            for i, v in enumerate(VZA):
                for j, a in enumerate(RAZ):
                    rows.append(f"{base},{k},{v},{a},{e['scat_angle_deg'][s][i][j]}," + ",".join(str(e[k][i][j][q]) for q in iw))
    (OUT / "slab_disort_rgb.csv").write_text("\n".join(rows) + "\n")

    # Mie phase tables and J&dE fits
    summ = json.loads((PHASE_DIR / "summary.json").read_text())
    ph = dict(meta=dict(
        source="independent BHMIE (numba, layers/clouds/tools/reference/slab_ref.py) for the same gamma distribution "
               "(alpha 7, 0.2 um to 5 r_eff, size-parameter step 0.05) and libRadtran's water refractive index; "
               "cross-checked against libRadtran mie (MIEV0)",
        phase="p(theta) in 1/sr, integral over the sphere = 1, unpolarised (P11 / 4 pi)",
        jde="Jendersie and d'Eon 2023: p = (1 - w_d) HG(g_hg) + w_d Draine(g_d, alpha). 'published' = their closed-form fits "
            "at diameter d = 2 r_eff; 'fitted' = least squares in log p, uniform in theta, on this table",
        err="log10_rms / log10_max: log10(p_fit / p_mie) over theta 0 to 180 deg uniform; misplaced_energy = "
            "0.5 * integral |p_fit - p_mie| dOmega (fraction of scattered energy sent to the wrong angles)"),
        theta_deg=THETA.tolist(), tables={})
    for key, s in summ.items():
        p = np.load(PHASE_DIR / f"{key}.npy")
        ph["tables"][key] = dict(s, p=[sig(x, 6) for x in p])
    ph["spectral_libradtran"] = {}
    for r in RADII:
        m = load_mie(r)
        ph["spectral_libradtran"][rtag(r)] = dict(wl_nm=m["wl"].tolist(), g=[sig(x, 6) for x in m["gg"]],
                                                   ssa=[sig(x, 9) for x in m["ssa"]],
                                                   ext_per_lwc_km_g_m3=[sig(x, 6) for x in m["ext"]])
    (OUT / "mie_phase.json").write_text(json.dumps(ph, separators=(",", ":")))

    # MC cross-check
    mcres = []
    i550 = wl.index(550.0)
    for r, tau, sza, n in MC_CASES:
        f = MC_DIR / f"{rtag(r)}_tau{tau:05.1f}_sza{sza:02.0f}_wl550.json"
        if not f.exists():
            continue
        mcr = json.loads(f.read_text())
        rr = runs[case_name(dict(r=r, tau=tau, sza=sza, atmo=False))]
        cmp = []
        for k in ("R_flux", "T_dir", "T_dif"):
            d = rr[k][i550]
            cmp.append(dict(quantity=k, disort=d, mc=mcr[k][0], mc_se=mcr[k][1], rel_diff=(mcr[k][0] - d) / d if d > 1e-9 else None))
        for v in mcr["radiance"]:
            key = "L_reflected" if v["side"] == "reflected" else "L_transmitted"
            d = rr[key][VZA.index(v["vza"])][RAZ.index(v["raz"])][i550]
            cmp.append(dict(quantity=key, vza=v["vza"], raz=v["raz"], scat_angle=v["scat_angle"], disort=d, mc=v["L"][0],
                            mc_se=v["L"][1], rel_diff=(v["L"][0] - d) / d))
        mcres.append(dict(case=dict(r_eff_um=r, tau550=tau, sza_deg=sza, wl_nm=550.0, photons=mcr["photons"],
                                    seconds=mcr["seconds"]), compare=cmp))
    (OUT / "mc_crosscheck.json").write_text(json.dumps(mcres, indent=1))
    for f in ("slab_disort.json", "slab_disort_rgb.csv", "mie_phase.json", "mc_crosscheck.json"):
        print(f, (OUT / f).stat().st_size, "bytes")


# ---- stage 6: figures ----------------------------------------------------------------------------


def stage_plot():
    import matplotlib

    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    GALLERY.mkdir(parents=True, exist_ok=True)
    sd = json.loads((OUT / "slab_disort.json").read_text())
    wl = sd["wl_nm"]
    i550 = wl.index(550.0)
    fig, ax = plt.subplots(1, 3, figsize=(15, 4.6))
    cols = {0.0: "tab:blue", 30.0: "tab:green", 60.0: "tab:red"}
    for z in SZAS:
        mu0 = math.cos(math.radians(z))
        for r, ls in zip(RADII, [":", "-", "--"]):
            es = [e for e in sd["cases"] if not e["atmosphere"] and e["sza_deg"] == z and e["r_eff_um"] == r]
            t = [e["tau550"] for e in es]
            lab = f"sun zenith {z:.0f} deg" if r == 10.0 else None
            ax[0].plot(t, [e["R_flux"][i550] for e in es], ls, color=cols[z], label=lab)
            ax[0].plot(t, [e["T_dir"][i550] + e["T_dif"][i550] for e in es], ls, color=cols[z], alpha=0.45)
            ax[1].plot(t, [math.pi * e["L_reflected"][0][0][i550] / mu0 for e in es], ls, color=cols[z], label=lab)
            ax[2].plot(t, [math.pi * e["L_transmitted"][1][4][i550] / mu0 for e in es], ls, color=cols[z], label=lab)
    tt = np.geomspace(1, 128, 50)
    ax[0].plot(tt, 0.137 * tt / (2 + 0.137 * tt), "k-.", lw=1, label="two-stream R, g 0.863")
    for a, t in zip(ax, ["flux reflectance (strong) and total transmittance (faded)", "nadir reflected BRF, pi L / mu0",
                         "transmitted, view 10 deg off zenith, pi L / mu0"]):
        a.set_xscale("log"); a.set_xlabel("optical depth at 550 nm"); a.set_title(t, fontsize=10); a.grid(alpha=0.3)
    ax[0].legend(fontsize=8); ax[2].legend(fontsize=8)
    fig.suptitle("libRadtran DISORT 32-stream water-cloud slabs at 550 nm; r_eff 8.5 (dotted), 10 (solid), 11.8 um (dashed)", fontsize=11)
    fig.tight_layout()
    fig.savefig(GALLERY / "310-cloudref-slab-curves.png", dpi=90)
    plt.close(fig)

    ph = json.loads((OUT / "mie_phase.json").read_text())
    th = np.array(ph["theta_deg"])
    mu = np.cos(np.radians(th))
    fig, ax = plt.subplots(1, 2, figsize=(14, 4.8))
    for key, c in zip(["r08.5_wl550", "r10.0_wl550", "r11.8_wl550"], ["tab:orange", "k", "tab:purple"]):
        t = ph["tables"][key]
        for a in ax:
            a.plot(th, t["p"], color=c, lw=1.2, label=f"Mie r_eff {t['r_eff_um']} um, g {t['g']:.3f}")
        if key == "r10.0_wl550":
            for nm, ls in (("jde_published", "--"), ("jde_fitted", ":")):
                pr = t[nm]["params"]
                for a in ax:
                    a.plot(th, jde(mu, pr["g_hg"], pr["g_d"], pr["alpha"], pr["w_d"]), ls, color="tab:red",
                           label=f"J&dE {nm.split('_')[1]} (r 10): misplaced energy {t[nm]['err']['misplaced_energy']:.3f}")
    for t in ("r10.0_wl440", "r10.0_wl680"):
        ax[1].plot(th, ph["tables"][t]["p"], lw=0.8, alpha=0.7, color="tab:blue" if "440" in t else "tab:red",
                   label=f"Mie r 10 at {t[-3:]} nm")
    ax[0].set_xlim(0, 20); ax[1].set_xlim(100, 180); ax[1].set_ylim(3e-3, 0.3)
    for a in ax:
        a.set_yscale("log"); a.set_xlabel("scattering angle (deg)"); a.set_ylabel("p (1/sr)"); a.grid(alpha=0.3); a.legend(fontsize=7)
    ax[0].set_title("forward peak (silver lining), 550 nm", fontsize=10)
    ax[1].set_title("cloudbow (~140 deg) and glory (180 deg)", fontsize=10)
    fig.tight_layout()
    fig.savefig(GALLERY / "310-cloudref-mie-phase.png", dpi=90)
    plt.close(fig)
    print("figures written")


STAGES = {"mie": stage_mie, "phase": stage_phase, "run": stage_run, "mc": stage_mc, "assemble": stage_assemble, "plot": stage_plot}

if __name__ == "__main__":
    which = sys.argv[1] if len(sys.argv) > 1 else "all"
    order = list(STAGES) if which == "all" else [which]
    for s in order:
        print(f"== {s}", flush=True)
        STAGES[s]()
