#!/usr/bin/env python3
"""Independent path radiance (aerial in-scatter) in front of Mount Olympus for vv014,
from libRadtran. Offline, evaluation only (lighting-gi-0010).

    nice -n 19 python3 -I vv014_path_lrt.py run       # uvspec cases not yet on disk (resumable)
    python3 -I vv014_path_lrt.py report               # Rec.709 table -> $WORK/vv014_path.json

Setup reused from layers/atmosphere/tools/reference/libradtran_ref.py (afglms gases cut at
the local ground, OPAC continental clean mass profile from the local ground scaled to the
AOD, Kurucz 1 nm averaged to 5 nm, crs absorption, CIE 1931 2 deg to linear Rec.709),
with the ground at 1316 m, AOD550 0.050, Lambertian albedo 0.10 (as valley_ref.py).

Path radiance of a black target at distance d along an upward ray from A (plane-parallel):
    L_path(A->B) = L(A, dir) - T(A, B) L(B, dir)
L(z, dir): DISORT diffuse radiance at height z (one run, every level, so one layer grid);
T: exp(-dtau / sin(el)) with dtau between the levels from the direct beam of a zenith
sun with delta-M off (unscaled optical depth), same level list.
B's height: d sin(el) + d^2 cos^2(el) / (2 R) (curvature included, R 6371 km; the view
direction at B is taken unchanged, a 0.05 deg error at 5.6 km).
"""
import json
import math
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor
from datetime import datetime, timezone
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "layers/atmosphere/tools/reference"))
import libradtran_ref as lr  # noqa: E402

LAT, LON = 40.6646, -111.8356
GROUND_KM = 1.316
EYE_KM = 0.0017
UTC = datetime(2008, 6, 12, 0, 52, tzinfo=timezone.utc)
VIEW_AZ = 100.0
VIEW_EL = [9.9, 4.0]
SKY_TOP_EL = 18.0
DIST_KM = [3.0, 5.6]
AOD = 0.050
ALBEDO = 0.10
R_KM = 6371.0
WORK = Path(lr.WORK).parent / "valley-view/lrt/vv014_path"
ATM = "afglms_cut_1316m.dat"


def noaa_sun(t, lat, lon):
    """NOAA solar position (spreadsheet formulas): geometric elevation, refracted elevation,
    azimuth from north clockwise, degrees."""
    jd = t.timestamp() / 86400.0 + 2440587.5
    jc = (jd - 2451545.0) / 36525.0
    l0 = (280.46646 + jc * (36000.76983 + jc * 0.0003032)) % 360
    m = 357.52911 + jc * (35999.05029 - 0.0001537 * jc)
    e = 0.016708634 - jc * (0.000042037 + 0.0000001267 * jc)
    mr = math.radians(m)
    c = math.sin(mr) * (1.914602 - jc * (0.004817 + 0.000014 * jc)) + math.sin(2 * mr) * (0.019993 - 0.000101 * jc) + math.sin(3 * mr) * 0.000289
    true_long = l0 + c
    app_long = true_long - 0.00569 - 0.00478 * math.sin(math.radians(125.04 - 1934.136 * jc))
    eps0 = 23 + (26 + (21.448 - jc * (46.815 + jc * (0.00059 - jc * 0.001813))) / 60) / 60
    eps = eps0 + 0.00256 * math.cos(math.radians(125.04 - 1934.136 * jc))
    decl = math.degrees(math.asin(math.sin(math.radians(eps)) * math.sin(math.radians(app_long))))
    y = math.tan(math.radians(eps / 2)) ** 2
    l0r = math.radians(l0)
    eot = 4 * math.degrees(y * math.sin(2 * l0r) - 2 * e * math.sin(mr) + 4 * e * y * math.sin(mr) * math.cos(2 * l0r)
                           - 0.5 * y * y * math.sin(4 * l0r) - 1.25 * e * e * math.sin(2 * mr))
    minutes = t.hour * 60 + t.minute + t.second / 60
    tst = (minutes + eot + 4 * lon) % 1440
    ha = tst / 4 - 180 if tst / 4 >= 0 else tst / 4 + 180
    latr, dr, har = math.radians(lat), math.radians(decl), math.radians(ha)
    cz = math.sin(latr) * math.sin(dr) + math.cos(latr) * math.cos(dr) * math.cos(har)
    zen = math.degrees(math.acos(max(-1, min(1, cz))))
    el = 90 - zen
    te = math.tan(math.radians(el))
    if el > 5:
        refr = 58.1 / te - 0.07 / te ** 3 + 0.000086 / te ** 5
    elif el > -0.575:
        refr = 1735 + el * (-518.2 + el * (103.4 + el * (-12.79 + el * 0.711)))
    else:
        refr = -20.772 / te
    refr /= 3600
    az_num = math.sin(latr) * cz - math.sin(dr)
    az = math.degrees(math.acos(max(-1, min(1, az_num / (math.cos(latr) * math.sin(math.radians(zen)))))))
    az = (az + 180) % 360 if ha > 0 else (540 - az) % 360
    return el, el + refr, az


