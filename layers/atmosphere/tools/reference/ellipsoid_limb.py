#!/usr/bin/env python3
"""How wrong is a sphere at the limb? (atmosphere-0006, spec open question 3)

For a camera at `H` above WGS84 at latitudes 0, 40.7 and 89.9 deg, cast the ray that is
tangent to the fitted sphere at tangent height `ht` in several azimuths, and find the
true minimum ellipsoidal height along it. The difference is the altitude error the
sphere makes at the limb's tangent point. Sphere choices: centre on the ellipsoid normal
through the nadir (so the camera's height and vertical are exact), radius = a fixed
6,371.3 km, the geocentric radius of the nadir, the Gaussian radius sqrt(M N), M, N.

Prints JSON. CPU only, a few seconds.
"""
import json
import sys

import numpy as np

A = 6378137.0
F = 1 / 298.257223563
E2 = F * (2 - F)


def geo2ecef(lat, lon, h):
    n = A / np.sqrt(1 - E2 * np.sin(lat) ** 2)
    return np.array([(n + h) * np.cos(lat) * np.cos(lon), (n + h) * np.cos(lat) * np.sin(lon), (n * (1 - E2) + h) * np.sin(lat)])


def ell_height(x):
    pr = np.hypot(x[..., 0], x[..., 1])
    lat = np.arctan2(x[..., 2], pr * (1 - E2))
    for _ in range(8):
        n = A / np.sqrt(1 - E2 * np.sin(lat) ** 2)
        h = np.where(np.abs(np.cos(lat)) > 1e-9, pr / np.cos(lat) - n, np.abs(x[..., 2]) - n * (1 - E2))
        lat = np.arctan2(x[..., 2], pr * (1 - E2 * n / (n + h)))
    n = A / np.sqrt(1 - E2 * np.sin(lat) ** 2)
    return np.where(np.abs(np.cos(lat)) > 1e-9, pr / np.cos(lat) - n, np.abs(x[..., 2]) - n * (1 - E2))


def min_height(p, d):
    ts = np.linspace(0, 4e7, 40001)
    hs = ell_height(p[None, :] + ts[:, None] * d[None, :])
    i = int(np.argmin(hs))
    ts = np.linspace(ts[max(i - 1, 0)], ts[min(i + 1, 40000)], 4001)
    return float(ell_height(p[None, :] + ts[:, None] * d[None, :]).min())


def radii(lat):
    s2 = np.sin(lat) ** 2
    m = A * (1 - E2) / (1 - E2 * s2) ** 1.5
    n = A / np.sqrt(1 - E2 * s2)
    return m, n


def run(lat_deg, cam_h, ht, azimuths):
    lat, lon = np.radians(lat_deg), 0.0
    up = np.array([np.cos(lat) * np.cos(lon), np.cos(lat) * np.sin(lon), np.sin(lat)])
    cam = geo2ecef(lat, lon, cam_h)
    nadir = geo2ecef(lat, lon, 0.0)
    m, n = radii(lat)
    east = np.array([-np.sin(lon), np.cos(lon), 0.0])
    north = np.cross(up, east)
    out = {"lat_deg": lat_deg, "M_km": m / 1e3, "N_km": n / 1e3, "geocentric_km": np.linalg.norm(nadir) / 1e3, "err_km": {}}
    for name, r in [("fixed_6371.3", 6371300.0), ("geocentric", np.linalg.norm(nadir)), ("gauss", np.sqrt(m * n)), ("M", m), ("N", n)]:
        c = nadir - r * up
        errs = []
        for az in np.radians(azimuths):
            hz = np.cos(az) * north + np.sin(az) * east
            rc = np.linalg.norm(cam - c)
            u = (cam - c) / rc
            s = (r + ht) / rc
            hz2 = hz - u * np.dot(hz, u)
            hz2 /= np.linalg.norm(hz2)
            d = -u * np.sqrt(1 - s * s) + hz2 * s  # sin(angle from nadir) = (r + ht) / rc
            errs.append(round((min_height(cam, d) - ht) / 1e3, 3))
        out["err_km"][name] = errs
    return out


def main():
    cam_h = float(sys.argv[1]) if len(sys.argv) > 1 else 400e3
    ht = float(sys.argv[2]) if len(sys.argv) > 2 else 20e3
    az = [0, 45, 90, 135, 180]
    res = {"camera_height_m": cam_h, "tangent_height_m": ht, "azimuth_deg_from_north": az,
           "cases": [run(lat, cam_h, ht, az) for lat in (0.0, 40.7, 89.9)]}
    print(json.dumps(res, indent=1))


if __name__ == "__main__":
    main()
