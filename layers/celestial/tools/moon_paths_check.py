#!/usr/bin/env python3
"""celestial-0003: measure both Moon paths against the Horizons fixture.

1. DE440s (JPL, Park et al. 2021): geocentric Moon from the SPK segments
   (3 -> 301) - (3 -> 399), light time applied, rotated to the true equator
   and equinox of date with ERFA (pnm06a, IAU 2006/2000A; and pnm80).
2. Full ELP/MPP02 (35,901 terms, tools/gen_elpmpp02.py), same chain.
3. The frame tie: best-fit small rotation from the ELP J2000 ecliptic frame
   (rotated by the IAU 2006 obliquity) to ICRS, fitted to DE440s.
4. What Horizons' "delta" is: the light-time range |Moon_bary(t - tau) -
   Earth_bary(t)|, which differs from the geocentric distance by up to
   v_earth * tau = 38 km.

Inputs: $STW_DATA/raw/celestial/jpl_de440s/de440s.bsp (sha256 in `tools/jpl_de440s_manifest.json`),
the ELP export (see gen_elpmpp02.py), tests/fixtures/horizons_geo_moon.csv.
Needs numpy, jplephem (MIT) and pyerfa (BSD-3). Offline evaluation only.

Run: python3 -I layers/celestial/tools/moon_paths_check.py
"""

import math
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import gen_elpmpp02 as elp  # noqa: E402

import erfa  # noqa: E402
from jplephem.spk import SPK  # noqa: E402

DATA = os.environ.get("STW_DATA", "/data/stw")
BSP = os.path.join(DATA, "raw", "celestial", "jpl_de440s", "de440s.bsp")
FIX = os.path.join(HERE, "..", "tests", "fixtures", "horizons_geo_moon.csv")
AS = math.pi / 648000.0
C_KM_D = 299792.458 * 86400.0
AU_KM = 149597870.700
EPS0 = 84381.406 * AS  # IAU 2006 obliquity at J2000


def sep(a, b):
    a = a / np.linalg.norm(a, axis=1)[:, None]
    b = b / np.linalg.norm(b, axis=1)[:, None]
    return np.arctan2(np.linalg.norm(np.cross(a, b), axis=1), (a * b).sum(1)) / AS


def elp_ecl_j2000(series, jd):
    t = (jd - 2451545.0) / 36525.0
    v, u, r = elp.evaluate(series, t)
    x1, x2, x3 = r * np.cos(u) * np.cos(v), r * np.cos(u) * np.sin(v), r * np.sin(u)
    pw = sum(elp.P[k] * t ** (k + 1) for k in range(5))
    qw = sum(elp.Q[k] * t ** (k + 1) for k in range(5))
    ra = 2 * np.sqrt(1 - pw * pw - qw * qw)
    pw2, qw2, pwqw = 1 - 2 * pw * pw, 1 - 2 * qw * qw, 2 * pw * qw
    return np.stack([pw2 * x1 + pwqw * x2 + pw * ra * x3,
                     pwqw * x1 + qw2 * x2 - qw * ra * x3,
                     -pw * ra * x1 + qw * ra * x2 + (pw2 + qw2 - 1) * x3], -1)


def ecl_to_eq(xyz):
    c, s = math.cos(EPS0), math.sin(EPS0)
    return np.stack([xyz[:, 0], c * xyz[:, 1] - s * xyz[:, 2], s * xyz[:, 1] + c * xyz[:, 2]], -1)


def apparent(geo_fn, jd, pn):
    g = geo_fn(jd)
    for _ in range(2):
        g = geo_fn(jd - np.linalg.norm(g, axis=1) / C_KM_D)
    m = np.array([erfa.pnm06a(j, 0.0) if pn == "06" else erfa.pnm80(j, 0.0) for j in jd])
    return np.einsum("nij,nj->ni", m, g)


def main():
    rows = np.array([[float(x) for x in l.split(",")] for l in open(FIX) if not l.startswith("#")])
    jd = rows[:, 0]
    ra, dec = np.radians(rows[:, 1]), np.radians(rows[:, 2])
    ref = np.stack([np.cos(dec) * np.cos(ra), np.cos(dec) * np.sin(ra), np.sin(dec)], -1)
    spk = SPK.open(BSP)

    def de_geo(j):
        return (spk[3, 301].compute(j) - spk[3, 399].compute(j)).T

    def earth_vel(j):  # barycentric, km/day
        return (spk[0, 3].compute_and_differentiate(j)[1] + spk[3, 399].compute_and_differentiate(j)[1]).T

    series = elp.load()

    def elp_geo(j):
        return ecl_to_eq(elp_ecl_j2000(series, j))

    for name, fn in (("DE440s", de_geo), ("ELP/MPP02 full", elp_geo)):
        for pn in ("06", "80"):
            e = sep(apparent(fn, jd, pn), ref)
            print(f"{name:15s} pnm{pn}: max {e.max():.4f} rms {np.sqrt((e ** 2).mean()):.4f} arcsec")

    # Horizons delta definition.
    g = de_geo(jd)
    tau = np.linalg.norm(g, axis=1) / C_KM_D
    g_lt = de_geo(jd - tau)
    plain = np.linalg.norm(g_lt, axis=1) - rows[:, 3] * AU_KM
    bary = np.linalg.norm(g_lt - earth_vel(jd) * tau[:, None], axis=1) - rows[:, 3] * AU_KM
    print(f"DE440s |geo(t-tau)| - delta: max |{np.abs(plain).max():.3f}| km; "
          f"|geo(t-tau) - v_E tau| - delta: max |{np.abs(bary).max():.4f}| km")

    # Frame tie fit: ELP (J2000 ecliptic, IAU 2006 obliquity) vs DE440s ICRF,
    # geometric, dense sampling 1950-2050. Small rotation x' = x + w cross x.
    jj = np.linspace(2433282.5, 2469807.5, 4000)
    a = elp_geo(jj)
    b = de_geo(jj)
    au = a / np.linalg.norm(a, axis=1)[:, None]
    bu = b / np.linalg.norm(b, axis=1)[:, None]
    d = (bu - au).reshape(-1)
    # w cross x = -[x]_x w
    m = np.zeros((len(au), 3, 3))
    m[:, 0, 1], m[:, 0, 2] = au[:, 2], -au[:, 1]
    m[:, 1, 0], m[:, 1, 2] = -au[:, 2], au[:, 0]
    m[:, 2, 0], m[:, 2, 1] = au[:, 1], -au[:, 0]
    w, *_ = np.linalg.lstsq(m.reshape(-1, 3), d, rcond=None)
    w_as = w / AS
    before = sep(a, b)
    aw = au + np.cross(np.broadcast_to(w, au.shape), au)
    after = sep(aw, b)
    print(f"frame tie ELP->ICRS rotation vector (arcsec): {w_as[0]:+.4f} {w_as[1]:+.4f} {w_as[2]:+.4f}")
    print(f"  geometric ELP vs DE440s 1950-2050: max {before.max():.4f} rms {np.sqrt((before ** 2).mean()):.4f}"
          f" -> after tie max {after.max():.4f} rms {np.sqrt((after ** 2).mean()):.4f} arcsec")
    dr = np.linalg.norm(a, axis=1) - np.linalg.norm(b, axis=1)
    print(f"  distance ELP - DE440s: max |{np.abs(dr).max():.4f}| km, mean {dr.mean():+.4f} km")


if __name__ == "__main__":
    main()
