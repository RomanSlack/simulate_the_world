#!/usr/bin/env python3
"""libRadtran reference tables for the atmosphere layer (task atmosphere-0002).

Offline only: libRadtran (GPL) is run as an external program, never linked.

    python3 libradtran_ref.py prep      # write solar, atmosphere and aerosol inputs
    python3 libradtran_ref.py run       # run every case not yet on disk (resumable)
    python3 libradtran_ref.py assemble  # spectral -> Rec.709 tables in bench/refs/public/atmosphere
    python3 libradtran_ref.py all

Environment:
    STW_LIBRADTRAN  libRadtran 2.0.6 tree (default /data/stw/tools/libradtran/libRadtran-2.0.6)
    STW_DATA        data root (default /data/stw); work files go to $STW_DATA/refs/atmosphere
    STW_JOBS        parallel uvspec processes (default 6)

Every case writes its own JSON under $STW_DATA/refs/atmosphere/runs/ the moment it
finishes, so an interrupted run resumes where it stopped (AGENTS.md: save as you go).

Reference atmosphere (the decisions are argued in layers/atmosphere/README.md):
- Gases: AFGL mid-latitude summer (afglms), cut at the valley floor (1.3 km) for the
  sky-dome scene; full profile from sea level for the limb scene.
- Aerosol: OPAC "continental clean" (Hess et al. 1998, BAMS 79), mass profile shifted
  so it starts at the local ground, column AOD at 550 nm = 0.082 (OPAC Table 3:
  0.064 boundary-layer type + 0.013 free troposphere + 0.005 stratosphere).
- Lambertian ground albedo 0.3; Earth-Sun distance 1 AU; molecular absorption by
  cross-sections only (`mol_abs_param crs`: Rayleigh, O3, NO2; O2 and H2O lines are
  ignored, they sit where the CIE y-bar weight is < 0.2%).
- Wavelengths 380 to 780 nm every 5 nm; the Kurucz 1 nm solar spectrum is averaged
  over each 5 nm band so the 5 nm samples are band means, not aliased line samples.
- DISORT 16 streams, pseudo-spherical, for sun elevations >= 2 deg (2 deg is a
  cross-check against MYSTIC). MYSTIC 1D spherical, fixed seed, for -4 and 2 deg and
  for the 400 km limb, and for the low rows (view zenith 45 to 89.5 deg) at sun 5 and
  15 deg (atmosphere-0009: checks DISORT's plane-parallel diffuse field near the horizon).
"""

import json
import math
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor, as_completed
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[3]
OUT = REPO / "bench/refs/public/atmosphere"
LRT = Path(os.environ.get("STW_LIBRADTRAN", "/data/stw/tools/libradtran/libRadtran-2.0.6"))
WORK = Path(os.environ.get("STW_DATA", "/data/stw")) / "refs/atmosphere"
UVSPEC = LRT / "bin/uvspec"
JOBS = int(os.environ.get("STW_JOBS", "6"))

SITE_ALT_KM = 1.3  # Salt Lake Valley floor, observer at 40.70 N 111.96 W
AOD550 = 0.082
ALBEDO = 0.3
WL = np.arange(380, 781, 5)
SUN_ELEV = [-4, 2, 5, 15, 30, 60]
DISORT_ELEV = [2, 5, 15, 30, 60]
MYSTIC_ELEV = [-4, 2]
VZA = [float(z) for z in range(0, 90, 5)] + [89.5]  # umu must not be 0: horizon row at 89.5 deg
RAZ = [float(a) for a in range(0, 181, 15)]  # relative azimuth, 0 = towards the sun
# Photons per direction, total over all wavelengths: uvspec spreads mc_photons over the
# 41 internal wavelengths. Single-wavelength noise at 550 nm, view zenith 45 deg,
# relative azimuth 90 deg (4 seeds): sun -4 deg 6.6% at 1e5 photons, 1.2% at 1e6;
# sun +2 deg 0.5% at 1e5. The real noise of these tables is measured by repeating a
# subset with another seed (NOISE cases) and reported in the assembled tables.
MYSTIC_PHOTONS = {-4: 4_000_000, 2: 1_000_000, 5: 1_000_000, 15: 1_000_000, "limb": 1_000_000}
# Horizon rows at daylight sun elevations (atmosphere-0009), stored as `mystic_horizon`.
MYSTIC_HORIZON_ELEV = [5, 15]
MYSTIC_HORIZON_VZA = [45.0, 60.0, 70.0, 75.0, 80.0, 85.0, 89.5]
MYSTIC_GRID_NM = 10  # MYSTIC internal grid; uvspec interpolates L/E0 to the 5 nm solar grid
MYSTIC_SEED = 20261210

