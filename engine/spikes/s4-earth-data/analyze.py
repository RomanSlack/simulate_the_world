"""S4 analysis: put Copernicus GLO-30 and USGS 3DEP 1 m lidar into WGS84/ITRF2014
ellipsoidal heights and measure how well they agree, with correct and naive datum handling.

Inputs come from fetch.py. Outputs: $STW_DATA/spikes/s4/ (arrays for figures) and
results.json next to this script.

Method: for every Copernicus pixel centre inside the lidar tile we compute where that
ground point sits in the lidar's frame (NAD83(2011) UTM 12N), take the mean of the 1 m
lidar cells inside the Copernicus cell footprint (box filter, bilinear between 1 m posts
so sub-metre shifts are smooth), convert both heights to ellipsoidal heights in ITRF2014
(= WGS84 G1762/G2139 to a few cm) and difference them. Two lidar collections cover the
tile: 2020 QL1 (mountain side, NAVD88 via GEOID12B) and 2023 Salt Lake County (valley
floor, NAVD88 via GEOID18). Where they overlap we also compare them to each other at 1 m.
"""
import json
import os
from pathlib import Path

import numpy as np
import pyproj
import rasterio
from pyproj import Geod, Transformer
from scipy import ndimage

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
RAW = STW / "raw"
OUT = STW / "spikes/s4"
HERE = Path(__file__).resolve().parent
COP = RAW / "copernicus_glo30/Copernicus_DSM_COG_10_N40_00_W112_00_DEM.tif"
WC = RAW / "esa_worldcover/worldcover2021_aoi_x43y450.tif"
FLM = RAW / "copernicus_glo30/Copernicus_DSM_COG_10_N40_00_W112_00_FLM.tif"  # 2 = original TanDEM-X (not filled)
# Datums verified from the project reports (fetch.py downloads them); the GeoTIFF headers only say "NAD83 / UTM 12N".
LIDARS = {
    "lidar2020_ql1": {"path": RAW / "usgs_3dep_1m/USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20.tif",
                      "geoid": "us_noaa_g2012bu0.tif", "wrong_geoid": "us_noaa_g2018u0.tif"},
    "lidar2023_slco": {"path": RAW / "usgs_3dep_1m/USGS_1M_12_x43y450_UT_2023SaltLakeCo_C24.tif",
                       "geoid": "us_noaa_g2018u0.tif", "wrong_geoid": "us_noaa_g2012bu0.tif"},
}

EPOCH = 2013.5  # mid TanDEM-X acquisition (2011-2015); a NAD83-fixed point moves ~2.5 cm/yr in ITRF
OPEN_CLASSES = (20, 30, 60)  # WorldCover shrubland, grassland, bare/sparse
WC_NAMES = {10: "tree", 20: "shrub", 30: "grass", 40: "crop", 50: "built", 60: "bare", 80: "water", 90: "wetland"}

pyproj.network.set_network_enabled(False)  # fail loudly instead of silently fetching or ballparking
pyproj.datadir.append_data_dir(str(STW / "proj"))


def geoid(grid):
    """Transformer whose z output is the geoid undulation N of `grid` at (lon, lat)."""
    return Transformer.from_pipeline(
        "+proj=pipeline +step +proj=unitconvert +xy_in=deg +xy_out=rad "
        f"+step +proj=vgridshift +grids={grid} +multiplier=1 "
        "+step +proj=unitconvert +xy_in=rad +xy_out=deg")


NAD_TO_ITRF = Transformer.from_crs("EPSG:6319", "EPSG:7912", always_xy=True, only_best=True)  # time-dependent Helmert
NAD_TO_UTM = Transformer.from_crs("EPSG:6318", "EPSG:6341", always_xy=True)  # NAD83(2011) / UTM 12N
UTM_TO_NAD = Transformer.from_crs("EPSG:6341", "EPSG:6318", always_xy=True)


def N(grid, lon, lat):
    return geoid(grid).transform(lon, lat, np.zeros_like(lon))[2]


def stats(d):
    d = d[np.isfinite(d)]
    if d.size == 0:
        return {"n": 0}
    med = np.median(d)
    return {
        "n": int(d.size),
        "mean": float(d.mean()),
        "median": float(med),
        "std": float(d.std()),
        "rmse": float(np.sqrt(np.mean(d ** 2))),
        "nmad": float(1.4826 * np.median(np.abs(d - med))),
        "p95_abs": float(np.percentile(np.abs(d), 95)),
        "p05": float(np.percentile(d, 5)),
        "p95": float(np.percentile(d, 95)),
    }