SUN_EL, SUN_EL_APP, SUN_AZ = noaa_sun(UTC, LAT, LON)
RAZ = (VIEW_AZ - SUN_AZ) % 360  # uvspec: phi - phi0 = 0 looks towards the sun


def b_height(d, el):
    e = math.radians(el)
    return d * math.sin(e) + (d * math.cos(e)) ** 2 / (2 * R_KM)


LEVELS = sorted({round(EYE_KM, 6)} | {round(EYE_KM + b_height(d, el), 6) for d in DIST_KM for el in VIEW_EL})
UMU_EL = [SKY_TOP_EL] + VIEW_EL  # DISORT needs umu ascending
UMU = [-math.sin(math.radians(e)) for e in UMU_EL]
# Full-sphere field at the eye for the grey target: cell centres, zenith 1..179 every 2 deg,
# relative azimuth 2.5..177.5 every 5 deg (symmetric about the sun's plane).
F_ZEN = [1.0 + 2.0 * i for i in range(90)]
F_PHI = [2.5 + 5.0 * j for j in range(36)]


def setup():
    lr.WORK = WORK
    lr.SITE_ALT_KM = GROUND_KM
    lr.AOD550 = AOD
    lr.ALBEDO = ALBEDO
    WORK.mkdir(parents=True, exist_ok=True)
    if not (WORK / ATM).exists():
        lr.prep()
        (WORK / "afglms_cut_1300m.dat").rename(WORK / ATM)  # prep's fixed name; the cut is at GROUND_KM


def common():
    return [l.replace("afglms_cut_1300m.dat", ATM) for l in lr.common_lines(True)]


def cases():
    lv = "zout " + " ".join(f"{z:.6f}" for z in LEVELS)
    geo = [f"sza {90 - SUN_EL:.6f}", "phi0 0"]
    rad = geo + ["umu " + " ".join(f"{u:.8f}" for u in UMU), f"phi {RAZ:.4f}", lv, "rte_solver disort", "pseudospherical"]
    return {
        "rad16": rad + ["number_of_streams 16"],
        "rad32": rad + ["number_of_streams 32"],
        "trans": ["sza 0", lv, "rte_solver disort", "number_of_streams 16", "deltam off", "output_user lambda zout edir"],
        "trans_deltam_on": ["sza 0", lv, "rte_solver disort", "number_of_streams 16", "output_user lambda zout edir"],
        "field": geo + ["umu " + " ".join(f"{-math.cos(math.radians(z)):.8f}" for z in F_ZEN),
                        "phi " + " ".join(f"{p:.1f}" for p in F_PHI), f"zout {EYE_KM:.6f}",
                        "rte_solver disort", "number_of_streams 16", "pseudospherical"],
    }


def parse_rad(out, n_z, n_umu, n_phi):
    rows = [l.split() for l in out.splitlines() if l.strip()]
    per = 2 + n_umu
    assert len(rows) == per * n_z * len(lr.WL), (len(rows), per * n_z * len(lr.WL))
    edir = np.zeros((len(lr.WL), n_z))
    edn = np.zeros_like(edir)
    rad = np.zeros((len(lr.WL), n_z, n_umu, n_phi))
    for i in range(len(lr.WL)):
        for k in range(n_z):
            b = (i * n_z + k) * per
            h = [float(x) for x in rows[b]]
            edir[i, k], edn[i, k] = h[1], h[2]
            for u in range(n_umu):
                rad[i, k, u] = [float(x) for x in rows[b + 2 + u][2:2 + n_phi]]
    return edir, edn, rad


