"""water-rivers-0001 figures (evaluation charts, not engine renders).

1. Region map: hillshade of the 10 m DEM, wet-in-June reaches coloured by late-June discharge, line
   width by modelled channel width, NHD canals in grey, gauges.
2. Big Cottonwood canyon zoom on the 1 m lidar hillshade: 10 m D8 centreline vs lidar thalweg points.

Run: /data/stw/tools/venv-rivers/bin/python -I figures.py OUTDIR
"""
import json
import os
import sys

import numpy as np

DATA = os.environ.get("STW_DATA", "/data/stw")
OUT = os.path.join(DATA, "derived/water-rivers/v1")


def hillshade(z, res, az=315, alt=45):
    gy, gx = np.gradient(z, res)
    slope = np.arctan(np.hypot(gx, gy))
    aspect = np.arctan2(-gx, gy)
    a, e = np.radians(az), np.radians(alt)
    return np.clip(np.sin(e) * np.cos(slope) + np.cos(e) * np.sin(slope) * np.cos(a - aspect), 0, 1)


def main(outdir):
    import geopandas as gpd
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    import rasterio
    from matplotlib.collections import LineCollection
    sys.path.insert(0, os.path.dirname(__file__))
    import build_network as bn
    os.makedirs(outdir, exist_ok=True)
    dem = bn.read_tif(os.path.join(OUT, "dem10.tif")).astype(np.float32)
    hs = hillshade(dem[::3, ::3], 30.0)
    g = gpd.read_file(os.path.join(OUT, "reaches.gpkg"), layer="reaches")
    wet = g[g.wet_june]
    fl = bn.load_nhd()
    can = fl[fl.ftype.isin((336, 428))]
    fig, ax = plt.subplots(figsize=(11, 9.7), dpi=110)
    ax.imshow(hs, cmap="gray", extent=(bn.X0, bn.X1, bn.Y0, bn.Y1), vmin=0, vmax=1.1, alpha=0.9)
    for gg in can.geometry:
        for part in getattr(gg, "geoms", [gg]):
            x, y = part.xy
            ax.plot(x, y, color="#b0a080", lw=0.4, alpha=0.7)
    segs = [np.asarray(l.coords)[:, :2] for l in wet.geometry]
    q = wet.q21_m3s.values
    lc = LineCollection(segs, array=np.log10(np.clip(q, 0.01, 100)), cmap="viridis",
                        linewidths=np.clip(wet.width_m.values / 4.0, 0.4, 4.0))
    ax.add_collection(lc)
    cb = fig.colorbar(lc, ax=ax, shrink=0.6)
    cb.set_label("late-June discharge, log10 m^3/s")
    hyd = json.load(open(os.path.join(OUT, "hydro.json")))
    from pyproj import Transformer
    t = Transformer.from_crs("EPSG:4326", bn.CRS, always_xy=True)
    meta = bn.site_meta()
    for gr in hyd["gauges"]:
        m = meta[gr["site"]]
        x, y = t.transform(float(m["dec_long_va"]), float(m["dec_lat_va"]))
        ax.plot(x, y, "o", ms=5, mfc="#ff5030", mec="k")
        ax.text(x + 400, y + 300, f"{gr['site']} {gr['q21']:.2f}", fontsize=6.5)
    ax.set_xlim(bn.X0, bn.X1); ax.set_ylim(bn.Y0, bn.Y1)
    ax.set_title("water-rivers-0001: D8 network on 3DEP 10 m, wet in late June (A >= 2.3 km^2), width from USGS channel measurements\n"
                 "grey-brown: NHD canals and pipes (inpainted before routing); red: natural-flow gauges with 21 June +-7 d mean Q", fontsize=8)
    ax.set_xlabel("UTM 12N easting (m)"); ax.set_ylabel("northing (m)")
    fig.tight_layout()
    fig.savefig(os.path.join(outdir, "network.jpg"), pil_kwargs={"quality": 85})
    plt.close(fig)

    # zoom: Big Cottonwood canyon, 1 m lidar
    fn = os.path.join(DATA, "raw/usgs_3dep_1m/USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20.tif")
    x0, x1, y0, y1 = 435300.0, 437300.0, 4496300.0, 4497900.0
    with rasterio.open(fn) as s:
        win = rasterio.windows.from_bounds(x0, y0, x1, y1, s.transform)
        z = s.read(1, window=win).astype(np.float32)
    hz = hillshade(z, 1.0)
    fig, ax = plt.subplots(figsize=(11, 9), dpi=110)
    ax.imshow(hz, cmap="gray", extent=(x0, x1, y0, y1))
    sub = g.cx[x0:x1, y0:y1]
    sub = sub[sub.area_km2 >= 2.3]
    for l in sub.geometry:
        x, y = l.xy
        ax.plot(x, y, color="#20a0ff", lw=1.6, label="10 m D8 centreline (smoothed)")
    raw = fl[(fl.gnis_name == "Big Cottonwood Creek")].cx[x0:x1, y0:y1]
    for l in raw.geometry:
        for part in getattr(l, "geoms", [l]):
            x, y = part.xy
            ax.plot(x, y, color="#ffb000", lw=1.0, ls="--", label="NHDPlus HR flowline")
    h, lab = ax.get_legend_handles_labels()
    u = dict(zip(lab, h))
    ax.legend(u.values(), u.keys(), loc="lower left", fontsize=8)
    ax.set_xlim(x0, x1); ax.set_ylim(y0, y1)
    ax.set_title("Big Cottonwood Creek, lower canyon, on the 2020 QL1 1 m lidar hillshade (2 km wide).\n"
                 "Centreline vs lidar thalweg over 3 tiles: median 4 m, p90 19 m (water-rivers-0003 snaps it to the lidar)", fontsize=8)
    fig.tight_layout()
    fig.savefig(os.path.join(outdir, "bcc_zoom.jpg"), pil_kwargs={"quality": 85})
    plt.close(fig)


