"""S4 figures: hillshades (one per dataset, small, committed next to this script) and
comparison plots (written to $STW_DATA/spikes/s4/fig and copied into the gallery).

Run after analyze.py and encode.py.
"""
import json
import os
import shutil
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
import rasterio
from PIL import Image

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
OUT = STW / "spikes/s4"
FIG = OUT / "fig"
HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
GALLERY = REPO / "gallery/2026-12-10"
COP = STW / "raw/copernicus_glo30/Copernicus_DSM_COG_10_N40_00_W112_00_DEM.tif"
MERGED = OUT / "lidar_x43y450_merged_1m.tif"


def hillshade(z, dx, dy, az=315.0, alt=45.0):
    gy, gx = np.gradient(z, dy, dx)
    slope = np.arctan(np.hypot(gx, gy))
    aspect = np.arctan2(-gx, gy)
    a, h = np.radians(az), np.radians(alt)
    hs = np.sin(h) * np.cos(slope) + np.cos(h) * np.sin(slope) * np.cos(a - aspect)
    return np.clip(np.nan_to_num(hs, nan=0.0), 0, 1)


def save_gray(hs, path, size):
    img = Image.fromarray((hs * 255).astype(np.uint8)).resize(size, Image.LANCZOS)
    img.save(path, optimize=True)
    return path.stat().st_size


