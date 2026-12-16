"""water-rivers-0001: how far is the 10 m D8 centreline from the channel the 1 m lidar shows?

For each 5 m step along the network reaches inside a lidar tile, search the perpendicular +-SEARCH m
on the 1 m bare-earth DTM (USGS 3DEP 1 m, Gaussian-smoothed at 1.5 m to suppress single-cell noise)
for the lowest point: that is the thalweg (in lidar DTMs the water surface or the interpolated
trough across it). The offset distribution is `rivers.centerline_err_m`; the thalweg points are
also the first version of the M2 centreline refinement (task water-rivers-0003).

Run: nice -n 19 /data/stw/tools/venv-rivers/bin/python -I validate_lidar.py
"""
import json
import os

import numpy as np

DATA = os.environ.get("STW_DATA", "/data/stw")
OUT = os.path.join(DATA, "derived/water-rivers/v1")
TILES = {  # 3DEP 1 m tiles already on disk (terrain layer downloads), UTM 12N NAD83
    "x43y450 (Big and Little Cottonwood, 2020 QL1)": "USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20.tif",
    "x44y450 (upper Big Cottonwood, 2020 QL1)": "USGS_1M_12_x44y450_UT_StatewideNCentral_2020_A20.tif",
    "x43y451 (Mill Creek mouth and benches, 2023 SLCo)": "USGS_1M_12_x43y451_UT_2023SaltLakeCo_C24.tif",
}
SEARCH = 40.0
STEP = 5.0
MIN_AREA = 2.3   # wet-in-June channels only


def main():
    import geopandas as gpd
    import rasterio
    from scipy import ndimage
    gdf = gpd.read_file(os.path.join(OUT, "reaches.gpkg"), layer="reaches")
    gdf = gdf[gdf.area_km2 >= MIN_AREA]
    result = {}
    allo = []
    for label, fn in TILES.items():
        with rasterio.open(os.path.join(DATA, "raw/usgs_3dep_1m", fn)) as s:
            z = s.read(1).astype(np.float32)
            tr = s.transform
            nod = s.nodata
        z[z == nod] = np.nan
        valid = np.isfinite(z)
        zf = ndimage.gaussian_filter(np.where(valid, z, np.nanmean(z)), 1.5)
        zf[~valid] = np.nan
        H, W = z.shape
        x0, y1 = tr.c, tr.f
        xmin, xmax, ymin, ymax = x0, x0 + W, y1 - H, y1
        sub = gdf.cx[xmin + SEARCH:xmax - SEARCH, ymin + SEARCH:ymax - SEARCH]
        offs, wid, by_mountain = [], [], {"mountain": [], "valley": []}
        for r in sub.itertuples():
            g = r.geometry
            for t in np.arange(STEP, g.length - STEP, STEP):
                p, a, b = g.interpolate(t), g.interpolate(t - STEP), g.interpolate(t + STEP)
                tx, ty = b.x - a.x, b.y - a.y
                n = np.hypot(tx, ty)
                if n == 0:
                    continue
                nx_, ny_ = -ty / n, tx / n
                s = np.arange(-SEARCH, SEARCH + 0.5, 1.0)
                cols = ((p.x + s * nx_) - x0).astype(int)
                rows = (y1 - (p.y + s * ny_)).astype(int)
                if cols.min() < 0 or rows.min() < 0 or cols.max() >= W or rows.max() >= H:
                    continue
                prof = zf[rows, cols]
                if not np.isfinite(prof).all():
                    continue
                k = int(np.argmin(prof))
                if k in (0, len(s) - 1):        # minimum on the search edge: not a channel trough here
                    continue
                o = abs(float(s[k]))
                offs.append(o)
                by_mountain["mountain" if r.z_dn >= 1600 else "valley"].append(o)
        o = np.array(offs)
        allo += offs
        result[label] = dict(points=len(o), median_m=float(np.median(o)) if len(o) else None,
                             p90_m=float(np.percentile(o, 90)) if len(o) else None,
                             within_5m=float((o <= 5).mean()) if len(o) else None,
                             mountain_median_m=float(np.median(by_mountain["mountain"])) if by_mountain["mountain"] else None,
                             valley_median_m=float(np.median(by_mountain["valley"])) if by_mountain["valley"] else None)
        print(label, result[label], flush=True)
    o = np.array(allo)
    result["all"] = dict(points=len(o), median_m=float(np.median(o)), p90_m=float(np.percentile(o, 90)),
                         within_5m=float((o <= 5).mean()))
    json.dump(result, open(os.path.join(OUT, "centerline_vs_lidar.json"), "w"), indent=1)
    print(result["all"])


if __name__ == "__main__":
    main()
