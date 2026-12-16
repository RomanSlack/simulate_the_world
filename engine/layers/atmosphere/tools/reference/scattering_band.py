#!/usr/bin/env python3
"""Band factors on the scattering source of the three-channel model (atmosphere-0014, ADR 0022).

    python3 -I scattering_band.py      # prints the factors and the Rust constant

The engine evaluates each Rec.709 channel at one wavelength (630, 550, 445 nm), chosen so
the channel's direct-beam transmittance matches the CIE-weighted transmittance over the
solar spectrum (atmosphere-0003). The light a channel receives by scattering is a different
weighted average: for optically thin single scattering the channel radiance is

    L_c = integral w_c(l) E0(l) beta(l) dl  (times geometry and phase)

with w_c the channel's colour-matching function (the Rec.709 row of XYZ_TO_709 applied to
the CIE 1931 2 deg functions; the red one is negative from 465 to 550 nm) and E0 the
Kurucz solar spectrum. The factor b_c = [integral w_c E0 beta / integral w_c E0] / beta(l_c)
makes the scattering coefficient of channel c that weighted average while extinction keeps
the transmittance wavelength. Rayleigh beta from Bodhaine et al. (1999) eq. 30 shape
(lambda^-(3.916 + 0.074 lambda + 0.050 / lambda), lambda in um); aerosol scattering as a
power law through the preset's three channel coefficients (Angstrom exponent printed).
Pure arithmetic on CIE, Kurucz and the preset: nothing is fitted to a sky.
"""
import math
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[3]
WL = np.arange(380, 781, 5.0)
LC = np.array([630.0, 550.0, 445.0])
XYZ_TO_709 = np.array([[3.2404542, -1.5371385, -0.4985314], [-0.9692660, 1.8760108, 0.0415560], [0.0556434, -0.2040259, 1.0572252]])
# natural_present_slc() aerosol scattering at density 1 (1/m), channels 630/550/445 nm
MIE_SCA = np.array([25.554634e-6, 30.507064e-6, 39.431335e-6])


def bodhaine(l_nm):
    lm = l_nm / 1000.0
    return lm ** -(3.916 + 0.074 * lm + 0.050 / lm)


def main():
    cmf = np.loadtxt(REPO / "bench/refs/public/atmosphere/cie1931_2deg_5nm.csv", delimiter=",", comments="#")[:, 1:4]
    e0 = np.loadtxt(Path("/data/stw/refs/atmosphere/solar_kurucz_5nm.dat"))[:, 1]
    w = cmf @ XYZ_TO_709.T * e0[:, None]  # [wl][rgb]
    ang = math.log(MIE_SCA[2] / MIE_SCA[0]) / math.log(LC[0] / LC[2])

    def band(beta):
        return (w * beta(WL)[:, None]).sum(0) / w.sum(0) / beta(LC)

    ray = band(bodhaine)
    mie = band(lambda l: l ** -ang)
    print(f"Angstrom exponent of the preset aerosol (630-445): {ang:.4f}")
    print("Rayleigh band factors:", np.round(ray, 4).tolist())
    print("aerosol band factors:", np.round(mie, 4).tolist())
    f = lambda a: ", ".join(f"{x:.4f}" for x in a)
    print(f"pub const SCATTERING_BAND_KURUCZ_REC709: [[f32; 3]; 2] = [[{f(ray)}], [{f(mie)}]];")


if __name__ == "__main__":
    main()
