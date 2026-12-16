"""S2 oracle vectors for planet-shape-0003.

For random (lat, lon), uniform on the sphere, records S2's level-30 cell
(face, i, j) from s2sphere 0.2.5 (a Python port of the C++ S2 library). The
latitude is read as GEODETIC (Mapping point 2): S2's unit point
(cos lat cos lon, cos lat sin lon, sin lat) is our geodetic normal, so our
`normal_to_key` must agree exactly at every level <= 30.

Usage:
  python make_s2_fixture.py 4000 ../tests/fixtures/s2_cells.csv          (committed)
  python make_s2_fixture.py 1000000 ../../../out/planet-shape/s2_cells_1e6.csv
"""

import math
import os
import random
import sys

import s2sphere


def main():
    n, out = int(sys.argv[1]), sys.argv[2]
    rng = random.Random(0x5332 + n)
    os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
    with open(out, "w") as f:
        f.write("# s2sphere 0.2.5 level-30 cells; lat read as geodetic. lat,lon in degrees (repr).\n")
        f.write("lat,lon,face,i,j\n")
        for k in range(n):
            lat = math.degrees(math.asin(rng.uniform(-1.0, 1.0)))
            lon = rng.uniform(-180.0, 180.0)
            if k < 8:  # poles and antimeridian
                lat, lon = [(90.0, 0.0), (-90.0, 0.0), (0.0, 180.0), (0.0, -180.0),
                            (45.0, 180.0), (-45.0, -180.0), (40.5958, -111.7311), (0.0, 0.0)][k]
            cell = s2sphere.CellId.from_lat_lng(s2sphere.LatLng.from_degrees(lat, lon))
            face, i, j, _ = cell.to_face_ij_orientation()
            f.write(f"{lat!r},{lon!r},{face},{i},{j}\n")
    print(f"wrote {n} rows to {out}")


if __name__ == "__main__":
    main()
