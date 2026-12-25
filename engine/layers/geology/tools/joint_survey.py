"""Attitude and spacing of the rock structure at Mount Olympus, for src/joints.rs.

1. Bedding symbols of the Utah Geological Survey's Sugar House map (M-285DM) within 2 km.
2. Planar facets steeper than 45 degrees in the 1 m lidar: density of poles over uniform.
3. On the lidar's bedding slabs: how often a cleft of a given depth crosses a line along strike
   (dip joints) and down the dip (strike joints).

python layers/geology/tools/joint_survey.py [LIDAR.tif]     (about 2 minutes, 2 GB)
"""
import json
import math
import sys
import urllib.parse
import urllib.request

import numpy as np
import rasterio
from rasterio.windows import from_bounds
from scipy.ndimage import gaussian_filter, gaussian_filter1d, map_coordinates

LAT, LON = 40.6566, -111.7712
E0, N0 = 434805.0, 4500923.0  # the same point, UTM 12N (EPSG:26912)
TIF = "/data/stw/raw/usgs_3dep_1m/USGS_1M_12_x43y451_UT_2023SaltLakeCo_C24.tif"
MAP = "https://webmaps.geology.utah.gov/arcgis/rest/services/GeolMap/7_5_Quads/MapServer/3176/query"


def pole(dip, az):
    d, a = math.radians(dip), math.radians(az)
    return np.array([math.sin(a) * math.sin(d), math.cos(a) * math.sin(d), math.cos(d)])


def attitude(v):
    return math.degrees(math.acos(v[2])), math.degrees(math.atan2(v[0], v[1])) % 360


def mapped():
    box = f"{LON - 0.03},{LAT - 0.02},{LON + 0.03},{LAT + 0.02}"
    q = dict(geometry=box, geometryType="esriGeometryEnvelope", inSR=4326, outSR=4326, outFields="*", where="1=1", f="json")
    d = json.load(urllib.request.urlopen(MAP + "?" + urllib.parse.urlencode(q), timeout=60))
    p = []
    for f in d["features"]:
        a, g = f["attributes"], f["geometry"]
        r = math.hypot((g["x"] - LON) * 84.6, (g["y"] - LAT) * 111.0)
        if a["Type"] == "Bedding" and a["Subtype"] == "inclined" and r < 2:
            p.append(pole(a["DipAngle"], a["DipDirection"]))
    m = np.mean(p, 0)
    r = np.linalg.norm(m)
    print("map: %d bedding symbols, mean dip %.1f toward %.1f, Fisher K %.0f" % (len(p), *attitude(m / r), 1 / (1 - r)))


def facets(z):
    g = gaussian_filter(z, 2.5)
    gy, gx = np.gradient(g)
    n = np.stack([-gx, gy, np.ones_like(g)], -1)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    bend = sum(d * d for k in range(3) for d in np.gradient(n[..., k]))
    steep = n[..., 2] < math.cos(math.radians(45))
    v = n[steep & (bend < np.quantile(bend[steep], 0.3))]
    v = v[np.random.default_rng(1).choice(len(v), 60000, p=(1 / v[:, 2]) / (1 / v[:, 2]).sum())]
    k = np.arange(4000) + 0.5
    s = np.sqrt(1 - (k / 4000) ** 2)
    c = np.stack([s * np.cos(k * math.pi * (1 + 5**0.5)), s * np.sin(k * math.pi * (1 + 5**0.5)), k / 4000], 1)
    lim = math.cos(math.radians(8))
    dens = sum((np.abs(v[i : i + 6000] @ c.T) > lim).sum(0) for i in range(0, 60000, 6000)) / (60000 * (1 - lim))
    found = []
    for i in np.argsort(-dens):
        if all(abs(c[i] @ c[j]) < math.cos(math.radians(22)) for j in found):
            found.append(i)
            print("lidar facets: dip %.1f toward %.1f, %.1f times uniform" % (*attitude(c[i]), dens[i]))
        if len(found) == 4:
            return c[found[0]]


def clefts(z, bed):
    dip, az = (math.radians(x) for x in attitude(bed))
    s, t = np.array([math.cos(az), -math.sin(az)]), np.array([math.sin(az), math.cos(az)])
    a = np.arange(-1150, 1150, 1.0)
    u, v = np.meshgrid(a, a * math.cos(dip))  # 1 m on the slab
    y, x = z.shape[0] / 2 - (u * s[1] + v * t[1]), z.shape[1] / 2 + u * s[0] + v * t[0]
    ok = (y > 1) & (x > 1) & (y < z.shape[0] - 2) & (x < z.shape[1] - 2)
    h = (map_coordinates(z, [y, x], order=1, mode="nearest") + v * math.tan(dip)) * math.cos(dip)
    slab = ok & (np.hypot(*np.gradient(gaussian_filter(h, 12))) < math.tan(math.radians(15)))
    for name, ax in (("along strike", 1), ("down the dip", 0)):
        for sm, deep in ((1, 0.3), (1, 1.0), (2, 1.0), (2, 2.0), (4, 2.0)):
            q = gaussian_filter1d(gaussian_filter1d(h, sm, axis=ax), 3.0, axis=1 - ax)
            r = np.moveaxis(q - gaussian_filter1d(q, 5 * sm, axis=ax), ax, 1)[::7]
            k = np.moveaxis(slab, ax, 1)[::7]
            low = (r[:, 1:-1] < r[:, :-2]) & (r[:, 1:-1] <= r[:, 2:]) & (r[:, 1:-1] < -deep) & k[:, 1:-1]
            print("clefts %s, smoothed %d m, deeper than %.1f m: one every %.0f m" % (name, sm, deep, k.sum() / max(low.sum(), 1)))


with rasterio.open(sys.argv[1] if len(sys.argv) > 1 else TIF) as f:
    b = f.bounds
    z = f.read(1, window=from_bounds(E0 - 1500, max(N0 - 1500, b.bottom + 1), E0 + 1500, N0 + 1500, f.transform)).astype(np.float64)
mapped()
clefts(z, facets(z))
