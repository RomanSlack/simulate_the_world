#!/usr/bin/env python3
"""celestial-0003: the DE440 Moon against the Horizons fixture.

1. DE440s (JPL, Park et al. 2021): geocentric Moon from the SPK segments
   (3 -> 301) - (3 -> 399), light time applied, rotated to the true equator
   and equinox of date with ERFA (pnm06a, IAU 2006/2000A; and pnm80). This is
   the floor any series fitted to DE440 can reach through the same chain.
2. What Horizons' "delta" is: the light-time range |Moon_bary(t - tau) -
   Earth_bary(t)|, which differs from the geocentric distance by up to
   v_earth * tau = 38 km.

(celestial-0003 also compared the full ELP/MPP02 series here; that path was
removed with the ELP tables by celestial-0009.)

Inputs: $STW_DATA/raw/celestial/jpl_de440s/de440s.bsp (sha256 in `tools/jpl_de440s_manifest.json`),
tests/fixtures/horizons_geo_moon.csv.
Needs numpy, jplephem (MIT) and pyerfa (BSD-3). Offline evaluation only.

Run: python3 -I layers/celestial/tools/moon_paths_check.py
"""

import math
import os

import numpy as np

import erfa
from jplephem.spk import SPK

HERE = os.path.dirname(os.path.abspath(__file__))

DATA = os.environ.get("STW_DATA", "/data/stw")
BSP = os.path.join(DATA, "raw", "celestial", "jpl_de440s", "de440s.bsp")
FIX = os.path.join(HERE, "..", "tests", "fixtures", "horizons_geo_moon.csv")
AS = math.pi / 648000.0
C_KM_D = 299792.458 * 86400.0
AU_KM = 149597870.700


def sep(a, b):
    a = a / np.linalg.norm(a, axis=1)[:, None]
    b = b / np.linalg.norm(b, axis=1)[:, None]
    return np.arctan2(np.linalg.norm(np.cross(a, b), axis=1), (a * b).sum(1)) / AS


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

    for pn in ("06", "80"):
        e = sep(apparent(de_geo, jd, pn), ref)
        print(f"DE440s pnm{pn}: max {e.max():.4f} rms {np.sqrt((e ** 2).mean()):.4f} arcsec")

    # Horizons delta definition.
    g = de_geo(jd)
    tau = np.linalg.norm(g, axis=1) / C_KM_D
    g_lt = de_geo(jd - tau)
    plain = np.linalg.norm(g_lt, axis=1) - rows[:, 3] * AU_KM
    bary = np.linalg.norm(g_lt - earth_vel(jd) * tau[:, None], axis=1) - rows[:, 3] * AU_KM
    print(f"DE440s |geo(t-tau)| - delta: max |{np.abs(plain).max():.3f}| km; "
          f"|geo(t-tau) - v_E tau| - delta: max |{np.abs(bary).max():.4f}| km")


if __name__ == "__main__":
    main()