# Limb scene: camera at 400 km above sea level; vertical cut through the limb.
LIMB_CAMERA_KM = 400.0
LIMB_TANGENT_KM = [float(h) for h in range(0, 101, 4)]
LIMB_SUN_ELEV_AT_TANGENT0 = 20.0  # sun elevation at the 0 km tangent point
LIMB_RAZ_AT_TANGENT0 = 90.0  # look direction 90 deg in azimuth from the sun (side-lit limb)
EARTH_RADIUS_KM = 6370.0  # libRadtran default
TOA_KM = 120.0  # top of afglms


# ---------------------------------------------------------------- inputs

def prep():
    WORK.mkdir(parents=True, exist_ok=True)
    (WORK / "runs").mkdir(exist_ok=True)
    # Solar spectrum: Kurucz, 1 nm means in mW m-2 nm-1, averaged over 5 nm bands.
    k = np.loadtxt(LRT / "data/solar_flux/kurudz_1.0nm.dat")
    lines = ["# Kurucz 1 nm solar spectrum (libRadtran kurudz_1.0nm.dat) averaged over [l-2.5, l+2.5] nm",
             "# wavelength(nm) irradiance(mW m-2 nm-1)"]
    for w in WL:
        m = (k[:, 0] >= w - 2.5) & (k[:, 0] < w + 2.5)
        lines.append(f"{w:.1f} {k[m, 1].mean():.6f}")
    (WORK / "solar_kurucz_5nm.dat").write_text("\n".join(lines) + "\n")

    # Gas profile cut at the valley floor (what uvspec's `altitude` does; MYSTIC lacks it).
    a = np.loadtxt(LRT / "data/atmmod/afglms.dat")  # descending z
    z = a[::-1, 0]
    cut = []
    for col in range(a.shape[1]):
        v = a[::-1, col]
        if col == 0:
            cut.append(SITE_ALT_KM)
        elif col == 2:  # temperature: linear
            cut.append(np.interp(SITE_ALT_KM, z, v))
        else:  # pressure and number densities: log-linear
            cut.append(math.exp(np.interp(SITE_ALT_KM, z, np.log(v))))
    rows = [r for r in a if r[0] > SITE_ALT_KM] + [np.array(cut)]
    hdr = ("# afglms cut at %.3f km (log-linear in p and densities, linear in T)\n"
           "#     z(km)      p(mb)        T(K)    air(cm-3)    o3(cm-3)     o2(cm-3)    h2o(cm-3)    co2(cm-3)     no2(cm-3)\n"
           % SITE_ALT_KM)
    body = "".join("%11.3f %11.5f %11.3f" % tuple(r[:3]) + "".join(" %12.6E" % x for x in r[3:]) + "\n" for r in rows)
    (WORK / "afglms_cut_1300m.dat").write_text(hdr + body)

    # OPAC continental clean, scaled so its column AOD at 550 nm is AOD550. uvspec places
    # aerosol profiles relative to the model surface (the bottom of the atmosphere file),
    # so the same file starts at the valley floor for the dome and at sea level for the
    # limb: aerosol height is measured from the local ground in both. Scaling the mass
    # densities is exact (optical depth is linear in them). uvspec's own
    # aerosol_set_tau_at_wvl cannot be used: it looks up the surface altitude in the
    # aerosol grid by exact float equality, which fails for a cut atmosphere file.
    src = LRT / "data/aerosol/OPAC/standard_aerosol_files/continental_clean.dat"
    rows = [l.split() for l in src.read_text().splitlines() if l.strip() and not l.startswith("#")]
    for name, site in (("continental_clean_site.dat", True), ("continental_clean_sealevel.dat", False)):
        def write(scale):
            out = [f"# OPAC continental_clean (libRadtran), z above the model surface, mass densities x {scale:.6f}",
                   "# z(km) inso waso soot suso (g m-3)"]
            for f in rows:
                out.append(" ".join([f[0]] + [f"{float(x) * scale:.6e}" for x in f[1:]]))
            (WORK / name).write_text("\n".join(out) + "\n")
        write(1.0)
        tau = aod550(site)
        write(AOD550 / tau)
        check = aod550(site)
        print(f"prep: {name}: native AOD550 {tau:.5f}, scaled x {AOD550 / tau:.5f}, check {check:.5f}")
    print("prep: inputs in", WORK)


