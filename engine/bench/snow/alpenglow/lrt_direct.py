#!/usr/bin/env python3
"""Direct-beam sun colour at low sun from libRadtran, for the alpenglow question.
Evaluation only, nothing in the engine reads this.

    nice -n 19 python3 -I lrt_direct.py run      # uvspec cases not yet on disk (resumable)
    python3 -I lrt_direct.py report              # table -> lrt_direct.json

Setup from layers/atmosphere/tools/reference/libradtran_ref.py: afglms cut at 1.3 km (the
engine's ground_altitude_m), OPAC continental clean from the local ground scaled to AOD550
0.050, Kurucz 1 nm averaged to 5 nm, crs absorption, CIE 1931 2 deg -> linear Rec.709.

Direct beam normal to the beam, E_n = edir / cos(sza), at zout 0 (1.3 km) and 1.7 km
(3.0 km), from three methods:
  ps   DISORT pseudospherical (Chapman airmass for the direct beam, no refraction)
  pp   DISORT plane-parallel (shown to quantify the geometry error)
  own  spherical-shell ray through libRadtran's own layer optical depths (from a zenith-sun
       run on a dense level grid), R = 6370 km + 1.3 km, geometric straight ray, no refraction
"""
import json
import math
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
sys.path.insert(0, str(REPO / "layers/atmosphere/tools/reference"))
import libradtran_ref as lr  # noqa: E402

WORK = HERE / "lrt"
ELEV = [0.5, 0.7, 1.0, 1.9, 2.0, 4.0, 10.0]
ZOUT = [0.0, 1.7]  # km above the 1.3 km model surface
R_SURF_KM = 6370.0 + 1.3
# Dense level grid for the own spherical-shell integration (km above the surface).
LEVELS = sorted(set(np.round(np.concatenate([np.arange(0, 1.7, 0.05), np.arange(1.7, 10, 0.1),
                                             np.arange(10, 30, 0.25), np.arange(30, 118.7, 1.0)]), 4).tolist()) | {118.7})


def setup():
    lr.WORK = WORK
    lr.SITE_ALT_KM = 1.3
    lr.AOD550 = 0.050
    lr.ALBEDO = 0.3
    WORK.mkdir(parents=True, exist_ok=True)
    if not (WORK / "continental_clean_site.dat").exists():
        lr.prep()


def cases():
    out = {}
    z = "zout " + " ".join(f"{v:.3f}" for v in ZOUT)
    for e in ELEV:
        geo = [f"sza {90 - e:.4f}", z, "rte_solver disort", "number_of_streams 16", "deltam off", "output_user lambda zout edir edn"]
        out[f"ps_e{e}"] = geo + ["pseudospherical"]
        out[f"pp_e{e}"] = geo
    out["zen"] = ["sza 0", "zout " + " ".join(f"{v:.4f}" for v in LEVELS), "rte_solver disort", "number_of_streams 4",
                  "deltam off", "output_user lambda zout edir"]
    return out


def run_one(name):
    setup()
    dst = WORK / f"{name}.json"
    if dst.exists():
        return name, "cached"
    with tempfile.TemporaryDirectory(dir=WORK) as tmp:
        inp, out = lr.run_uvspec(lr.common_lines(True) + cases()[name], tmp)
    rows = np.array([[float(x) for x in l.split()] for l in out.splitlines() if l.strip()])
    nz = len(LEVELS) if name == "zen" else len(ZOUT)
    edir = rows[:, 2].reshape(len(lr.WL), nz)
    res = {"case": name, "edir": edir.tolist(), "uvspec_input": inp}
    if rows.shape[1] > 3:
        res["edn"] = rows[:, 3].reshape(len(lr.WL), nz).tolist()
    t = dst.with_suffix(".tmp")
    t.write_text(json.dumps(res))
    t.rename(dst)
    return name, "done"