def main():
    FIG.mkdir(parents=True, exist_ok=True)
    res = json.loads((HERE / "results.json").read_text())
    captions = []

    # --- hillshade: Copernicus, whole 1x1 degree tile (Salt Lake Valley, Wasatch, Oquirrhs, lake) ---
    with rasterio.open(COP) as src:
        zc = src.read(1).astype(np.float64)
    hs = hillshade(zc, 23.5, 30.85)  # metres per arc-second at 40.6 N
    p = HERE / "hillshade_copernicus_N40W112.png"
    save_gray(hs, p, (560, 560))
    captions.append((p, "20-s4-copernicus-hillshade.png",
                     "Copernicus GLO-30 hillshade, whole N40 W112 tile (Salt Lake Valley, Wasatch, Oquirrhs, Great Salt Lake), 3600x3600 posts at ~24x31 m, downsampled"))

    # --- hillshade: merged 1 m lidar tile x43y450 ---
    with rasterio.open(MERGED) as src:
        zl = src.read(1, out_shape=(2500, 2500)).astype(np.float64)  # 4 m for the overview
    hs_l = hillshade(zl, 4.0, 4.0)
    p = HERE / "hillshade_lidar_x43y450.png"
    save_gray(hs_l, p, (560, 560))
    captions.append((p, "21-s4-lidar-hillshade.png",
                     "USGS 3DEP 1 m lidar hillshade, tile x43y450 (Big and Little Cottonwood canyon mouths, 10x10 km), 2020 QL1 east + 2023 SL County west, downsampled"))

    # --- zoom: same 2 x 2 km at the Big Cottonwood mouth, Copernicus vs lidar ---
    with rasterio.open(MERGED) as src:
        tr = src.transform
        win = rasterio.windows.Window(1500, 1000, 2000, 2000)  # E 431.5-433.5 km, N 4497-4499 km
        zz = src.read(1, window=win).astype(np.float64)
        b = rasterio.windows.bounds(win, tr)
    from pyproj import Transformer
    t = Transformer.from_crs("EPSG:6341", "EPSG:4326", always_xy=True)
    lon0, lat0 = t.transform(b[0], b[1])
    lon1, lat1 = t.transform(b[2], b[3])
    with rasterio.open(COP) as src:
        w = rasterio.windows.from_bounds(lon0, lat0, lon1, lat1, src.transform)
        zcz = src.read(1, window=w.round_offsets().round_lengths()).astype(np.float64)
    fig, ax = plt.subplots(1, 2, figsize=(10, 5.2), dpi=100)
    ax[0].imshow(hillshade(zcz, 23.5, 30.85), cmap="gray", extent=(0, 2, 0, 2), aspect="equal")
    ax[0].set_title(f"Copernicus GLO-30 ({zcz.shape[1]}x{zcz.shape[0]} posts)")
    ax[1].imshow(hillshade(zz, 1.0, 1.0)[::2, ::2], cmap="gray", extent=(0, 2, 0, 2))
    ax[1].set_title("3DEP lidar 1 m (shown at 2 m)")
    for a in ax:
        a.set_xlabel("km")
    fig.suptitle("Same 2 x 2 km at the Big Cottonwood Canyon mouth")
    fig.tight_layout()
    p = FIG / "zoom_compare.png"
    fig.savefig(p)
    plt.close(fig)
    captions.append((p, "22-s4-zoom-30m-vs-1m.png", "Same 2x2 km at the Big Cottonwood mouth: Copernicus 30 m vs lidar 1 m hillshade (~730x more posts per km^2)"))

    # --- difference map: Copernicus minus lidar, correct handling (2023 where valid, else 2020) ---
    cop = np.load(OUT / "copernicus_aoi.npz")
    shape = tuple(cop["shape"])
    c20 = np.load(OUT / "compare_lidar2020_ql1.npz")
    c23 = np.load(OUT / "compare_lidar2023_slco.npz")
    d = np.where(c23["ok"], c23["correct"], np.where(c20["ok"], c20["correct"], np.nan)).reshape(shape)
    rows, cols = np.where(np.isfinite(d).any(1))[0], np.where(np.isfinite(d).any(0))[0]
    d = d[rows[0]:rows[-1] + 1, cols[0]:cols[-1] + 1]
    fig, ax = plt.subplots(figsize=(8.5, 5.8), dpi=100)
    im = ax.imshow(d, cmap="RdBu_r", vmin=-15, vmax=15, aspect=30.85 / 23.5)  # cells are taller than wide
    ax.set_title("Copernicus minus lidar (m), correct datums. Valley left, Wasatch right.\n"
                 "Red: trees, buildings, ground dug out after 2013. Blue: steep slopes.", fontsize=10)
    ax.set_xticks([]); ax.set_yticks([])
    fig.colorbar(im, ax=ax, shrink=0.8, label="m")
    fig.tight_layout()
    p = FIG / "diff_map.png"
    fig.savefig(p)
    plt.close(fig)
    og = res["lidar2023_slco"]["variants_open_ground"]["correct"]
    captions.append((p, "23-s4-diff-map.png",
                     f"Copernicus minus lidar after correct datum handling over tile x43y450; red = canopy and buildings in the DSM; valley open ground median {og['median']:+.2f} m, NMAD {og['nmad']:.2f} m"))

    # --- histograms: variants on open ground ---
    fig, axs = plt.subplots(1, 2, figsize=(11, 4.2), dpi=100, sharey=False)
    labels = {"correct": "correct", "naive_raw_values": "raw values (EGM08 vs NAVD88)",
              "naive_nad83_equals_wgs84": "NAD83 = WGS84", "naive_half_converted": "only Copernicus to ellipsoid",
              "naive_pixel_is_area": "Copernicus half-pixel shift"}
    for a, (name, c) in zip(axs, [("valley floor (2023 lidar)", c23), ("mountains (2020 lidar)", c20)]):
        m = c["ok"] & cop["open_ground"]
        for k, lab in labels.items():
            a.hist(c[k][m], bins=np.arange(-25, 25.01, 0.25), histtype="step", label=lab, density=True)
        a.set_title(f"open ground, {name}, n={m.sum()}")
        a.set_xlabel("Copernicus minus lidar (m)")
    axs[0].legend(fontsize=8)
    fig.tight_layout()
    p = FIG / "variant_histograms.png"
    fig.savefig(p)
    plt.close(fig)
    nh = res["lidar2023_slco"]["variants_open_ground"]["naive_half_converted"]
    captions.append((p, "24-s4-datum-variants.png",
                     f"Height differences on open ground for correct vs naive datum handling; half-converted (one side left orthometric) shifts the median to {nh['median']:+.1f} m, the others move it by under 1 m"))

    # --- alignment search surface ---
    g = np.load(OUT / "shift_grid_lidar2023_slco.npy")
    xs, ys = np.unique(g[:, 0]), np.unique(g[:, 1])
    Z = np.full((ys.size, xs.size), np.nan)
    for dx, dy, v in g:
        Z[np.searchsorted(ys, dy), np.searchsorted(xs, dx)] = v
    al = res["lidar2023_slco"]["alignment"]
    fig, ax = plt.subplots(figsize=(6, 5), dpi=100)
    cs = ax.contourf(xs, ys, Z, levels=20, cmap="viridis")
    fig.colorbar(cs, label="NMAD of height difference (m)")
    for k, mk, lab in [("correct", "o", "correct"), ("naive_nad83_equals_wgs84", "s", "NAD83 = WGS84"),
                       ("naive_pixel_is_area", "^", "half-pixel error")]:
        ax.plot(al[k]["dx_m"], al[k]["dy_m"], mk, color="w", mec="k", label=f"{lab} ({al[k]['dx_m']:+.2f}, {al[k]['dy_m']:+.2f})")
    ax.set_xlabel("lidar shift east (m)"); ax.set_ylabel("lidar shift north (m)")
    ax.set_title("Horizontal co-registration, valley open ground\n(markers: best shift found under each handling)", fontsize=10)
    ax.legend(fontsize=8, loc="lower left")
    fig.tight_layout()
    p = FIG / "alignment_search.png"
    fig.savefig(p)
    plt.close(fig)
    captions.append((p, "25-s4-alignment-search.png",
                     f"Shift search: best fit lidar offset ({al['correct']['dx_m']:+.2f}, {al['correct']['dy_m']:+.2f}) m with correct handling; skipping NAD83->ITRF moves it by the predicted ~1.3 m, a half-pixel error by ~19 m"))

    # --- gallery copies ---
    GALLERY.mkdir(parents=True, exist_ok=True)
    idx = GALLERY / "index.md"
    existing = idx.read_text() if idx.exists() else ""
    lines = []
    for src, name, cap in captions:
        dst = GALLERY / name
        shutil.copy(src, dst)
        assert dst.stat().st_size < 1_000_000, (dst, dst.stat().st_size)
        line = f"- `{name}`: {cap} (spike S4)"
        if f"`{name}`" not in existing:
            lines.append(line)
        print(name, dst.stat().st_size)
    if lines:
        idx.write_text((existing.rstrip("\n") + "\n" if existing.strip() else "") + "\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