def common_lines(site: bool):
    """uvspec lines shared by every case. `site`: valley-floor atmosphere, else sea level."""
    atm = WORK / "afglms_cut_1300m.dat" if site else LRT / "data/atmmod/afglms.dat"
    aer = WORK / ("continental_clean_site.dat" if site else "continental_clean_sealevel.dat")
    return [
        f"data_files_path {LRT}/data/",
        f"atmosphere_file {atm}",
        f"source solar {WORK / 'solar_kurucz_5nm.dat'} per_nm",
        f"wavelength {WL[0]:.1f} {WL[-1]:.1f}",
        "mol_abs_param crs",
        "aerosol_default",  # required by uvspec_check; the species file below replaces its profile
        f"aerosol_species_file {aer} inso waso soot suso",
        f"albedo {ALBEDO}",
    ]


def aod550(site: bool) -> float:
    """Column aerosol optical depth at 550 nm from the direct beam at the zenith sun."""
    edir = []
    for aerosol in (True, False):
        lines = [l for l in common_lines(site) if aerosol or not l.startswith("aerosol")]
        lines = [l if not l.startswith("wavelength") else "wavelength 550.0 550.0" for l in lines]
        lines += ["sza 0", "rte_solver disort", "number_of_streams 4", "output_user lambda edir"]
        with tempfile.TemporaryDirectory(dir=WORK) as tmp:
            _, out = run_uvspec(lines, tmp)
        edir.append(float(out.split()[1]))
    return math.log(edir[1] / edir[0])


# ---------------------------------------------------------------- cases

def cases():
    out = []
    for e in DISORT_ELEV:
        out.append({"id": f"dome_disort_e{e:+03d}", "kind": "dome_disort", "elev": e})
    for e in MYSTIC_ELEV:
        for vza in VZA:
            for raz in RAZ:
                if vza == 0 and raz > 0:
                    continue  # zenith: azimuth is degenerate
                out.append({"id": f"dome_mystic_e{e:+03d}_z{vza:04.1f}_a{raz:05.1f}", "kind": "dome_mystic",
                            "elev": e, "vza": vza, "raz": raz})
    for e in MYSTIC_HORIZON_ELEV:
        for vza in MYSTIC_HORIZON_VZA:
            for raz in RAZ:
                out.append({"id": f"dome_mystic_e{e:+03d}_z{vza:04.1f}_a{raz:05.1f}", "kind": "dome_mystic",
                            "elev": e, "vza": vza, "raz": raz})
    for h in LIMB_TANGENT_KM:
        out.append({"id": f"limb_t{h:05.1f}", "kind": "limb", "tangent_km": h})
    # Noise probes: the same geometry with another seed.
    for e in MYSTIC_ELEV:
        for vza in (30.0, 60.0, 85.0):
            for raz in (0.0, 90.0, 180.0):
                out.append({"id": f"noise_mystic_e{e:+03d}_z{vza:04.1f}_a{raz:05.1f}", "kind": "dome_mystic",
                            "elev": e, "vza": vza, "raz": raz, "seed": MYSTIC_SEED + 1})
    for h in (0.0, 20.0, 40.0, 60.0, 80.0):
        out.append({"id": f"noise_limb_t{h:05.1f}", "kind": "limb", "tangent_km": h, "seed": MYSTIC_SEED + 1})
    return out