def load_lidar(path):
    with rasterio.open(path) as src:
        z = src.read(1).astype(np.float64)
        tr = src.transform
        nod = src.nodata
    valid = (z != nod) & (z > -1e4)
    return z, valid, tr


def box_mean_image(z, valid, w_px, h_px):
    """Mean over a w x h metre box centred on each 1 m post (Copernicus cell footprint)."""
    zs = ndimage.uniform_filter(np.where(valid, z, 0.0), size=(h_px, w_px), mode="constant")
    vs = ndimage.uniform_filter(valid.astype(np.float64), size=(h_px, w_px), mode="constant")
    with np.errstate(invalid="ignore", divide="ignore"):
        b = zs / vs
    b[vs < 0.999] = np.nan
    return b


def sample(img, tr, e, n, order=1):
    col = (e - tr.c) / tr.a - 0.5
    row = (n - tr.f) / tr.e - 0.5
    return ndimage.map_coordinates(img, [row, col], order=order, cval=np.nan)


def copernicus_grid():
    with rasterio.open(COP) as src:
        H = src.read(1).astype(np.float64)
        ctr = src.transform
    # AREA_OR_POINT=Point: GDAL already shifted the geotransform, so centres are at whole arc-seconds
    lon1 = ctr.c + (np.arange(H.shape[1]) + 0.5) * ctr.a
    lat1 = ctr.f + (np.arange(H.shape[0]) + 0.5) * ctr.e
    cs = np.where((lon1 > -111.835) & (lon1 < -111.69))[0]
    rs = np.where((lat1 > 40.555) & (lat1 < 40.655))[0]
    lon, lat = np.meshgrid(lon1[cs], lat1[rs])
    return lon, lat, H[np.ix_(rs, cs)]


def worldcover_masks(lon, lat):
    with rasterio.open(WC) as src:
        wc = src.read(1)
        wtr = src.transform
    c = ((lon - wtr.c) / wtr.a).astype(int)
    r = ((lat - wtr.f) / wtr.e).astype(int)
    win = np.stack([wc[r + dr, c + dc] for dr in (-1, 0, 1) for dc in (-1, 0, 1)])  # ~30 x 30 m
    open_ground = np.isin(win, OPEN_CLASSES).all(0)
    majority = np.array([np.bincount(win[:, i], minlength=101).argmax() for i in range(win.shape[1])])
    return open_ground, majority


