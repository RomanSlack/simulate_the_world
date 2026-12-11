"""Pick 1 km x 1 km sample windows per terrain class, automatically and reproducibly.

Candidates are 1 km cells (UTM 12N, km-aligned) that
  * are fully covered by the UGS/UGRC 2013-2014 Wasatch Front 0.5 m lidar (from the VRT's
    tile list), so every window has 0.5 m data,
  * are natural by present land cover: ESA WorldCover 2021 has 0% built-up (50) and 0% cropland
    (40) in the cell and at least 97% tree/shrub/grass/moss/bare (10, 20, 30, 100, 60),
  * fall in one terrain class by Copernicus 30 m statistics (median slope and median height).

Classes are slope/height PROXIES, not geomorphic mapping (no geologic map is used):
  valley_floor   median slope < 2 deg,      height < 1,450 m (below the Provo shoreline)
  alluvial_fan   median slope 2 to 8 deg,   height 1,350 to 1,800 m
  foothill       median slope 12 to 22 deg, height 1,500 to 2,300 m
  steep_mountain median slope > 30 deg,     height 1,800 to 3,000 m
  alpine         median slope > 20 deg,     height >= 3,000 m (Twin Peaks landing zone)
Writes windows.json next to this script (small, committed). Up to N per class, spread out
by taking a deterministic stride through the sorted candidate list.
"""
import json
import re
import sys
import urllib.request
from pathlib import Path

import numpy as np
import rasterio
from pyproj import Transformer
from rasterio.windows import from_bounds
from scipy.ndimage import map_coordinates

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from common import COP, UGS_VRT, WORK  # noqa: E402

HERE = Path(__file__).resolve().parent
WC_URL = "https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/ESA_WorldCover_10m_2021_v200_N39W114_Map.tif"
N_PER_CLASS = 4
CLASSES = {
    "valley_floor": dict(slope=(0, 2), h=(0, 1450)),
    "alluvial_fan": dict(slope=(2, 8), h=(1350, 1800)),
    "foothill": dict(slope=(12, 22), h=(1500, 2300)),
    "steep_mountain": dict(slope=(30, 90), h=(1800, 3000)),
    "alpine": dict(slope=(20, 90), h=(3000, 5000)),
}


def ugs_coverage_km():
    """Set of (E_km, N_km) 1 km cells fully inside some 0.5 m source tile of the VRT."""
    cache = WORK / "ugs_vrt.xml"
    if not cache.exists():
        cache.parent.mkdir(parents=True, exist_ok=True)
        cache.write_bytes(urllib.request.urlopen(UGS_VRT, timeout=120).read())
    xml = cache.read_text()
    gt = [float(v) for v in re.search(r"<GeoTransform>(.*?)</GeoTransform>", xml).group(1).split(",")]
    cells = set()
    for m in re.finditer(r'<DstRect xOff="(\d+)" yOff="(\d+)" xSize="(\d+)" ySize="(\d+)"', xml):
        xo, yo, xs, ys = map(int, m.groups())
        e0, e1 = gt[0] + xo * gt[1], gt[0] + (xo + xs) * gt[1]
        n1, n0 = gt[3] + yo * gt[5], gt[3] + (yo + ys) * gt[5]
        for ek in range(int(np.ceil(e0 / 1000)), int(np.floor(e1 / 1000))):
            for nk in range(int(np.ceil(n0 / 1000)), int(np.floor(n1 / 1000))):
                cells.add((ek, nk))
    return cells


def main():
    cov = ugs_coverage_km()
    # Copernicus N40 W112 tile limits the search to lat 40-41, lon -112 to -111.
    to_ll = Transformer.from_crs("EPSG:26912", "EPSG:4326", always_xy=True)
    with rasterio.open(COP) as s:
        cop = s.read(1).astype(np.float64)
        inv = ~s.transform
    with rasterio.Env(GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR"):
        wc_src = rasterio.open("/vsicurl/" + WC_URL)
        cands = {c: [] for c in CLASSES}
        sub = np.arange(15, 1000, 30.0)  # 30 m grid inside the cell for Copernicus stats
        for ek, nk in sorted(cov):
            e = ek * 1000 + sub
            n = nk * 1000 + sub
            E, N = np.meshgrid(e, n)
            lon, lat = to_ll.transform(E, N)
            if lon.min() < -112 or lon.max() > -111 or lat.min() < 40 or lat.max() > 41:
                continue
            col, row = inv * (lon, lat)
            z = map_coordinates(cop, [row - 0.5, col - 0.5], order=1)
            gy, gx = np.gradient(z, 30.0)
            sl = float(np.median(np.degrees(np.arctan(np.hypot(gx, gy)))))
            h = float(np.median(z))
            cls = [c for c, r in CLASSES.items() if r["slope"][0] <= sl < r["slope"][1] and r["h"][0] <= h < r["h"][1]]
            if not cls:
                continue
            lo, la = to_ll.transform([ek * 1000, ek * 1000 + 1000], [nk * 1000, nk * 1000 + 1000])
            w = from_bounds(min(lo), min(la), max(lo), max(la), wc_src.transform).round_offsets().round_lengths()
            wc = wc_src.read(1, window=w)
            frac = {k: float((wc == k).mean()) for k in (10, 20, 30, 40, 50, 60, 100)}
            natural = frac[10] + frac[20] + frac[30] + frac[60] + frac[100]
            if frac[40] > 0 or frac[50] > 0 or natural < 0.97:
                continue
            cands[cls[0]].append(dict(e_km=ek, n_km=nk, slope_med=round(sl, 1), h_med=round(h), tree=round(frac[10], 2)))
    out = {}
    for c, lst in cands.items():
        lst.sort(key=lambda d: (d["n_km"], d["e_km"]))
        stride = max(1, len(lst) // N_PER_CLASS)
        spread = lst[::stride] + [d for d in lst if d not in lst[::stride]]  # spread-out first, then the rest
        out[c] = {"n_candidates": len(lst), "windows": lst[::stride][:N_PER_CLASS], "ordered": spread,
                  # candidates inside tile x43y450, where 1 m 3DEP (2013 and 2020/2023) is also on disk
                  "in_x43y450": [d for d in lst if 430 <= d["e_km"] < 440 and 4490 <= d["n_km"] < 4500]}
        print(c, len(lst), out[c]["windows"])
    (HERE / "windows.json").write_text(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