def limb_geometry(tangent_km):
    """Local sensor geometry where the camera ray for tangent height h enters the model top.

    Camera C at 400 km over the point P0 on the sphere. All rays lie in one vertical plane
    through C; the ray to tangent height h leaves C at nadir angle asin((R+h)/(R+400)).
    The sun is fixed in space: elevation LIMB_SUN_ELEV_AT_TANGENT0 at the h = 0 tangent point,
    with azimuth (seen from that point) LIMB_RAZ_AT_TANGENT0 from the look direction.
    Returns (umu, phi, sza, phi0) at the ray's entry point into the 120 km shell, which is
    where MYSTIC's sensor (zout = TOA) sits, and the entry-point position for the engine.
    """
    R = EARTH_RADIUS_KM
    rc, rt = R + LIMB_CAMERA_KM, R + TOA_KM
    c = np.array([0.0, 0.0, rc])

    def ray_dir(h):
        s = (R + h) / rc
        nadir = math.asin(s)  # angle from -z
        return np.array([math.sin(nadir), 0.0, -math.cos(nadir)])  # plane y = 0, towards +x

    def tangent_point(h):
        d = ray_dir(h)
        t = -np.dot(c, d)
        return c + t * d

    # Sun direction from the h = 0 tangent point geometry.
    p0 = tangent_point(0.0)
    up0 = p0 / np.linalg.norm(p0)
    look0 = ray_dir(0.0)  # horizontal at the tangent point
    side0 = np.cross(up0, look0)
    e = math.radians(LIMB_SUN_ELEV_AT_TANGENT0)
    a = math.radians(LIMB_RAZ_AT_TANGENT0)
    sun = math.cos(e) * (math.cos(a) * look0 + math.sin(a) * side0) + math.sin(e) * up0
    sun /= np.linalg.norm(sun)

    d = ray_dir(tangent_km)
    b = np.dot(c, d)
    t = -b - math.sqrt(b * b - (rc * rc - rt * rt))  # first intersection with the 120 km shell
    p = c + t * d
    up = p / np.linalg.norm(p)
    umu = -float(np.dot(d, up))  # libRadtran: umu > 0 is upwelling radiance (sensor looking down)
    sza = math.degrees(math.acos(float(np.dot(sun, up))))
    # Relative azimuth between the horizontal parts of the look and sun directions.
    dh = d - np.dot(d, up) * up
    sh = sun - np.dot(sun, up) * up
    dh /= np.linalg.norm(dh)
    sh /= np.linalg.norm(sh)
    cosaz = float(np.clip(np.dot(dh, sh), -1, 1))
    raz = math.degrees(math.acos(cosaz))
    return {"umu": umu, "raz": raz, "sza": sza, "entry_km": p.tolist(), "dir": d.tolist(),
            "sun": sun.tolist(), "camera_km": c.tolist()}


def run_uvspec(lines, cwd):
    inp = "\n".join(lines) + "\nquiet\n"
    r = subprocess.run([str(UVSPEC)], input=inp, capture_output=True, text=True, cwd=cwd)
    if r.returncode != 0:
        raise RuntimeError(f"uvspec failed: {r.stderr[-2000:]}")
    return inp, r.stdout