def compare(name, spec, lon, lat, H_cop, h_cop, shape, cell_w, cell_h, open_ground, majority, flm, tt):
    z, valid, ltr = load_lidar(spec["path"])
    out = {"valid_fraction_of_tile": float(valid.mean()), "geoid": spec["geoid"]}
    box = box_mean_image(z, valid, int(round(cell_w)), int(round(cell_h)))
    del z, valid

    # where is each Copernicus ground point in NAD83(2011)? (inverse Helmert at EPOCH)
    lon_n, lat_n, _, _ = NAD_TO_ITRF.transform(lon, lat, h_cop, tt, direction="INVERSE")
    e_n, n_n = NAD_TO_UTM.transform(lon_n, lat_n)
    # naive: treat WGS84 lon/lat as NAD83 lon/lat (what GDAL does for EPSG:26912 -> EPSG:4326 by default)
    e_w, n_w = NAD_TO_UTM.transform(lon, lat)
    # Copernicus "pixel is area" mistake: centres placed half a pixel east and south
    lon_a, lat_a = lon + 0.5 / 3600, lat - 0.5 / 3600
    lon_an, lat_an, _, _ = NAD_TO_ITRF.transform(lon_a, lat_a, h_cop, tt, direction="INVERSE")
    e_a, n_a = NAD_TO_UTM.transform(lon_an, lat_an)
    out["helmert_horizontal_shift_m"] = [float(np.mean(e_n - e_w)), float(np.mean(n_n - n_w))]

    Ng = N(spec["geoid"], lon_n, lat_n)
    Ng_wrong = N(spec["wrong_geoid"], lon_n, lat_n)

    def to_itrf(lon_n, lat_n, h_nad):
        return NAD_TO_ITRF.transform(lon_n, lat_n, h_nad, tt)[2]

    H_lid = sample(box, ltr, e_n, n_n)
    h_lid_nad = H_lid + Ng
    h_lid = to_itrf(lon_n, lat_n, h_lid_nad)
    h_lid_wrong = to_itrf(lon_n, lat_n, H_lid + Ng_wrong)
    H_lid_w = sample(box, ltr, e_w, n_w)
    h_lid_a = to_itrf(lon_an, lat_an, sample(box, ltr, e_a, n_a) + N(spec["geoid"], lon_an, lat_an))
    out["helmert_vertical_shift_m"] = float(np.nanmean(h_lid - h_lid_nad))

    variants = {
        "correct": h_cop - h_lid,
        "naive_raw_values": H_cop - H_lid_w,                 # EGM2008 vs NAVD88 numbers as-is, NAD83 == WGS84
        "naive_half_converted": h_cop - H_lid_w,             # Copernicus to ellipsoid, lidar left on NAVD88
        "naive_nad83_equals_wgs84": h_cop - (H_lid_w + N(spec["geoid"], lon, lat)),  # geoids applied, Helmert skipped
        "wrong_geoid": h_cop - h_lid_wrong,                  # GEOID18 <-> GEOID12B swapped
        "naive_pixel_is_area": h_cop - h_lid_a,              # Copernicus registration off by half a pixel
    }

    hl = h_lid.reshape(shape)
    gy, gx = np.gradient(hl, cell_h, cell_w)
    slope = np.degrees(np.arctan(np.hypot(gx, gy))).ravel()
    ok = np.isfinite(h_lid) & np.isfinite(H_lid_w) & np.isfinite(h_lid_a) & np.isfinite(slope)
    out["n_pixels_compared"] = int(ok.sum())
    out["n_open_ground"] = int((ok & open_ground).sum())
    out["variants_all_pixels"] = {k: stats(v[ok]) for k, v in variants.items()}
    out["variants_open_ground"] = {k: stats(v[ok & open_ground]) for k, v in variants.items()}
    out["correct_by_worldcover_majority"] = {
        WC_NAMES.get(c, str(c)): stats(variants["correct"][ok & (majority == c)])
        for c in np.unique(majority[ok]) if (ok & (majority == c)).sum() >= 100}
    out["correct_open_ground_by_copernicus_flm"] = {
        str(int(code)): stats(variants["correct"][ok & open_ground & (flm == code)]) for code in np.unique(flm[ok])}
    out["fraction_abs_diff_over_15m_all_pixels"] = float((np.abs(variants["correct"][ok]) > 15).mean())
    bins = [(0, 5), (5, 15), (15, 30), (30, 90)]
    out["correct_open_ground_by_slope"] = {
        f"{a}-{b}deg": stats(variants["correct"][ok & open_ground & (slope >= a) & (slope < b)]) for a, b in bins}

    # --- horizontal alignment: shift the lidar sampling point, minimise NMAD ------------
    # Done in the NAD83 frame (the Helmert vertical part is a constant over 10 km).
    use = ok & open_ground & (slope > 10)
    out["n_alignment_pixels"] = int(use.sum())
    h_cop_nad = h_cop - (h_lid - h_lid_nad)
    Ng_use = Ng[use]

    def search(e, n, span, step):
        best, grid = None, []
        for dx in np.arange(-span, span + 1e-9, step):
            for dy in np.arange(-span, span + 1e-9, step):
                d = h_cop_nad[use] - (sample(box, ltr, e[use] + dx, n[use] + dy) + Ng_use)
                d = d[np.isfinite(d)]
                nm = 1.4826 * np.median(np.abs(d - np.median(d)))
                grid.append((dx, dy, nm))
                if best is None or nm < best[2]:
                    best = (dx, dy, nm)
        return best, np.array(grid)

    def refine(e, n):
        coarse, grid = search(e, n, 30, 2)
        fine, _ = search(e + coarse[0], n + coarse[1], 2, 0.25)
        return (float(coarse[0] + fine[0]), float(coarse[1] + fine[1]), float(fine[2])), grid

    if use.sum() >= 500:
        best_c, grid_c = refine(e_n, n_n)
        best_w, _ = refine(e_w, n_w)
        best_a, _ = refine(e_a, n_a)
        zero = grid_c[(grid_c[:, 0] == 0) & (grid_c[:, 1] == 0), 2][0]
        out["alignment"] = {
            "correct": {"dx_m": best_c[0], "dy_m": best_c[1], "nmad_at_best": best_c[2], "nmad_at_zero": float(zero)},
            "naive_nad83_equals_wgs84": {"dx_m": best_w[0], "dy_m": best_w[1], "nmad_at_best": best_w[2]},
            "naive_pixel_is_area": {"dx_m": best_a[0], "dy_m": best_a[1], "nmad_at_best": best_a[2]},
        }
        np.save(OUT / f"shift_grid_{name}.npy", grid_c)
    np.savez_compressed(OUT / f"compare_{name}.npz", shape=shape, slope=slope, ok=ok,
                        **{k: v.astype(np.float32) for k, v in variants.items()})
    return out


