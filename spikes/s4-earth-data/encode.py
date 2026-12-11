"""S4 disk cost: re-encode each DEM a few ways, measure bytes per km^2, extrapolate.

The two lidar collections each cover only part of tile x43y450 (2020 QL1 the mountains,
2023 Salt Lake County the valley floor), so they are merged (2023 wins where both exist)
into one ~100 km^2 1 m tile that mixes mountain and urban valley terrain.
"""
import json
import os
from pathlib import Path

import numpy as np
import rasterio
from pyproj import Geod

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
RAW = STW / "raw"
ENC = STW / "spikes/s4/enc"
HERE = Path(__file__).resolve().parent
COP = RAW / "copernicus_glo30/Copernicus_DSM_COG_10_N40_00_W112_00_DEM.tif"
L20 = RAW / "usgs_3dep_1m/USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20.tif"
L23 = RAW / "usgs_3dep_1m/USGS_1M_12_x43y450_UT_2023SaltLakeCo_C24.tif"
MERGED = STW / "spikes/s4/lidar_x43y450_merged_1m.tif"

SLV_KM2 = 1300.0          # Salt Lake Valley floor plus Wasatch/Oquirrh foothills (assumption, see README)
GLOBAL_LAND_KM2 = 148.9e6  # all land incl. Antarctica and Greenland

ENCODINGS = {
    "float32_none": dict(dtype="float32"),
    "float32_deflate_pred3": dict(dtype="float32", compress="deflate", predictor=3, zlevel=6),
    "float32_zstd_pred3": dict(dtype="float32", compress="zstd", predictor=3, zstd_level=9),
    "lerc_zstd_1cm": dict(dtype="float32", compress="lerc_zstd", max_z_error=0.01),
    "lerc_zstd_10cm": dict(dtype="float32", compress="lerc_zstd", max_z_error=0.10),
}


def merge_lidar():
    if MERGED.exists():
        return
    with rasterio.open(L20) as a, rasterio.open(L23) as b:
        za, zb = a.read(1), b.read(1)
        va, vb = (za != a.nodata) & (za > -1e4), (zb != b.nodata) & (zb > -1e4)
        prof = a.profile
    z = np.where(vb, zb, np.where(va, za, np.nan)).astype(np.float32)
    # interior 10000 x 10000 (drop the 6 m overlap the 3DEP tiles carry on each side)
    z = z[6:10006, 6:10006]
    tr = prof["transform"]
    prof.update(width=10000, height=10000, nodata=np.nan, compress="zstd", predictor=3,
                transform=rasterio.Affine(tr.a, tr.b, tr.c + 6 * tr.a, tr.d, tr.e, tr.f + 6 * tr.e))
    with rasterio.open(MERGED, "w", **prof) as dst:
        dst.write(z, 1)


def encode(z, prof, name, km2):
    ENC.mkdir(parents=True, exist_ok=True)
    out = {"posts": int(z.size), "km2": km2, "posts_per_km2": z.size / km2}
    for enc, opts in ENCODINGS.items():
        p = ENC / f"{name}_{enc}.tif"
        if not p.exists():
            kw = dict(driver="GTiff", width=z.shape[1], height=z.shape[0], count=1, crs=prof["crs"],
                      transform=prof["transform"], nodata=prof.get("nodata"), tiled=True,
                      blockxsize=512, blockysize=512, BIGTIFF="IF_SAFER")
            kw.update(opts)
            with rasterio.open(p, "w", **kw) as dst:
                dst.write(z.astype(np.float32), 1)
        b = p.stat().st_size
        out[enc] = {"bytes": b, "bytes_per_km2": b / km2, "bits_per_post": 8 * b / z.size}
    return out


def main():
    res = {"slv_km2_assumed": SLV_KM2, "global_land_km2": GLOBAL_LAND_KM2}
    geod = Geod(ellps="WGS84")

    with rasterio.open(COP) as src:
        zc = src.read(1)
        pc = src.profile
    cop_km2 = abs(geod.polygon_area_perimeter([-112, -111, -111, -112], [40, 40, 41, 41])[0]) / 1e6
    res["copernicus_30m"] = encode(zc, pc, "copernicus_N40W112", cop_km2)
    res["copernicus_30m"]["downloaded_bytes"] = COP.stat().st_size
    res["copernicus_30m"]["downloaded_bytes_per_km2"] = COP.stat().st_size / cop_km2

    merge_lidar()
    with rasterio.open(MERGED) as src:
        zl = src.read(1)
        pl = src.profile
    res["lidar_merged_nodata_fraction"] = float(np.isnan(zl).mean())
    res["lidar_1m"] = encode(zl, pl, "lidar_x43y450_1m", 100.0)
    dl = (L20.stat().st_size + L23.stat().st_size)
    res["lidar_1m"]["downloaded_bytes_two_partial_tiles"] = dl

    # Measured global size of Copernicus GLO-30 (global_size.py)
    listing = STW / "spikes/s4/copernicus_glo30_listing.jsonl"
    if listing.exists():
        rows = [json.loads(l) for l in listing.read_text().splitlines()]
        res["copernicus_global_measured"] = {"tiles": sum(r["n_dem"] for r in rows),
                                             "dem_bytes": sum(r["dem_bytes"] for r in rows),
                                             "all_object_bytes": sum(r["all_bytes"] for r in rows)}

    ext = {}
    for enc in ENCODINGS:
        c = res["copernicus_30m"][enc]["bytes_per_km2"]
        l1 = res["lidar_1m"][enc]["bytes_per_km2"]
        ext[enc] = {
            "slv_30m_GB": c * SLV_KM2 / 1e9,
            "slv_1m_GB": l1 * SLV_KM2 / 1e9,
            "slv_0p5m_GB_naive_4x": 4 * l1 * SLV_KM2 / 1e9,
            "global_land_30m_GB_at_40N_density": c * GLOBAL_LAND_KM2 / 1e9,
            "global_land_1m_TB": l1 * GLOBAL_LAND_KM2 / 1e12,
        }
    res["extrapolation"] = ext
    (HERE / "disk_results.json").write_text(json.dumps(res, indent=1))
    print(json.dumps(res, indent=1))


if __name__ == "__main__":
    main()