def parse_disort(stdout, n_umu, n_phi):
    """Blocks per wavelength: header line, phi line, then n_umu rows (umu u0u uu...)."""
    tok = stdout.split("\n")
    rows = [l.split() for l in tok if l.strip()]
    per = 2 + n_umu
    assert len(rows) == per * len(WL), (len(rows), per * len(WL))
    edir, edn, rad = [], [], []
    for i in range(len(WL)):
        h = [float(x) for x in rows[i * per]]
        edir.append(h[1])
        edn.append(h[2])
        block = [[float(x) for x in rows[i * per + 2 + k][2:2 + n_phi]] for k in range(n_umu)]
        rad.append(block)
    return np.array(edir), np.array(edn), np.array(rad)  # rad[wl][umu][phi], mW m-2 nm-1 sr-1


def parse_mystic_one(tmp):
    """mc.rad.spc rows: lambda ix iy iz radiance (calibrated, mW m-2 nm-1 sr-1)."""
    rows = [l.split() for l in (Path(tmp) / "mc.rad.spc").read_text().splitlines() if l.strip()]
    assert len(rows) == len(WL), (len(rows), len(WL))
    assert np.allclose([float(r[0]) for r in rows], WL)
    return np.array([float(r[4]) for r in rows])


def mystic_lines(photons, seed=MYSTIC_SEED):
    grid = WORK / f"wlgrid_{MYSTIC_GRID_NM}nm.dat"
    if not grid.exists():
        grid.write_text("".join(f"{w:.1f}\n" for w in range(int(WL[0]), int(WL[-1]) + 1, MYSTIC_GRID_NM)))
    return ["rte_solver montecarlo", "mc_spherical 1D", "mc_vroom on", f"mc_photons {photons}",
            f"mc_randomseed {seed}", f"wavelength_grid_file {grid}"]


def run_case(c):
    dst = WORK / "runs" / f"{c['id']}.json"
    if dst.exists():
        return c["id"], "cached"
    with tempfile.TemporaryDirectory(dir=WORK / "runs") as tmp:
        if c["kind"] == "dome_disort":
            sza = 90.0 - c["elev"]
            lines = common_lines(True) + [
                f"sza {sza}", "phi0 0",
                "umu " + " ".join(f"{-math.cos(math.radians(z)):.8f}" for z in VZA),
                "phi " + " ".join(f"{a:.1f}" for a in RAZ),
                "zout sur", "rte_solver disort", "number_of_streams 16", "pseudospherical",
            ]
            inp, out = run_uvspec(lines, tmp)
            edir, edn, rad = parse_disort(out, len(VZA), len(RAZ))
            res = {"edir": edir.tolist(), "edn": edn.tolist(), "radiance": rad.tolist()}
        elif c["kind"] == "dome_mystic":
            sza = 90.0 - c["elev"]
            lines = common_lines(True) + [
                f"sza {sza}", "phi0 0", f"umu {-math.cos(math.radians(c['vza'])):.8f}", f"phi {c['raz']:.1f}",
                "zout sur",
            ] + mystic_lines(MYSTIC_PHOTONS[c["elev"]], c.get("seed", MYSTIC_SEED))
            inp, out = run_uvspec(lines, tmp)
            res = {"radiance": parse_mystic_one(tmp).tolist()}
        elif c["kind"] == "limb":
            g = limb_geometry(c["tangent_km"])
            lines = common_lines(False) + [
                f"sza {g['sza']:.6f}", "phi0 0", f"umu {g['umu']:.8f}", f"phi {g['raz']:.6f}",
                "zout toa",
            ] + mystic_lines(MYSTIC_PHOTONS["limb"], c.get("seed", MYSTIC_SEED))
            inp, out = run_uvspec(lines, tmp)
            res = {"radiance": parse_mystic_one(tmp).tolist(), "geometry": g}
        else:
            raise ValueError(c["kind"])
    res.update({"case": c, "uvspec_input": inp})
    tmpdst = dst.with_suffix(".tmp")
    tmpdst.write_text(json.dumps(res))
    tmpdst.rename(dst)
    return c["id"], "done"


