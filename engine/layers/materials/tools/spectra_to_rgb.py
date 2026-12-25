"""Measured spectrum to the engine's linear Rec.709 reflectance (ADR 0034, colorimetric).

channel c = integral(r_c(l) q(l) E(l)) / integral(r_c(l) E(l)), 360 to 830 nm at 1 nm, where
r_c is the CIE 1931 2 degree observer taken through the XYZ to Rec.709 matrix and E is the
TSIS-1 sun. The same definition as stw_ocean::bio::band_effective. The tables are read from
layers/celestial/src so there is one copy of the observer, the matrix and the sun. A flat
spectrum of 0.18 gives (0.18, 0.18, 0.18). Tested by test_spectra_to_rgb.py.
"""
import pathlib
import re

import numpy as np

CEL = pathlib.Path(__file__).resolve().parents[2] / "celestial" / "src"
WL = np.arange(360, 830) + 0.5  # bin centres, the integration grid of celestial::spectral


def _floats(text):
    return [float(x) for x in re.findall(r"-?\d[\d_]*\.?[\d_]*(?:e-?\d+)?", text)]


def _load():
    t = (CEL / "cie1931.rs").read_text()
    cmf = np.array(_floats(t.split("471] = [", 1)[1])).reshape(471, 3)
    cmf = np.stack([np.interp(WL, np.arange(360, 831), cmf[:, k]) for k in range(3)], 1)
    t = (CEL / "solar_data.rs").read_text()
    sun = np.array(_floats(re.search(r"HSRS_115_1: \[f32; \d+\] = \[(.*?)\];", t, re.S).group(1)))
    sun = sun[360 - 115:830 - 115]
    t = (CEL / "spectral.rs").read_text()
    m = re.search(r"XYZ_TO_REC709: \[\[f64; 3\]; 3\] = \[(.*?)\n\];", t, re.S).group(1)
    m = np.array(_floats(m.replace("_", ""))).reshape(3, 3)
    return cmf, sun, m


CMF, SUN, XYZ_TO_709 = _load()
RESP = (CMF * SUN[:, None]) @ XYZ_TO_709.T  # (470, 3): r_c(l) E(l)
RESP /= RESP.sum(0)


def to_rgb(wl_nm, q):
    """Linear Rec.709 of a spectral reflectance or transmittance (0 to 1) sampled at wl_nm.
    Bad channels must be NaN. Returns None unless 420 to 690 nm is covered: outside that the
    end value is held (it carries under 2% of any channel)."""
    wl, q = np.asarray(wl_nm, float), np.asarray(q, float)
    ok = np.isfinite(q) & np.isfinite(wl)
    wl, q = wl[ok], q[ok]
    if len(wl) < 8 or wl.min() > 420 or wl.max() < 690:
        return None
    o = np.argsort(wl)
    return np.interp(WL, wl[o], q[o]) @ RESP


def to_bands(wl_nm, q, bands=((620, 670), (545, 565), (459, 479))):
    """Band-as-channel reading of the same spectrum (MODIS 1, 4, 3), for comparison only."""
    g, o = np.arange(400, 701), np.argsort(wl_nm)
    v = np.interp(g, np.asarray(wl_nm)[o], np.asarray(q)[o])
    return np.array([v[(g >= a) & (g <= b)].mean() for a, b in bands])


def to_lab(rgb):
    """CIE Lab (D65) of linear Rec.709."""
    xyz = np.linalg.solve(XYZ_TO_709, np.asarray(rgb, float).T).T
    w = np.linalg.solve(XYZ_TO_709, np.ones(3))
    t = xyz / w
    f = np.where(t > (6 / 29) ** 3, np.cbrt(np.maximum(t, 1e-12)), t / (3 * (6 / 29) ** 2) + 4 / 29)
    return np.stack([116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])], -1)
