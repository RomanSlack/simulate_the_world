#!/usr/bin/env python3
"""What real cameras record of a clear sky, against the CIE colour the engine computes.

    python3 camera_sky.py            # prints tables, writes $STW_DATA/derived/atmosphere/skylight/camera_sky.json

A camera's red, green and blue filters are not the CIE functions. Its raw values are turned
into sRGB by a matrix fitted on surface colours, so surfaces come out right and the sky, a
steep l^-4 light no surface resembles, does not. This measures that error with:
- the 28 cameras of Jiang et al. 2013 (WACV, "What is the space of spectral sensitivity
  functions for digital color cameras?", camspec_database.txt, 400 to 720 nm);
- a matrix per camera fitted on the ColorChecker (BabelColor average) in CIELAB with the white
  kept, as camera makers do (ISO 17321 method); for the Nikon D80 also Adobe's (dcraw) matrix;
- the sky at vv014 and the light on a sunlit card from sky_mc.py;
- natural reflectances of USGS splib07a (Kokaly et al. 2017), to check that surfaces stay put.
"""
import glob
import json
import re
import sys

import numpy as np
from scipy.optimize import least_squares

import libradtran_ref as lr
import sky_mc as S

EXT = S.WORK / "ext"
SPLIB = "/data/stw/swarm/optics-data/splib07a"
WL = np.arange(400, 721, 10.0)
NAT = ["Quartzite", "Lawn_Grass_GDS91_green", "Oak_QUDU_CA01-QUDU-1", "Sagebrush_IH91-1B", "Juniper_IH91-4B", "Aspen_Aspen-1_green-top",
       "Engelmann-Spruce_ES-Needls-1", "Grass_Golden_Dry_GDS480", "Cheatgrass_ANPC1", "Rangeland_L02-046", "Limestone_CU02-11A",
       "Rangeland_C03-022", "Pinon_Pine_ANP92-14A"]


def cameras():
    L = [l.strip() for l in (EXT / "camspec.txt").read_text().splitlines() if l.strip()]
    out = {}
    for i, l in enumerate(L):
        if re.match(r"[A-Za-z]", l):
            out[l] = np.array([[float(x) for x in L[i + 1 + c].split()] for c in range(3)])
    return out


def colorchecker():
    t = (EXT / "cc.py").read_text()
    a = t.index("DATA_BABELCOLOR_AVERAGE: dict = ") + len("DATA_BABELCOLOR_AVERAGE: dict = ")
    d = eval(t[a:t.index("\n}\n", a) + 2], {"__builtins__": {}})
    return np.array([[v[int(w)] for w in WL] for v in d.values()])


def naturals():
    out = {}
    wl = None
    for f in glob.glob(f"{SPLIB}/**/*AREF.txt", recursive=True):
        n = f.split("splib07a_")[-1]
        hit = next((k for k in NAT if n.startswith(k)), None)
        if hit is None or hit in out:
            continue
        v = np.array([float(x) for x in open(f).read().splitlines()[1:]])
        inst = "ASD" if "ASDFR" in n else "BECK"
        g = [w for w in glob.glob(f"{SPLIB}/**/*Wavelengths_{inst}*.txt", recursive=True)]
        w = np.array([float(x) for x in open(g[0]).read().splitlines()[1:]]) * 1e3
        ok = v > 0
        out[hit] = np.interp(WL, w[ok], v[ok])
    return out


def cie():
    c = lr.cmf_5nm()
    return np.array([[c[abs(lr.WL - w) <= 5, k].mean() for w in WL] for k in range(3)])


XYZ = cie()


def srgb(spec):  # linear Rec.709 from spectral power [..., wl]
    return spec @ XYZ.T @ lr.XYZ_TO_709.T


def lab(rgb):
    xyz = np.asarray(rgb) @ np.linalg.inv(lr.XYZ_TO_709).T / (np.linalg.inv(lr.XYZ_TO_709).sum(1))
    f = np.where(xyz > 0.008856, np.cbrt(np.maximum(xyz, 1e-9)), 7.787 * xyz + 16 / 116)
    return np.stack([116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])], -1)


def fit_matrix(sens, ill, refl):
    """White-preserving 3x3 from white-balanced raw to linear sRGB, least CIELAB error."""
    raw = (refl * ill) @ sens.T / (ill @ sens.T)
    want = srgb(refl * ill) / srgb(ill)
    M = lambda x: np.array([[1 - x[0] - x[1], x[0], x[1]], [x[2], 1 - x[2] - x[3], x[3]], [x[4], x[5], 1 - x[4] - x[5]]])
    r = least_squares(lambda x: (lab(raw @ M(x).T) - lab(want)).ravel(), [0] * 6)
    return M(r.x), float(np.sqrt((r.fun.reshape(-1, 3) ** 2).sum(1)).mean())


def main():
    d = json.loads((S.WORK / "vv014_sky.json").read_text())
    sol = np.array([S.solar()[abs(lr.WL - w) <= 5].mean() for w in WL])
    on = lambda v: np.interp(WL, S.WL, v) * sol
    cc, nat = colorchecker(), naturals()
    aod = "0.05"
    sky = {el: on(d[f"{aod}_{el}"]) for el in ("22.0", "18.0", "14.0")}
    beam, dif = on(d[f"{aod}_beam"]), on(d[f"{aod}_dif"])
    s21 = np.sin(np.radians(21.257))
    ills = {"level card": beam * s21 + dif, "sunlit card": beam + 0.5 * dif}
    res = {}
    for iname, ill in ills.items():
        c = srgb(sky["18.0"]) / srgb(ill)
        print(f"\nwhite balance on the {iname}; sky at 18 deg, CIE r/g {c[0] / c[1]:.3f} b/g {c[2] / c[1]:.3f}")
        rows, natr = {}, []
        for name, sens in cameras().items():
            M, de = fit_matrix(sens, ill, cc)
            x = M @ (sky["18.0"] @ sens.T / (ill @ sens.T))
            n = np.array([M @ ((r * ill) @ sens.T / (ill @ sens.T)) / (srgb(r * ill) / srgb(ill)) for r in nat.values()])
            natr.append(n / n[:, 1:2])
            rows[name] = [x[0] / x[1], x[2] / x[1], x[1] / c[1], de]
        a = np.array(list(rows.values()))
        for n in rows:
            if "D80" in n or "--all" in sys.argv:
                print(f"  {n:22s} r/g {rows[n][0]:.3f} b/g {rows[n][1]:.3f}  G {rows[n][2]:.3f}  ColorChecker dE76 {rows[n][3]:.1f}")
        q = np.percentile(a, [10, 50, 90], axis=0)
        print(f"  {len(a)} cameras r/g p10/50/90 {q[:, 0].round(3)}  b/g {q[:, 1].round(3)}  G {q[:, 2].round(3)}")
        k = np.median(a[:, :2], 0) / [c[0] / c[1], c[2] / c[1]]
        print(f"  camera/CIE factor on the sky: r/g {k[0]:.3f}  b/g {k[1]:.3f}")
        nm = np.median(np.array(natr), 0)
        for i, n in enumerate(nat):
            print(f"    {n:30s} camera/CIE r/g {nm[i, 0]:.3f} b/g {nm[i, 2]:.3f}")
        res[iname] = {"cie": (c / c[1]).tolist(), "cameras": rows, "natural": {n: nm[i].tolist() for i, n in enumerate(nat)}}
    (S.WORK / "camera_sky.json").write_text(json.dumps(res))


if __name__ == "__main__":
    main()
