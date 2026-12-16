"""Reference vectors for planet-shape geodetic conversions (planet-shape-0002).

Two independent references:
  1. mpmath at 60 significant digits: the forward formula evaluated exactly,
     and the inverse solved by fixed-point iteration to convergence. This is
     treated as truth.
  2. PROJ (pyproj) with an explicit pipeline `unitconvert + cart +ellps=WGS84`:
     a pure ellipsoid conversion, no datum transformation can sneak in
     (S4 lesson: name target frames explicitly).

Writes tests/fixtures/geodetic_wgs84.csv (committed) and prints how far PROJ
is from the mpmath truth.

Usage: /data/stw/.venv/bin/python make_geodetic_fixture.py
"""

import csv
import math
import os
import random

import mpmath as mp
import pyproj

mp.mp.dps = 60
A = mp.mpf(6378137)
INV_F = mp.mpf("298.257223563")
F = 1 / INV_F
E2 = F * (2 - F)

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "tests", "fixtures", "geodetic_wgs84.csv")


def fwd(lat_deg, lon_deg, h):
    lat, lon, h = mp.radians(mp.mpf(lat_deg)), mp.radians(mp.mpf(lon_deg)), mp.mpf(h)
    n = A / mp.sqrt(1 - E2 * mp.sin(lat) ** 2)
    return (
        (n + h) * mp.cos(lat) * mp.cos(lon),
        (n + h) * mp.cos(lat) * mp.sin(lon),
        (n * (1 - E2) + h) * mp.sin(lat),
    )


def inv(x, y, z):
    x, y, z = mp.mpf(x), mp.mpf(y), mp.mpf(z)
    p = mp.sqrt(x * x + y * y)
    lat = mp.atan2(z, p * (1 - E2))
    for _ in range(200):
        n = A / mp.sqrt(1 - E2 * mp.sin(lat) ** 2)
        new = mp.atan2(z + E2 * n * mp.sin(lat), p)
        if abs(new - lat) < mp.mpf(10) ** -55:
            lat = new
            break
        lat = new
    s, c = mp.sin(lat), mp.cos(lat)
    h = p * c + z * s - A * mp.sqrt(1 - E2 * s * s)
    return mp.degrees(lat), mp.degrees(mp.atan2(y, x)), h


def points():
    rng = random.Random(20261210)
    pts = []
    # Edge cases: poles, equator, antimeridian, height extremes, Twin Peaks.
    for lat in (90.0, -90.0, 0.0, 89.999999, -89.999999, 45.0, 40.5958):
        for lon in (0.0, 180.0, -180.0, 179.9999999, -179.9999999, 90.0, -111.7311):
            for h in (-11000.0, 0.0, 3453.0, 1.0e7, 1.0e8):
                pts.append((lat, lon, h))
    # Random: uniform on the sphere, heights log-uniform up to 1e8 m plus negatives.
    while len(pts) < 1000:
        lat = math.degrees(math.asin(rng.uniform(-1.0, 1.0)))
        lon = rng.uniform(-180.0, 180.0)
        r = rng.random()
        if r < 0.2:
            h = rng.uniform(-11000.0, 0.0)
        else:
            h = 10 ** rng.uniform(-3.0, 8.0)
        pts.append((lat, lon, h))
    return pts


def main():
    proj_fwd = pyproj.Transformer.from_pipeline(
        "+proj=pipeline +step +proj=unitconvert +xy_in=deg +xy_out=rad +step +proj=cart +ellps=WGS84"
    )
    rows = []
    worst_fwd = worst_inv = 0.0
    for lat, lon, h in points():
        X = fwd(lat, lon, h)
        xf = [float(v) for v in X]  # exact truth rounded to f64: the inverse input
        tl, tn, th = inv(*xf)
        # Self-check of the mpmath inverse: forward of it reproduces the input.
        back = fwd(tl, tn, th)
        assert max(abs(b - mp.mpf(v)) for b, v in zip(back, xf)) < mp.mpf(10) ** -30
        # Inverse truth of the rounded input, so the test compares like with like.
        px, py, pz = proj_fwd.transform(lon, lat, h)
        pn, pl, ph = proj_fwd.transform(*xf, direction="INVERSE")
        worst_fwd = max(worst_fwd, math.dist((px, py, pz), xf))
        # PROJ inverse error in metres: lat/lon converted via radii at that point.
        m_lat = math.radians(pl - float(tl)) * (6.4e6 + float(th))
        m_lon = math.radians(((pn - float(tn) + 180) % 360) - 180) * (6.4e6 + float(th)) * math.cos(math.radians(pl))
        worst_inv = max(worst_inv, math.hypot(m_lat, m_lon, ph - float(th)))
        rows.append(
            [repr(lat), repr(lon), repr(h)]
            + [repr(v) for v in xf]
            + [mp.nstr(tl, 25), mp.nstr(tn, 25), mp.nstr(th, 25)]
            + [repr(px), repr(py), repr(pz), repr(pl), repr(pn), repr(ph)]
        )
    with open(OUT, "w", newline="") as f:
        f.write("# planet-shape-0002 reference vectors. WGS84 a=6378137, 1/f=298.257223563.\n")
        f.write("# lat,lon,h: input (deg, deg, m). x,y,z: exact forward (mpmath 60 digits) rounded to f64.\n")
        f.write("# tlat,tlon,th: exact inverse (mpmath) of the f64 x,y,z. proj_*: PROJ 9.8.1 cart +ellps=WGS84.\n")
        w = csv.writer(f)
        w.writerow(["lat", "lon", "h", "x", "y", "z", "tlat", "tlon", "th",
                    "proj_x", "proj_y", "proj_z", "proj_lat", "proj_lon", "proj_h"])
        w.writerows(rows)
    print(f"wrote {len(rows)} rows to {os.path.relpath(OUT)}")
    print(f"PROJ {pyproj.proj_version_str} vs mpmath: forward max {worst_fwd:.3e} m, inverse max {worst_inv:.3e} m")
    print("(PROJ's cart inverse is a one-step Bowring approximation: about 1.5e-6 m at -11 km, 6e-3 m below 1e6 m,")
    print(" 0.19 m at 1e7 m. It is a forward reference only; mpmath is the inverse truth.)")


if __name__ == "__main__":
    main()
