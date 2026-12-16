"""ecology-0005 gallery: community boundaries over one 2 km area, BpS 30 m vs the level-21 field,
on a hillshade of terrain-0005's level-21 heights. Reads the `dive` page crop and the BpS
raster; light enough to run locally (nice -n 19).

Usage: python -I field_figures.py OUT.png [--centre-i I --centre-j J] [--size CELLS]
"""
import argparse
import csv
import json
import struct
import sys
from pathlib import Path

import matplotlib
import numpy as np
import rasterio
from pyproj import Transformer

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
from matplotlib.colors import ListedColormap  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
from build_field import NODATA, WATER, cell_latlon  # noqa: E402
from common import DERIVED, STW, TABLES  # noqa: E402

FIELD = DERIVED / "field" / "v1" / "dive"


def read_pages(path):
    with open(path, "rb") as f:
        assert f.read(8) == b"STWEPG01"
        level, n, page, words = struct.unpack("<IIII", f.read(16))
        keys = [struct.unpack("<III", f.read(12)) for _ in range(n)]
        data = np.frombuffer(f.read(), "<u4").reshape(n, page, page, words)
    return {k[1:]: data[q] for q, k in enumerate(keys)}


def window(pages, i0, j0, n, words=1, fill=0):
    out = np.full((n, n, words), fill, np.uint32)
    for pj in range(j0 // 64, (j0 + n - 1) // 64 + 1):
        for pi in range(i0 // 64, (i0 + n - 1) // 64 + 1):
            p = pages.get((pi, pj))
            if p is None:
                continue
            a0, b0 = pi * 64 - i0, pj * 64 - j0
            sa, sb, ea, eb = max(a0, 0), max(b0, 0), min(a0 + 64, n), min(b0 + 64, n)
            out[sb:eb, sa:ea] = p[sb - b0:eb - b0, sa - a0:ea - a0]
    return out[..., 0] if words == 1 else out


def terrain_window(i0, j0, n):
    out = np.full((n, n), np.nan)
    with open(STW / "derived/terrain/v1/L21.pages", "rb") as f:
        assert f.read(8) == b"STWTPG01"
        level, cnt, side = struct.unpack("<III", f.read(12))
        dirs = [struct.unpack("<IIIffff", f.read(28)) for _ in range(cnt)]
        base = f.tell()
        for k, (face, pi, pj, lo, scale, _, _) in enumerate(dirs):
            a0, b0 = pi * 64 - i0, pj * 64 - j0
            if a0 >= n or b0 >= n or a0 + 64 <= 0 or b0 + 64 <= 0 or face != 4:
                continue
            f.seek(base + k * side * side * 2)
            q = np.frombuffer(f.read(side * side * 2), "<u2").reshape(side, side)[2:66, 2:66]
            sa, sb, ea, eb = max(a0, 0), max(b0, 0), min(a0 + 64, n), min(b0 + 64, n)
            out[sb:eb, sa:ea] = lo + scale * q[sb - b0:eb - b0, sa - a0:ea - a0]
    return out


def hillshade(h, cell=4.15):
    gy, gx = np.gradient(h, cell)
    # grid rows run along j (about east), columns along i (about south): light from the NW
    nx, ny, nz = -gx, -gy, np.ones_like(h)
    norm = np.sqrt(nx * nx + ny * ny + nz * nz)
    lx, ly, lz = -0.5, -0.5, 0.707
    return np.clip((nx * lx + ny * ly + nz * lz) / norm, 0, 1)


def boundaries(lab):
    b = np.zeros(lab.shape, bool)
    b[:, 1:] |= lab[:, 1:] != lab[:, :-1]
    b[1:, :] |= lab[1:, :] != lab[:-1, :]
    return b


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--centre-i", type=int)
    ap.add_argument("--centre-j", type=int)
    ap.add_argument("--size", type=int, default=480)  # about 2 km at 4.15 m
    args = ap.parse_args()
    S = read_pages(FIELD / "S21.pages")
    index = json.load(open(FIELD / "index.json"))
    names = {int(r["id"]): r["name"] for r in csv.DictReader(open(TABLES / "community_ids.csv"))}
    names[WATER] = "Open water"
    n = args.size
    if args.centre_i is None:
        # pick the window with the most communities among a coarse search over the crop
        keys = np.array(list(S.keys()))
        best = None
        for pi in range(keys[:, 0].min() + 4, keys[:, 0].max() - 10, 4):
            for pj in range(keys[:, 1].min() + 4, keys[:, 1].max() - 10, 4):
                w = window(S, pi * 64, pj * 64, n) & 1023
                if (w == NODATA).mean() > 0.01:
                    continue
                score = len(np.unique(w)) + boundaries(w).mean() * 50
                if best is None or score > best[0]:
                    best = (score, pi * 64 + n // 2, pj * 64 + n // 2)
        _, ci, cj = best
    else:
        ci, cj = args.centre_i, args.centre_j
    i0, j0 = ci - n // 2, cj - n // 2
    st = window(S, i0, j0, n, fill=1023 | 1023 << 10)
    id0, id1, w0 = st & 1023, (st >> 10) & 1023, (st >> 20) & 255
    # BpS 30 m at each leaf centre (nearest pixel): the staircase the field replaces
    lut = {11: WATER}
    for r in csv.DictReader(open(TABLES / "community_ids.csv")):
        for v in r["raster_values"].split(";"):
            lut[int(v)] = int(r["id"])
    ii, jj = np.meshgrid(np.arange(i0, i0 + n), np.arange(j0, j0 + n))
    lat, lon = cell_latlon(21, ii, jj)
    with rasterio.open(DERIVED / "aoi" / "bps.tif") as s:
        a = s.read(1)
        x, y = Transformer.from_crs("EPSG:4326", s.crs, always_xy=True).transform(lon, lat)
        col = np.floor((x - s.transform.c) / s.transform.a).astype(int)
        row = np.floor((y - s.transform.f) / s.transform.e).astype(int)
    bps = np.vectorize(lambda v: lut.get(int(v), NODATA))(a[row, col])
    h = terrain_window(i0, j0, n)
    # face-4 grid: rows j run about east, columns i about south; transpose for north up
    bps, id0, w0, h, lat, lon = bps.T, id0.T, w0.T, h.T, lat.T, lon.T
    hs = hillshade(np.nan_to_num(h, nan=np.nanmean(h)))
    present = [c for c in np.unique(np.r_[bps.ravel(), id0.ravel()]) if c != NODATA]
    cmap = plt.get_cmap("tab20")
    colors = {c: cmap(k % 20) for k, c in enumerate(present)}
    pal = ListedColormap([colors[c] for c in present])
    idx = {c: k for k, c in enumerate(present)}

    def draw(ax, lab, title, alpha=None):
        ax.imshow(hs, cmap="gray", vmin=0, vmax=1, interpolation="nearest")
        img = np.vectorize(lambda c: idx.get(int(c), 0))(lab)
        ax.imshow(img, cmap=pal, vmin=-0.5, vmax=len(present) - 0.5, alpha=0.45 if alpha is None else alpha, interpolation="nearest")
        bb = boundaries(lab)
        ov = np.zeros(lab.shape + (4,))
        ov[bb] = (0, 0, 0, 1)
        ax.imshow(ov, interpolation="nearest")
        ax.set_title(title, fontsize=10)
        ax.set_xticks([])
        ax.set_yticks([])

    fig, axs = plt.subplots(1, 3, figsize=(18, 8.2))
    draw(axs[0], bps, "LANDFIRE BpS 30 m (nearest pixel)")
    draw(axs[1], id0, "ecology-0005 level 21 (4.2 m), dominant community")
    z = n // 4  # 500 m zoom at the centre
    zs = slice(n // 2 - z // 2, n // 2 + z // 2)
    zb, zl, zw = bps[zs, zs], id0[zs, zs], w0[zs, zs]
    axs[2].imshow(hs[zs, zs], cmap="gray", vmin=0, vmax=1, interpolation="nearest")
    img = np.vectorize(lambda c: idx.get(int(c), 0))(zl)
    axs[2].imshow(img, cmap=pal, vmin=-0.5, vmax=len(present) - 0.5, alpha=0.35, interpolation="nearest")
    ov = np.zeros((z, z, 4))
    eco = (zw < 230) & (zl != NODATA)
    ov[eco] = (1, 1, 1, 0.35)
    ov[boundaries(zb)] = (0.9, 0.05, 0.05, 1)
    ov[boundaries(zl)] = (0.05, 0.25, 1, 1)
    axs[2].imshow(ov, interpolation="nearest")
    axs[2].set_title("500 m zoom: red BpS 30 m edges, blue level 21, white ecotone (w0 < 230)", fontsize=9)
    axs[2].set_xticks([])
    axs[2].set_yticks([])
    for ax in axs[:2]:
        ax.add_patch(plt.Rectangle((n // 2 - z // 2, n // 2 - z // 2), z, z, fill=False, ec="white", lw=1.2))
    handles = [plt.Rectangle((0, 0), 1, 1, color=colors[c]) for c in present]
    fig.legend(handles, [names.get(int(c), str(c))[:60] for c in present], loc="lower center", ncol=3, fontsize=8)
    m = index["metrics"]
    ch = m["chosen"]
    fig.suptitle(
        f"ecology-0005 community field, 2 km, north up, at lat {lat.mean():.4f}, lon {lon.mean():.4f} (face 4, level-21 cells i {i0}, j {j0}); "
        f"model sigma {ch['sigma']} px, tau {ch['tau']}, features {ch['feats']}, lambda {ch['lam']}; "
        f"bps_agreement_30m held out {m['ecology/bps_agreement_30m'] * 100:.2f}%", fontsize=10)
    fig.subplots_adjust(left=0.01, right=0.99, top=0.9, bottom=0.25, wspace=0.03)
    fig.savefig(args.out, dpi=110)
    print("wrote", args.out, "centre", ci, cj, "lat/lon", lat.mean(), lon.mean())


if __name__ == "__main__":
    main()
