"""Community field pages for a box outside the fitted area of interest, straight from LANDFIRE BpS.

build_field.py fits niches on lidar terrain, which exists only around Salt Lake. Elsewhere the
prior alone is used: the Gaussian-weighted shares of the 4 x 4 nearest 30 m pixels (its
prior_c), the two best communities and the first one's share. Same page format and levels as the
`wasatch` crop (S12 to S20, state only).

    python -I region_field.py BPS_TIF COMMUNITY_IDS_CSV OUT_DIR SOUTH NORTH WEST EAST
"""
import csv
import struct
import sys
from pathlib import Path

import numpy as np
import rasterio
from rasterio.warp import transform

PAGE, LEAF, TOP, SIGMA = 64, 20, 12, 0.7  # sigma in 30 m pixels
WATER, NODATA = 1022, 1023


def st(u):
    return np.where(u >= 0, 0.5 * np.sqrt(1 + 3 * np.abs(u)), 1 - 0.5 * np.sqrt(1 + 3 * np.abs(u)))


def uv(s):
    return np.where(s >= 0.5, (4 * s * s - 1) / 3, (1 - 4 * (1 - s) ** 2) / 3)


def cell(lat, lon):  # face 4 (planet-shape cube.rs): u = z / y, v = -x / y
    la, lo = np.radians(lat), np.radians(lon)
    x, y, z = np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)
    return st(z / y), st(-x / y)


def latlon(s, t):
    u, v = uv(s), uv(t)
    return np.degrees(np.arctan2(-u, np.hypot(1.0, v))), np.degrees(np.arctan2(-1.0, v))


def best_two(ids, w):
    """ids, w: (k, n). The two ids with the largest summed weight, as state words."""
    order = np.argsort(ids, axis=0, kind="stable")
    ids, w = np.take_along_axis(ids, order, 0), np.take_along_axis(w, order, 0)
    total = np.zeros_like(w)
    for k in range(len(ids)):  # total weight of an id, kept on its first row
        first = np.ones(ids.shape[1], bool) if k == 0 else ids[k] != ids[k - 1]
        run = np.where(ids[k:] == ids[k], w[k:], 0.0).sum(0)
        total[k] = np.where(first, run, 0.0)
    total[ids == NODATA] = 0.0
    a = np.argmax(total, 0)
    n = np.arange(ids.shape[1])
    p0, i0 = total[a, n].copy(), ids[a, n]
    total[a, n] = 0.0
    total[ids == WATER] = 0.0
    b = np.argmax(total, 0)
    p1, i1 = total[b, n], ids[b, n]
    w0 = np.floor(255 * p0 / np.maximum(p0 + p1, 1e-9) + 0.5).astype(np.uint32)
    pure = (w0 >= 255) | (i0 == WATER) | (p1 <= 0)
    w0, i1 = np.where(pure, 255, w0), np.where(pure, i0, i1)
    word = i0.astype(np.uint32) | i1.astype(np.uint32) << 10 | w0.astype(np.uint32) << 20
    return np.where(p0 > 0, word, NODATA | NODATA << 10).astype(np.uint32)


def write(path, level, pi0, pj0, grid):
    nj, ni = grid.shape[0] // PAGE, grid.shape[1] // PAGE
    with open(path, "wb") as f:
        f.write(b"STWEPG01" + struct.pack("<4I", level, ni * nj, PAGE, 1))
        keys = [(i, j) for i in range(ni) for j in range(nj)]
        f.write(b"".join(struct.pack("<3I", 4, pi0 + i, pj0 + j) for i, j in keys))
        for i, j in keys:
            f.write(grid[j * PAGE:(j + 1) * PAGE, i * PAGE:(i + 1) * PAGE].astype("<u4").tobytes())


def main():
    tif, table, out = sys.argv[1], sys.argv[2], Path(sys.argv[3])
    south, north, west, east = map(float, sys.argv[4:8])
    out.mkdir(parents=True)
    ids_of = np.full(32768, NODATA, np.int64)
    for r in csv.DictReader(open(table)):
        for v in r["raster_values"].split(";"):
            ids_of[int(v)] = int(r["id"])
    ids_of[11] = WATER
    d = rasterio.open(tif)
    bps = d.read(1)
    c = np.array([cell(a, b) for a in (south, north) for b in (west, east)])
    n = 1 << LEAF
    # whole pages, and whole parents of pages, so that every coarser cell has all its children
    up = PAGE
    lo = [int(np.floor(c[:, k].min() * n / up)) * up for k in (0, 1)]
    hi = [int(np.ceil(c[:, k].max() * n / up)) * up for k in (0, 1)]
    ii, jj = np.arange(lo[0], hi[0]), np.arange(lo[1], hi[1])
    grid = np.empty((len(jj), len(ii)), np.uint32)
    for k in range(0, len(jj), 256):
        t, s = np.meshgrid((jj[k:k + 256] + 0.5) / n, (ii + 0.5) / n, indexing="ij")
        la, lon = latlon(s.ravel(), t.ravel())
        x, y = transform(4326, d.crs, lon, la)
        col, row = ~d.transform * (np.asarray(x), np.asarray(y))
        c0, r0 = np.floor(col - 0.5).astype(int), np.floor(row - 0.5).astype(int)
        ids, w = [], []
        for dr in range(-1, 3):
            for dc in range(-1, 3):
                ids.append(ids_of[np.maximum(bps[r0 + dr, c0 + dc], 0)])
                w.append(np.exp(-((c0 + dc + 0.5 - col) ** 2 + (r0 + dr + 0.5 - row) ** 2) / (2 * SIGMA**2)))
        grid[k:k + 256] = best_two(np.array(ids), np.array(w)).reshape(t.shape)
    pi, pj = lo[0] // PAGE, lo[1] // PAGE
    write(out / f"S{LEAF}.pages", LEAF, pi, pj, grid)
    print("L20", grid.shape, "no data", float((grid & 1023 == NODATA).mean()), "water", float((grid & 1023 == WATER).mean()))
    i0, j0 = lo
    for level in range(LEAF - 1, TOP - 1, -1):
        # pad to whole pages of this level
        a, b = i0 // (2 * PAGE) * 2 * PAGE, j0 // (2 * PAGE) * 2 * PAGE
        e = -(-(i0 + grid.shape[1]) // (2 * PAGE)) * 2 * PAGE
        f = -(-(j0 + grid.shape[0]) // (2 * PAGE)) * 2 * PAGE
        g = np.full((f - b, e - a), NODATA | NODATA << 10, np.uint32)
        g[j0 - b:j0 - b + grid.shape[0], i0 - a:i0 - a + grid.shape[1]] = grid
        kids = [g[y::2, x::2].ravel() for y in (0, 1) for x in (0, 1)]
        ids, w = [], []
        for q in kids:
            w0 = (q >> 20).astype(float) / 255
            ids += [q & 1023, q >> 10 & 1023]
            w += [w0, 1 - w0]
        ids = np.array(ids).astype(np.int64)
        grid = best_two(ids, np.where(ids == NODATA, 0.0, np.array(w))).reshape(g.shape[0] // 2, -1)
        i0, j0 = a // 2, b // 2
        write(out / f"S{level}.pages", level, i0 // PAGE, j0 // PAGE, grid)
    print("levels written to", out)


if __name__ == "__main__":
    main()