def figure_v2(outdir, windows=(("Big Cottonwood lower canyon", 435300.0, 437300.0, 4496300.0, 4497900.0),
                               ("Little Cottonwood mouth and Bells Canyon", 431000.0, 434000.0, 4489200.0, 4491600.0))):
    """v1 (10 m D8) vs v2 (lidar-snapped) centrelines on the 1 m hillshade (evaluation chart)."""
    import geopandas as gpd
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    sys.path.insert(0, os.path.dirname(__file__))
    import snap_lidar as sl
    v1 = gpd.read_file(os.path.join(OUT, "reaches.gpkg"), layer="reaches")
    v1 = v1[v1.wet_june]
    v2 = gpd.read_file(os.path.join(OUT, "v2", "centrelines_v2.gpkg"), layer="centrelines")
    lid = sl.Lidar(sl.FIT)
    fig, axs = plt.subplots(1, len(windows), figsize=(7.5 * len(windows), 7), dpi=110)
    for ax, (name, x0, x1, y0, y1) in zip(np.atleast_1d(axs), windows):
        z, _, _ = lid.read(x0, y0, x1, y1)
        z = np.where(np.isfinite(z), z, np.nanmean(z))
        ax.imshow(hillshade(z, 1.0), cmap="gray", extent=(x0, x1, y0, y1))
        for l in v1.cx[x0:x1, y0:y1].geometry:
            ax.plot(*l.xy, color="#ff4040", lw=1.2, label="v1: 10 m D8")
        for l in v2.cx[x0:x1, y0:y1].geometry:
            xy = np.asarray(l.coords)
            ax.plot(xy[:, 0], xy[:, 1], color="#20c0ff", lw=1.4, label="v2: snapped to 1 m lidar")
        h, lab = ax.get_legend_handles_labels()
        u = dict(zip(lab, h))
        ax.legend(u.values(), u.keys(), loc="lower left", fontsize=8)
        ax.set_xlim(x0, x1); ax.set_ylim(y0, y1); ax.set_title(name, fontsize=9)
    fig.suptitle("water-rivers-0003 (evaluation chart): wet centrelines before and after lidar snapping", fontsize=9)
    fig.tight_layout()
    fig.savefig(os.path.join(outdir, "v2_snap.jpg"), pil_kwargs={"quality": 85})
    plt.close(fig)


if __name__ == "__main__":
    if len(sys.argv) > 2 and sys.argv[2] == "v2":
        figure_v2(sys.argv[1])
    else:
        main(sys.argv[1])