def run(only=None):
    todo = [c for c in cases() if only is None or c["kind"] == only]
    todo = [c for c in todo if not (WORK / "runs" / f"{c['id']}.json").exists()]
    print(f"run: {len(todo)} cases to compute with {JOBS} jobs")
    done = 0
    with ProcessPoolExecutor(JOBS) as ex:
        futs = [ex.submit(run_case, c) for c in todo]
        for f in as_completed(futs):
            cid, st = f.result()
            done += 1
            if done % 50 == 0 or done == len(todo):
                print(f"  {done}/{len(todo)} ({cid} {st})", flush=True)


# ---------------------------------------------------------------- assemble

# XYZ -> linear Rec.709 / sRGB primaries, D65 white (IEC 61966-2-1).
XYZ_TO_709 = np.array([[3.2404542, -1.5371385, -0.4985314],
                       [-0.9692660, 1.8760108, 0.0415560],
                       [0.0556434, -0.2040259, 1.0572252]])


def cmf_5nm():
    p = OUT / "cie1931_2deg_5nm.csv"
    d = np.loadtxt(p, delimiter=",", comments="#")
    assert np.allclose(d[:, 0], WL)
    return d[:, 1:4]


def to_rgb(spec):
    """spec[..., wl] in mW m-2 nm-1 sr-1 -> XYZ and Rec.709 in W m-2 sr-1 (5 nm rectangle rule)."""
    cmf = cmf_5nm()
    xyz = np.tensordot(spec, cmf, axes=([-1], [0])) * 5.0 * 1e-3
    rgb = xyz @ XYZ_TO_709.T
    return xyz, rgb


def no_nan(x):
    """Strict JSON: missing MYSTIC cases (NaN) become null."""
    if isinstance(x, float) and x != x:
        return None
    if isinstance(x, list):
        return [no_nan(v) for v in x]
    if isinstance(x, dict):
        return {k: no_nan(v) for k, v in x.items()}
    return x