def own_direct(solar, zen, e_deg, z0):
    """Spherical-shell straight-ray direct beam from height z0 (km above the surface)."""
    lev = np.array(LEVELS)
    # Layer extinction (per km) from the zenith run: tau between levels / thickness.
    tau_cum = -np.log(zen / solar[:, None])  # optical depth from level to TOA, wl x level
    k = -np.diff(tau_cum, axis=1) / np.diff(lev)[None, :]  # wl x layer
    r0 = R_SURF_KM + z0
    mu = math.sin(math.radians(e_deg))
    tau = np.zeros(len(solar))
    for j in range(len(lev) - 1):
        a, b = R_SURF_KM + lev[j], R_SURF_KM + lev[j + 1]
        if b <= r0:
            continue
        a = max(a, r0)
        # distance along the ray from r0 to radius r: s(r) = -r0 mu + sqrt(r^2 - r0^2 (1 - mu^2))
        s = lambda r: -r0 * mu + math.sqrt(r * r - r0 * r0 * (1 - mu * mu))
        tau += k[:, j] * (s(b) - s(a))
    return solar * np.exp(-tau)


def own_direct_refracted(solar, zen, e_deg, z0):
    """As own_direct, but along the refracted (Bouguer) ray that arrives at apparent
    elevation a with a - R(a) = e_deg (geometric). n - 1 = 1.089e-23 N (N air cm-3 from the
    cut afglms file; 550 nm). Returns (spectrum, apparent elevation deg)."""
    lev = np.array(LEVELS)
    tau_cum = -np.log(zen / solar[:, None])
    kext = -np.diff(tau_cum, axis=1) / np.diff(lev)[None, :]
    atm = np.loadtxt(WORK / "afglms_cut_1300m.dat")[::-1]  # ascending z (km asl)
    za, lnN = atm[:, 0] - 1.3, np.log(atm[:, 3])
    top = lev[-1]
    u = np.linspace(0.0, math.sqrt(top - z0), 200001)
    um = 0.5 * (u[1:] + u[:-1])
    z = z0 + um * um
    dz = 2.0 * um * np.diff(u)
    nm1 = 1.089e-23 * np.exp(np.interp(z, za, lnN))
    dn = np.gradient(nm1, z)  # per km
    n = 1.0 + nm1
    n0 = 1.0 + 1.089e-23 * math.exp(np.interp(z0, za, lnN))
    r = R_SURF_KM + z
    r0 = R_SURF_KM + z0
    layer = np.clip(np.searchsorted(lev, z, side="right") - 1, 0, len(lev) - 2)
    a = e_deg
    for _ in range(30):
        k = n0 * r0 * math.cos(math.radians(a))
        cos_e = np.clip(k / (n * r), -1, 1)
        sin_e = np.sqrt(1 - cos_e ** 2)
        refr = math.degrees(np.sum(-(dn / n) * cos_e / sin_e * dz))
        a_new = e_deg + refr
        if abs(a_new - a) < 1e-7:
            break
        a = a_new
    ds = dz / sin_e
    tau = np.array([np.bincount(layer, weights=kext[i, layer] * ds, minlength=len(lev) - 1).sum() for i in range(len(solar))])
    return solar * np.exp(-tau), a


def chroma(spec):
    _, rgb = lr.to_rgb(spec)
    return rgb, rgb[0] / rgb[1], rgb[2] / rgb[1]


def mono_engine_terms(spec_n, solar):
    """libRadtran transmittance at 630/550/445 nm times Kurucz TOA Rec.709: the engine's
    3-band approximation applied to libRadtran's own atmosphere."""
    wl = list(lr.WL)
    t = spec_n / solar
    _, toa = lr.to_rgb(solar)
    rgb = np.array([t[wl.index(630)] * toa[0], t[wl.index(550)] * toa[1], t[wl.index(445)] * toa[2]])
    return rgb, rgb[0] / rgb[1], rgb[2] / rgb[1]