def run_one(name):
    setup()
    dst = WORK / f"{name}.json"
    if dst.exists():
        return name, "cached"
    extra = cases()[name]
    with tempfile.TemporaryDirectory(dir=WORK) as tmp:
        inp, out = lr.run_uvspec(common() + extra, tmp)
    res = {"case": name, "sun_el_deg": SUN_EL, "sun_az_deg": SUN_AZ, "raz_deg": RAZ, "levels_km_above_ground": LEVELS,
           "uvspec_input": inp}
    if name.startswith("trans"):
        rows = np.array([[float(x) for x in l.split()] for l in out.splitlines() if l.strip()])
        res["edir_zenith_sun"] = rows[:, 2].reshape(len(lr.WL), len(LEVELS)).tolist()
    elif name == "field":
        edir, edn, rad = parse_rad(out, 1, len(F_ZEN), len(F_PHI))
        res.update({"edir": edir[:, 0].tolist(), "edn": edn[:, 0].tolist(), "radiance": rad[:, 0].tolist(),
                    "zen_deg": F_ZEN, "phi_deg": F_PHI})
    else:
        edir, edn, rad = parse_rad(out, len(LEVELS), len(UMU), 1)
        res.update({"radiance": rad[..., 0].tolist(), "umu": UMU, "edir": edir.tolist(), "edn": edn.tolist()})
    t = dst.with_suffix(".tmp")
    t.write_text(json.dumps(res))
    t.rename(dst)
    return name, "done"


def xy_uv(xyz):
    s = xyz.sum()
    x, y = xyz[0] / s, xyz[1] / s
    d = xyz[0] + 15 * xyz[1] + 3 * xyz[2]
    return [x, y], [4 * xyz[0] / d, 9 * xyz[1] / d]