def assemble():
    OUT.mkdir(parents=True, exist_ok=True)
    runs = WORK / "runs"
    solar = np.loadtxt(WORK / "solar_kurucz_5nm.dat")[:, 1]
    _, sun_rgb = to_rgb(solar)  # W m-2 per channel, top of atmosphere, 1 AU
    meta = {
        "schema": "stw.atmosphere.ref/1",
        "generator": "layers/atmosphere/tools/reference/libradtran_ref.py",
        "libradtran": "2.0.6",
        "site": {"lat_deg": 40.70, "lon_deg": -111.96, "ground_altitude_m": SITE_ALT_KM * 1000},
        "atmosphere": "afglms", "aerosol": "OPAC continental_clean, ground-relative",
        "aod550": AOD550, "albedo": ALBEDO, "wavelengths_nm": WL.tolist(),
        "vza_deg": VZA, "raz_deg": RAZ, "raz_convention": "0 = towards the sun",
        "units": {"radiance_rgb": "W m-2 sr-1 per linear Rec.709 channel (CIE 1931 2 deg, 5 nm rectangle rule)",
                  "spectral_radiance": "mW m-2 nm-1 sr-1", "irradiance": "mW m-2 nm-1 (spectral), W m-2 (rgb)"},
        "solar_toa_rgb_w_m2": sun_rgb.tolist(),
        "solar_toa_spectral": solar.tolist(),
        "mystic_photons_per_wavelength": {str(k): v for k, v in MYSTIC_PHOTONS.items()},
        "mystic_internal_grid_nm": MYSTIC_GRID_NM, "mystic_seed": MYSTIC_SEED,
    }
    dome = {}
    spectral = {}
    for e in SUN_ELEV:
        entry = {}
        f = runs / f"dome_disort_e{e:+03d}.json"
        if f.exists():
            d = json.loads(f.read_text())
            rad = np.array(d["radiance"])  # wl, umu, phi
            spec = np.transpose(rad, (1, 2, 0))  # umu, phi, wl
            xyz, rgb = to_rgb(spec)
            edir = np.array(d["edir"])
            edn = np.array(d["edn"])
            entry["disort"] = {"rgb": np.round(rgb, 7).tolist(), "Y": np.round(xyz[..., 1], 7).tolist(),
                               "edir_rgb": to_rgb(edir)[1].tolist(), "edn_rgb": to_rgb(edn)[1].tolist(),
                               "edir_spectral": edir.tolist(), "edn_spectral": edn.tolist()}
            spectral[f"disort_e{e:+03d}"] = np.round(spec, 5).tolist()
            # Direct-beam transmittance from the valley floor to space, per wavelength.
            mu0 = math.cos(math.radians(90 - e))
            entry["disort"]["direct_transmittance_spectral"] = (edir / (solar * mu0)).tolist()
            # And per channel, as the engine defines it (ratio of CIE-weighted direct to TOA sun).
            entry["disort"]["direct_transmittance_rgb"] = (to_rgb(edir / mu0)[1] / sun_rgb).tolist()
        if e in MYSTIC_ELEV:
            grid = np.full((len(VZA), len(RAZ), len(WL)), np.nan)
            missing = 0
            for i, vza in enumerate(VZA):
                for j, raz in enumerate(RAZ):
                    rz = 0.0 if vza == 0 else raz
                    f = runs / f"dome_mystic_e{e:+03d}_z{vza:04.1f}_a{rz:05.1f}.json"
                    if f.exists():
                        grid[i, j] = json.loads(f.read_text())["radiance"]
                    else:
                        missing += 1
            if missing < grid.shape[0] * grid.shape[1]:
                xyz, rgb = to_rgb(grid)
                entry["mystic"] = {"rgb": np.round(rgb, 7).tolist(), "Y": np.round(xyz[..., 1], 7).tolist(),
                                   "missing": missing}
                spectral[f"mystic_e{e:+03d}"] = np.round(grid, 5).tolist()
        if e in MYSTIC_HORIZON_ELEV:
            grid = np.full((len(MYSTIC_HORIZON_VZA), len(RAZ), len(WL)), np.nan)
            for i, vza in enumerate(MYSTIC_HORIZON_VZA):
                for j, rz in enumerate(RAZ):
                    f = runs / f"dome_mystic_e{e:+03d}_z{vza:04.1f}_a{rz:05.1f}.json"
                    if f.exists():
                        grid[i, j] = json.loads(f.read_text())["radiance"]
            if not np.all(np.isnan(grid)):
                xyz, rgb = to_rgb(grid)
                entry["mystic_horizon"] = {"vza_deg": MYSTIC_HORIZON_VZA, "rgb": np.round(rgb, 7).tolist(),
                                           "Y": np.round(xyz[..., 1], 7).tolist()}
        dome[str(e)] = entry
    limb = []
    for h in LIMB_TANGENT_KM:
        f = runs / f"limb_t{h:05.1f}.json"
        if f.exists():
            d = json.loads(f.read_text())
            xyz, rgb = to_rgb(np.array(d["radiance"]))
            limb.append({"tangent_km": h, "rgb": rgb.tolist(), "Y": float(xyz[1]), "geometry": d["geometry"],
                         "spectral": np.round(d["radiance"], 5).tolist()})
    # MYSTIC noise: each probe repeats a table case with another seed. For two independent
    # runs the relative difference d has standard deviation sqrt(2) * sigma, so the per-case
    # relative noise is estimated as rms(d) / sqrt(2), on luminance Y and per channel.
    noise = {}
    for key, pairs in (
        *((f"dome_e{e:+03d}", [(f"dome_mystic_e{e:+03d}_z{z:04.1f}_a{a:05.1f}",
                                f"noise_mystic_e{e:+03d}_z{z:04.1f}_a{a:05.1f}")
                               for z in (30.0, 60.0, 85.0) for a in (0.0, 90.0, 180.0)]) for e in MYSTIC_ELEV),
        ("limb", [(f"limb_t{h:05.1f}", f"noise_limb_t{h:05.1f}") for h in (0.0, 20.0, 40.0, 60.0, 80.0)]),
    ):
        dy, drgb = [], []
        for a, b in pairs:
            fa, fb = runs / f"{a}.json", runs / f"{b}.json"
            if not (fa.exists() and fb.exists()):
                continue
            xa, ra = to_rgb(np.array(json.loads(fa.read_text())["radiance"]))
            xb, rb = to_rgb(np.array(json.loads(fb.read_text())["radiance"]))
            dy.append((xb[1] - xa[1]) / xa[1])
            drgb.append(((rb - ra) / ra).tolist())
        if dy:
            noise[key] = {"probes": len(dy), "rel_sigma_Y": float(np.sqrt(np.mean(np.square(dy)) / 2)),
                          "rel_sigma_rgb": np.sqrt(np.mean(np.square(drgb), axis=0) / 2).tolist(),
                          "max_abs_rel_diff_Y": float(np.max(np.abs(dy)))}
    meta["mystic_noise"] = noise
    meta["limb_scene"] = {"camera_altitude_km": LIMB_CAMERA_KM, "sun_elevation_at_tangent0_deg": LIMB_SUN_ELEV_AT_TANGENT0,
                          "look_azimuth_from_sun_at_tangent0_deg": LIMB_RAZ_AT_TANGENT0,
                          "earth_radius_km": EARTH_RADIUS_KM, "ground": "sea level, aerosol from sea level"}
    (OUT / "sky_dome_slc.json").write_text(json.dumps(no_nan({"meta": meta, "dome": dome}), allow_nan=False, separators=(",", ":")))
    (OUT / "sky_dome_slc_spectral.json").write_text(json.dumps({"meta": {"wavelengths_nm": WL.tolist(),
                                                                        "vza_deg": VZA, "raz_deg": RAZ},
                                                               "spectral": no_nan(spectral)}, allow_nan=False, separators=(",", ":")))
    (OUT / "limb_400km.json").write_text(json.dumps(no_nan({"meta": meta, "limb": limb}), allow_nan=False, separators=(",", ":")))
    # Exact inputs, one per case type, for the record (the full set is regenerated by `prep` + `run`).
    inputs = {}
    for c in cases():
        key = c["kind"] + ("" if c["kind"] != "dome_disort" else f"_e{c['elev']:+03d}")
        if key in inputs and c["kind"] != "dome_disort":
            continue
        f = runs / f"{c['id']}.json"
        if f.exists():
            inputs[key] = json.loads(f.read_text())["uvspec_input"]
    for k, v in inputs.items():
        (OUT / "uvspec_inputs").mkdir(exist_ok=True)
        (OUT / "uvspec_inputs" / f"{k}.inp").write_text(v.replace(str(WORK), "$WORK").replace(str(LRT), "$LIBRADTRAN"))
    sizes = {p.name: p.stat().st_size for p in OUT.glob("*.json")}
    print("assemble:", sizes)


def repro(ids):
    """Rerun finished cases under a temporary id and report whether the radiances are
    bit-identical to the stored run."""
    by_id = {c["id"]: c for c in cases()}
    for i in ids:
        c = dict(by_id[i], id=f"repro_{i}")
        run_case(c)
        a = json.loads((WORK / "runs" / f"{i}.json").read_text())
        f = WORK / "runs" / f"repro_{i}.json"
        b = json.loads(f.read_text())
        f.unlink()
        same = all(a[k] == b[k] for k in ("radiance", "edir", "edn") if k in a)
        print(json.dumps({"case": i, "bit_identical": same}))


if __name__ == "__main__":
    cmd = sys.argv[1] if len(sys.argv) > 1 else "all"
    if cmd == "repro":
        repro(sys.argv[2:])
        sys.exit(0)
    if cmd in ("prep", "all"):
        prep()
    if cmd in ("run", "all"):
        run(sys.argv[2] if len(sys.argv) > 2 and cmd == "run" else None)
    if cmd in ("assemble", "all"):
        assemble()
