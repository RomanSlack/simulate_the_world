#!/usr/bin/env python3
"""ERFA reference places for the night-sky-twin-peaks astrometry check (celestial-0007).

Reads the point-star file written by build_stars.py, propagates every star to
2026-01-18 06:00 UTC with ERFA pmsafe, and computes its observed azimuth and elevation
at Twin Peaks (40.659 N, 111.660 W, 3,456 m) with ERFA atco13 (IAU 2006/2000A, UT1 = UTC,
no polar motion, refraction off: the engine's refraction is applied to these places by
the bench, so the comparison measures the rendering and the astrometric chain, not two
refraction models). Writes one row per star above 10 deg: index in the star file,
azimuth (N through E), elevation, radians.

  python3 tools/erfa_night_altaz.py $STW_DATA/derived/celestial/stars_v8_research.bin OUT.csv

The output derives from CC BY-NC catalogues: keep it under $STW_DATA, not in git.
Needs pyerfa and numpy (e.g. /data/stw/tools/venv-sky2).
"""
import struct
import sys

import erfa
import numpy as np


def main():
    src, out = sys.argv[1], sys.argv[2]
    raw = open(src, "rb").read()
    assert raw[:8] == b"STWSTARS"
    version, n = struct.unpack("<II", raw[8:16])
    assert version == 1 and len(raw) == 16 + 72 * n
    rec = np.dtype([("id", "<u4"), ("src", "u1"), ("pad", "V3"), ("ra", "<f8"), ("dec", "<f8"), ("epoch", "<f8"),
                    ("pmra", "<f8"), ("pmde", "<f8"), ("plx", "<f8"), ("rv", "<f8"), ("v", "<f4"), ("bv", "<f4")])
    s = np.frombuffer(raw[16:], dtype=rec)
    utc1, utc2 = erfa.dtf2d("UTC", 2026, 1, 18, 6, 0, 0.0)
    tai1, tai2 = erfa.utctai(utc1, utc2)
    tt1, tt2 = erfa.taitt(tai1, tai2)
    mas = np.pi / 180 / 3600e3
    pmr = s["pmra"] * mas / np.cos(s["dec"])
    ra2, dec2, *_ = erfa.pmsafe(s["ra"], s["dec"], pmr, s["pmde"] * mas, s["plx"] * 1e-3, s["rv"],
                                s["epoch"], 0.0, tt1, tt2)
    aob, zob, *_ = erfa.atco13(ra2, dec2, 0.0, 0.0, 0.0, 0.0, utc1, utc2, 0.0,
                               np.radians(-111.660), np.radians(40.659), 3456.0, 0.0, 0.0,
                               0.0, 0.0, 0.0, 0.55)
    el = np.pi / 2 - zob
    keep = np.nonzero(el > np.radians(10.0))[0]
    with open(out, "w") as f:
        f.write(f"# ERFA {erfa.__version__} pmsafe + atco13 at Twin Peaks (40.659 N, 111.660 W, 3456 m), "
                "2026-01-18 06:00 UTC, UT1=UTC, no refraction\n# index,az_rad,el_rad\n")
        for i in keep:
            f.write(f"{i},{float(aob[i])!r},{float(el[i])!r}\n")
    print(f"{len(keep)} of {n} stars above 10 deg -> {out}")


if __name__ == "__main__":
    main()
