"""Locate human excavation/fill around the Big Cottonwood mouth by differencing epochs.

Copernicus (TanDEM-X 2011-2015, EGM2008) and the 2013 1 m lidar are compared against the
2023/2020 merged lidar (NAVD88) at 10 m. Vertical datums are NOT harmonised here
(S4: raw-value difference is about +0.5 m median on open ground), which is negligible
against tens of metres of digging. Output: a figure in $STW_DATA/studies/explore and stats.
"""
import numpy as np
import rasterio
from pyproj import Transformer
from scipy.ndimage import map_coordinates

from common import COP, LIDAR_2013_1M, MERGED_1M, WORK, read_utm_window

E0, N0, E1, N1 = 431500, 4495500, 435500, 4499500
STEP = 10


def block_mean(z, k):
    h, w = (z.shape[0] // k) * k, (z.shape[1] // k) * k
    return np.nanmean(z[:h, :w].reshape(h // k, k, w // k, k), axis=(1, 3))


def copernicus_on_grid(e, n):
    t = Transformer.from_crs("EPSG:26912", "EPSG:4326", always_xy=True)
    lon, lat = t.transform(e, n)
    with rasterio.open(COP) as s:
        z = s.read(1).astype(np.float64)
        inv = ~s.transform
        col, row = inv * (lon, lat)
    # pixel-is-point: centres at whole arc-seconds, so subtract 0.5 to index sample centres
    return map_coordinates(z, [row - 0.5, col - 0.5], order=1, mode="nearest")


def main():
    z23, _ = read_utm_window(str(MERGED_1M), E0, N0, E1, N1)
    z13, _ = read_utm_window(str(LIDAR_2013_1M), E0, N0, E1, N1)
    a23, a13 = block_mean(z23, STEP), block_mean(z13, STEP)
    ny, nx = a23.shape
    e = E0 + STEP * (np.arange(nx) + 0.5)
    n = N1 - STEP * (np.arange(ny) + 0.5)
    E, N = np.meshgrid(e, n)
    cop = copernicus_on_grid(E, N)
    d_cop = cop - a23
    d_13 = a13 - a23
    np.savez_compressed(WORK / "epoch_diff.npz", a23=a23, a13=a13, cop=cop, e=e, n=n)
    for name, d in (("cop-2023", d_cop), ("2013-2023", d_13)):
        i = np.nanargmax(d)
        print(name, "max", round(float(np.nanmax(d)), 1), "at E", e[i % nx], "N", n[i // nx],
              "min", round(float(np.nanmin(d)), 1), "area >5 m (ha)", round(float((d > 5).sum() * STEP**2 / 1e4), 1),
              "area < -5 m (ha)", round(float((d < -5).sum() * STEP**2 / 1e4), 1))
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    fig, ax = plt.subplots(1, 2, figsize=(12, 6))
    ext = (E0 / 1e3, E1 / 1e3, N0 / 1e3, N1 / 1e3)
    for a, d, t in ((ax[0], d_cop, "Copernicus (2011-15) minus 2023 lidar"), (ax[1], d_13, "2013 lidar minus 2023 lidar")):
        im = a.imshow(d, cmap="RdBu_r", vmin=-30, vmax=30, extent=ext)
        a.set_title(t)
        a.grid(alpha=0.3)
    fig.colorbar(im, ax=ax, shrink=0.7, label="m (positive = material removed since)")
    out = WORK / "explore"
    out.mkdir(parents=True, exist_ok=True)
    fig.savefig(out / "epoch_diff.png", dpi=80)


if __name__ == "__main__":
    main()