def lidar_vs_lidar():
    """1 m comparison of the two collections where they overlap, in NAD83(2011) ellipsoidal heights."""
    a, va, tra = load_lidar(LIDARS["lidar2020_ql1"]["path"])
    b, vb, trb = load_lidar(LIDARS["lidar2023_slco"]["path"])
    assert tra == trb or np.allclose(tuple(tra), tuple(trb), atol=1e-3)
    both = va & vb
    rows, cols = np.nonzero(both)
    e = tra.c + (cols + 0.5) * tra.a
    n = tra.f + (rows + 0.5) * tra.e
    lon, lat = UTM_TO_NAD.transform(e, n)
    with rasterio.open(WC) as src:
        wc = src.read(1)
        wtr = src.transform
    cls = wc[((lat - wtr.f) / wtr.e).astype(int), ((lon - wtr.c) / wtr.a).astype(int)]
    # local slope at 1 m from the 2023 surface
    gy, gx = np.gradient(np.where(vb, b, np.nan))
    slope = np.degrees(np.arctan(np.hypot(gx, gy)))[rows, cols]
    flat_built = (cls == 50) & (slope < 10)  # mostly pavement: the most stable surface in the strip
    flat_any = slope < 10
    raw = b[rows, cols] - a[rows, cols]  # both labelled "NAVD88", compared as-is
    ell = (b[rows, cols] + N(LIDARS["lidar2023_slco"]["geoid"], lon, lat)) - (a[rows, cols] + N(LIDARS["lidar2020_ql1"]["geoid"], lon, lat))
    return {"n_overlap_px": int(both.sum()),
            "navd88_as_is_2023_minus_2020": {"flat_built": stats(raw[flat_built]), "flat_any": stats(raw[flat_any]), "all": stats(raw)},
            "ellipsoidal_2023_minus_2020": {"flat_built": stats(ell[flat_built]), "flat_any": stats(ell[flat_any]), "all": stats(ell)}}


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    res = {"epoch": EPOCH}
    geod = Geod(ellps="WGS84")
    cell_w = geod.inv(-111.75, 40.6, -111.75 + 1 / 3600, 40.6)[2]
    cell_h = geod.inv(-111.75, 40.6, -111.75, 40.6 + 1 / 3600)[2]
    res["copernicus_cell_m"] = [cell_w, cell_h]

    lon, lat, H_cop = copernicus_grid()
    shape = lon.shape
    lon, lat, H_cop = lon.ravel(), lat.ravel(), H_cop.ravel()
    tt = np.full_like(lon, EPOCH)
    N08 = N("us_nga_egm08_25.tif", lon, lat)
    h_cop = H_cop + N08  # EGM2008 orthometric -> WGS84 ellipsoidal
    res["egm2008_N_range"] = [float(N08.min()), float(N08.max())]
    res["geoid18_minus_geoid12b_m"] = stats(N("us_noaa_g2018u0.tif", lon, lat) - N("us_noaa_g2012bu0.tif", lon, lat))
    res["navd88_minus_egm2008_offset_proxy_m"] = "see variants: correct minus naive_raw_values"
    open_ground, majority = worldcover_masks(lon, lat)
    with rasterio.open(FLM) as src:
        r, c = ~src.transform * (lon, lat)
        flm = src.read(1)[r.astype(int), c.astype(int)]
    np.savez_compressed(OUT / "copernicus_aoi.npz", shape=shape, lon=lon, lat=lat, H_cop=H_cop, h_cop=h_cop,
                        open_ground=open_ground, majority=majority)

    for name, spec in LIDARS.items():
        print("comparing", name)
        res[name] = compare(name, spec, lon, lat, H_cop, h_cop, shape, cell_w, cell_h, open_ground, majority, flm, tt)
    print("lidar vs lidar")
    res["lidar_vs_lidar"] = lidar_vs_lidar()

    (HERE / "results.json").write_text(json.dumps(res, indent=1, default=float))
    for name in LIDARS:
        r = res[name]
        print(f"== {name}: compared {r['n_pixels_compared']}, open ground {r['n_open_ground']}, alignment {r.get('alignment')}")
        for k, v in r["variants_open_ground"].items():
            if v["n"]:
                print(f"  {k:26s} mean {v['mean']:7.2f} median {v['median']:7.2f} rmse {v['rmse']:6.2f} nmad {v['nmad']:5.2f} p95|d| {v['p95_abs']:6.2f}")
    print(json.dumps(res["lidar_vs_lidar"], indent=1))


if __name__ == "__main__":
    main()
