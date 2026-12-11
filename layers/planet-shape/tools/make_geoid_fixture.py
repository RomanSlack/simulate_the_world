"""Reference vectors for planet-shape geoid (planet-shape-0005).

Draws N area-uniform random points (seeded) plus named points, and evaluates
EGM2008 at each with GeographicLib's GeoidEval (2.5' grid, default cubic
interpolation, and -l bilinear). GeoidEval prints N to 0.1 mm.

GeoidEval was built from GeographicLib 2.5 into
/data/stw/tools/geographiclib-2.5 (see the layer README log).

Usage: /data/stw/.venv/bin/python -I make_geoid_fixture.py N OUT.csv
  committed fixture:  N = 1000, tests/fixtures/geoid_egm2008.csv
  bench reference:    N = 10000, out/planet-shape/geoid_ref_1e4.csv
"""

import math
import os
import random
import subprocess
import sys

GL = "/data/stw/tools/geographiclib-2.5"
GRIDS = os.path.join(os.environ.get("STW_DATA", "/data/stw"), "raw/egm2008/geoids")
NAMED = [
    ("twin_peaks", 40.5958, -111.7311),
    ("great_salt_lake", 41.1, -112.5),
    ("north_pole", 90.0, 0.0),
    ("south_pole", -90.0, 0.0),
    ("antimeridian", 10.0, 180.0),
]


def geoid_eval(points, linear):
    cmd = [os.path.join(GL, "bin/GeoidEval"), "-d", GRIDS, "-n", "egm2008-2_5"]
    if linear:
        cmd.append("-l")
    env = dict(os.environ, LD_LIBRARY_PATH=os.path.join(GL, "lib"))
    inp = "".join(f"{lat!r} {lon!r}\n" for lat, lon in points)
    out = subprocess.run(cmd, input=inp, capture_output=True, text=True, env=env, check=True).stdout
    vals = [float(v) for v in out.split()]
    assert len(vals) == len(points)
    return vals


def main():
    n, path = int(sys.argv[1]), sys.argv[2]
    rng = random.Random(0x47454F49 + n)
    pts = [(lat, lon) for _, lat, lon in NAMED]
    names = [name for name, _, _ in NAMED]
    for k in range(n):
        lat = math.degrees(math.asin(rng.uniform(-1.0, 1.0)))
        lon = rng.uniform(-180.0, 180.0)
        pts.append((lat, lon))
        names.append(f"p{k}")
    cubic = geoid_eval(pts, False)
    linear = geoid_eval(pts, True)
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "w") as f:
        f.write("# EGM2008 2.5' (GeographicLib egm2008-2_5.pgm) via GeoidEval 2.5; tools/make_geoid_fixture.py\n")
        f.write("name,lat_deg,lon_deg,n_cubic_m,n_bilinear_m\n")
        for name, (lat, lon), c, l in zip(names, pts, cubic, linear):
            f.write(f"{name},{lat!r},{lon!r},{c},{l}\n")
    print(f"wrote {len(pts)} rows to {path}")
    for name, (lat, lon), c in list(zip(names, pts, cubic))[: len(NAMED)]:
        print(f"  {name}: N = {c} m at {lat}, {lon}")


if __name__ == "__main__":
    main()