def report():
    setup()
    solar = np.loadtxt(WORK / "solar_kurucz_5nm.dat")[:, 1]
    zen = np.array(json.loads((WORK / "zen.json").read_text())["edir"])
    _, toa_rg, toa_bg = chroma(solar)
    res = {"toa_kurucz": {"r/g": toa_rg, "b/g": toa_bg}, "rows": []}
    for iz, z in enumerate(ZOUT):
        for e in ELEV:
            mu0 = math.sin(math.radians(e))
            row = {"alt_km": 1.3 + z, "elev_deg": e}
            for m in ("ps", "pp"):
                en = np.array(json.loads((WORK / f"{m}_e{e}.json").read_text())["edir"])[:, iz] / mu0
                rgb, rg, bg = chroma(en)
                row[m] = {"rgb": rgb.tolist(), "r/g": rg, "b/g": bg, "T550": float(en[list(lr.WL).index(550)] / solar[list(lr.WL).index(550)])}
                if m == "ps":
                    mrgb, mrg, mbg = mono_engine_terms(en, solar)
                    row["ps_mono630_550_445"] = {"rgb": mrgb.tolist(), "r/g": mrg, "b/g": mbg}
            en = own_direct(solar, zen, e, z)
            rgb, rg, bg = chroma(en)
            row["own"] = {"rgb": rgb.tolist(), "r/g": rg, "b/g": bg, "T550": float(en[list(lr.WL).index(550)] / solar[list(lr.WL).index(550)])}
            enr, app = own_direct_refracted(solar, zen, e, z)
            rgb, rg, bg = chroma(enr)
            row["own_refracted"] = {"apparent_elev_deg": app, "rgb": rgb.tolist(), "r/g": rg, "b/g": bg,
                                    "T550": float(enr[list(lr.WL).index(550)] / solar[list(lr.WL).index(550)])}
            # Auto white balance as the engine computes it (global horizontal light, green 1),
            # from libRadtran's direct + diffuse on a level surface.
            ps = json.loads((WORK / f"ps_e{e}.json").read_text())
            glob = np.array(ps["edir"])[:, iz] + np.array(ps["edn"])[:, iz]
            _, grgb = lr.to_rgb(glob)
            _, drgb = lr.to_rgb(np.array(ps["edn"])[:, iz])
            row["awb_gains_from_global"] = [grgb[1] / grgb[0], 1.0, grgb[1] / grgb[2]]
            row["diffuse_rgb"] = drgb.tolist()
            res["rows"].append(row)
    (HERE / "lrt_direct.json").write_text(json.dumps(res, indent=1))
    print(f"TOA Kurucz r/g {toa_rg:.4f} b/g {toa_bg:.4f}")
    print("alt  el   | ps r/g  b/g   T550  | own r/g b/g   T550  | pp r/g  b/g  | ps-mono r/g b/g | refr app r/g b/g T550 | awb")
    for r in res["rows"]:
        p, o, q, m = r["ps"], r["own"], r["pp"], r["ps_mono630_550_445"]
        print(f"{r['alt_km']:.1f} {r['elev_deg']:4.1f} | {p['r/g']:.4f} {p['b/g']:.4f} {p['T550']:.4f} | {o['r/g']:.4f} {o['b/g']:.4f} {o['T550']:.4f} | "
              f"{q['r/g']:.4f} {q['b/g']:.4f} | {m['r/g']:.4f} {m['b/g']:.4f} | "
              f"{r['own_refracted']['apparent_elev_deg']:.3f} {r['own_refracted']['r/g']:.4f} {r['own_refracted']['b/g']:.4f} {r['own_refracted']['T550']:.4f} | "
              f"{np.round(r['awb_gains_from_global'], 3)}")


if __name__ == "__main__":
    if sys.argv[1] == "run":
        setup()
        with ProcessPoolExecutor(4) as ex:
            for r in ex.map(run_one, list(cases())):
                print(*r, flush=True)
    else:
        report()