def report():
    setup()
    wl = lr.WL
    tr = np.array(json.loads((WORK / "trans.json").read_text())["edir_zenith_sun"])  # wl, level
    tr_on = np.array(json.loads((WORK / "trans_deltam_on.json").read_text())["edir_zenith_sun"])
    fld = json.loads((WORK / "field.json").read_text())
    # Grey 0.2 Lambertian facing the sun, at the eye.
    mu0 = math.sin(math.radians(SUN_EL))
    s = np.array([math.cos(math.radians(SUN_EL)), 0.0, mu0])
    rad = np.array(fld["radiance"])  # wl, zen, phi
    e_diff = np.zeros(len(wl))
    dz, dp = math.radians(2.0), math.radians(5.0)
    for i, z in enumerate(F_ZEN):
        th = math.radians(z)  # view zenith; umu = -cos -> looking up for z < 90
        for j, p in enumerate(F_PHI):
            ph = math.radians(p)
            d = np.array([math.sin(th) * math.cos(ph), math.sin(th) * math.sin(ph), math.cos(th)])
            c = max(0.0, float(d @ s))
            if c > 0:
                e_diff += 2 * rad[:, i, j] * c * math.sin(th) * dz * dp  # x2: the phi 180..360 half
    e_dirn = np.array(fld["edir"]) / mu0
    grey = 0.2 / math.pi * (e_dirn + e_diff)  # mW m-2 nm-1 sr-1
    gxyz, grgb = lr.to_rgb(grey)

    out = {"meta": {"generator": "layers/lighting-gi/tools/vv014_path_lrt.py", "observer": [LAT, LON], "ground_m": GROUND_KM * 1e3,
                    "eye_m": EYE_KM * 1e3, "utc": UTC.isoformat(), "sun_el_deg": SUN_EL, "sun_el_refracted_deg": SUN_EL_APP,
                    "sun_az_deg": SUN_AZ, "view_az_deg": VIEW_AZ, "raz_deg": RAZ, "aod550": AOD, "albedo": ALBEDO,
                    "levels_km_above_ground": LEVELS,
                    "units": "radiance W m-2 sr-1 per linear Rec.709 channel (CIE 1931 2 deg, 5 nm); T per channel weighted by the grey target spectrum"},
           "grey02_sunfacing": {"rgb": grgb.tolist(), "xy": xy_uv(gxyz)[0], "upvp": xy_uv(gxyz)[1],
                                "diffuse_fraction_Y": float(lr.to_rgb(0.2 / math.pi * e_diff)[0][1] / gxyz[1])},
           "solvers": {}}
    lvl = {round(z, 6): k for k, z in enumerate(LEVELS)}
    ia = lvl[round(EYE_KM, 6)]
    dtau = np.log(tr / tr[:, [ia]])  # wl, level: optical depth eye -> level (>= 0)
    dtau_on = np.log(tr_on / tr_on[:, [ia]])
    for solver in ("rad16", "rad32"):
        f = WORK / f"{solver}.json"
        if not f.exists():
            continue
        r = np.array(json.loads(f.read_text())["radiance"])  # wl, level, umu
        top = r[:, ia, UMU_EL.index(SKY_TOP_EL)]
        txyz, trgb = lr.to_rgb(top)
        rows = []
        for el in VIEW_EL:
            u = UMU_EL.index(el)
            la = r[:, ia, u]
            for d in DIST_KM:
                ib = lvl[round(EYE_KM + b_height(d, el), 6)]
                t = np.exp(-dtau[:, ib] / math.sin(math.radians(el)))
                t_on = np.exp(-dtau_on[:, ib] / math.sin(math.radians(el)))
                lp = la - t * r[:, ib, u]
                pxyz, prgb = lr.to_rgb(lp)
                t_rgb = lr.to_rgb(t * grey)[1] / grgb
                lxyz, lrgb = lr.to_rgb(la)
                rows.append({"el_deg": el, "d_km": d, "b_height_m": 1e3 * b_height(d, el),
                             "L_path_rgb": prgb.tolist(), "L_path_Y": float(pxyz[1]), "T_rgb": t_rgb.tolist(),
                             "T_550": float(t[list(wl).index(550)]), "T_550_if_deltam_scaled": float(t_on[list(wl).index(550)]),
                             "L_sky_same_dir_rgb": lrgb.tolist(),
                             "L_path_over_L_sky_top": (prgb / trgb).tolist(),
                             "L_path_over_grey02": (prgb / grgb).tolist(),
                             "L_path_xy": xy_uv(pxyz)[0], "L_path_upvp": xy_uv(pxyz)[1],
                             "L_path_spectral": lp.tolist()})
        out["solvers"][solver] = {"L_sky_top_rgb": trgb.tolist(), "L_sky_top_xy": xy_uv(txyz)[0], "rows": rows}
    p = WORK / "vv014_path.json"
    p.write_text(json.dumps(out, indent=1))
    print("sun el %.3f (refracted %.3f) az %.3f raz %.2f" % (SUN_EL, SUN_EL_APP, SUN_AZ, RAZ))
    print("grey0.2", np.round(grgb, 5), "xy", np.round(xy_uv(gxyz)[0], 4))
    for s_, v in out["solvers"].items():
        print(s_, "sky top", np.round(v["L_sky_top_rgb"], 5), "xy", np.round(v["L_sky_top_xy"], 4))
        for w in v["rows"]:
            print(f"  el {w['el_deg']} d {w['d_km']}: Lp {np.round(w['L_path_rgb'], 5)} T {np.round(w['T_rgb'], 4)} "
                  f"Lp/top {np.round(w['L_path_over_L_sky_top'], 4)} Lp/grey {np.round(w['L_path_over_grey02'], 4)} "
                  f"xy {np.round(w['L_path_xy'], 4)} u'v' {np.round(w['L_path_upvp'], 4)} T550 {w['T_550']:.4f}/{w['T_550_if_deltam_scaled']:.4f}")
    print("wrote", p)


if __name__ == "__main__":
    if sys.argv[1] == "run":
        setup()
        with ProcessPoolExecutor(4) as ex:
            for r in ex.map(run_one, list(cases())):
                print(*r, flush=True)
    elif sys.argv[1] == "report":
        report()
