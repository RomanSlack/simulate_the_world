#!/usr/bin/env python3
"""What it costs that light in four bands becomes RGB before it meets an RGB albedo (ADR 0144).

Truth: light x reflectance (x transmittance of the air) at 41 wavelengths, then to Rec.709.
Engine: light to Rec.709, times the surface's RGB reflectance (, times beam_to_rgb of the air).
Prints rms and worst error of luminance, r/g and blue / luminance, in percent, over measured spectra.

    python3 rgb_albedo_error.py SPECTRAL_LIBRARIES MATERIALS_TOOLS

SPECTRAL_LIBRARIES holds splib07a/, eco/ and ecosis/; MATERIALS_TOOLS holds measured_optics.py.
"""
import json
import pathlib
import sys

import numpy as np

import sky_mc as S

sys.path.insert(0, sys.argv[2])
import measured_optics as M  # noqa: E402

IDS = ("leaf_aspen needle_spruce canopy_spruce_fir canopy_aspen grass_fescue autumn_aspen_yellow cured_grass_golden "
       "rock_quartzite_pink rock_quartzite_red rock_granite rock_limestone_grey lichen_orange snow_medium").split()
LUM = np.array([0.2126729, 0.7151522, 0.0721750])
BANDS = [int(np.argmin(abs(S.WL - w))) for w in (620, 560, 460, 440)]


def rgb(x):
    return S.rgb(x)[1]


def reflectances():
    out = {}
    for e in M.ENTRIES:
        if e["id"] in IDS:
            for reader, pat in e["r"]:
                for n, (name, wl, q) in enumerate(M.READERS[reader](pathlib.Path(sys.argv[1]), pat)):
                    ok = np.isfinite(q)
                    c = M.to_rgb(wl, q)
                    if n < 5 and c is not None and c.min() > 0:
                        o = np.argsort(wl[ok])
                        out[f"{e['id']}:{name}"] = np.interp(S.WL, wl[ok][o], q[ok][o]), c
    return out


def err(got, want):
    # Blue as a share of luminance: yellow leaves and low sun have next to none, a ratio explodes.
    y, y0 = got @ LUM, want @ LUM
    return np.array([y / y0 - 1, got[0] / got[1] / (want[0] / want[1]) - 1, got[2] / y - want[2] / y0])


def main():
    refl = reflectances()
    atm = S.Atmosphere(1.3, 0.05, 0.15)
    # BANDS_TO_RGB of src/params.rs
    B = np.array([[1.12510, 0.03875, -0.60120, 0.41444], [-0.09180, 0.92068, 0.55599, -0.37688], [0.00824, -0.09169, 0.55076, 0.53809]])
    beam = lambda t: B @ t[BANDS] / B.sum(1)  # noqa: E731
    sun = {el: S.path(atm, el, 90 - el, 0, n=0)["trans"] for el in (60, 20, 5, 2, 1)}
    sky = {r["sun"]: np.array(r["spectral"]) for r in map(json.loads, open(S.WORK / "ref.jsonl"))
           if r["kind"] == "sky" and r["aod"] == 0.05 and r["alt"] == 1300 and float(r["zen"]) == 0}
    air = {km: S.path(atm, 60, 90, 90, dist_km=km, n=0)["trans"] for km in (10, 30)}
    print(len(refl), "spectra; rms (worst) error in percent: luminance, r/g, blue / luminance")

    def line(name, e):
        e = 100 * np.array(e)
        names = list(refl)
        i = int(np.abs(e[:, 1:]).max(1).argmax())
        print(f"{name:26s}" + "  ".join(f"{a:5.1f} ({b:5.1f})" for a, b in zip(np.sqrt((e**2).mean(0)), np.abs(e).max(0))), " worst:", names[i][:60])

    for name, lights in (("sun", sun), ("zenith sky, sun at", sky)):
        for el, l in lights.items():
            line(f"{name} {el} deg", [err(rgb(l) * c, rgb(l * r)) for r, c in refl.values()])
    for el in (60, 5):
        for km, t in air.items():
            line(f"sun {el} deg, {km} km of air", [err(rgb(sun[el] * r) * beam(t), rgb(sun[el] * r * t)) for r, _ in refl.values()])


if __name__ == "__main__":
    main()
