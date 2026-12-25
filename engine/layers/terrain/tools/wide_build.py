"""terrain-0038: page sets with measured land around the Dive, from wide_fetch.py's sources.

  heights   v4 with levels 12 to 14 over 32 to 49 N, 124 to 100 W and 15 to 16 over 37 to 44 N,
            117 to 107 W from Copernicus GLO-30 (240 m and 120 m means), means above. Cells inside
            v4's own fine region (39 to 42 N, 113 to 110 W) keep v4's values; levels 17 and finer
            are links to v4. Seafloor stays ETOPO (Copernicus holds the water surface). Raw pages:
            run reborder_pages.py on the output (levels 6 to 16) for face and coverage edges.
  albedo    an existing set (v1, v5-june) with level 11 everywhere there is land, 12 and 13 over the
            wide box (MODIS 500 m), 14 over the middle box, 15 over S2_NEAR and 16 near the Dive.
            Levels 14 to 16 are Sentinel-2, sun-angle corrected on the DEM (C-correction, one
            constant per band), times the ratio of MODIS to Sentinel-2 smoothed over CAL_CELLS:
            MODIS sets the colour at 6 km and up, Sentinel-2 everything finer. (Forcing each 500 m
            cell to MODIS, as the first build did, printed the gridded product's own 1 to 2 km
            blur over the detail.) WorldCover's fields and towns are
            filled from the natural ground around them. Coarser levels are means of these (rule 4). Where the base set's finer Wasatch
            community model lies underneath, its values stay.

Usage (pod): wide_build.py heights --base V4DIR --out RAWDIR
             wide_build.py albedo --season fall --base .../albedo/v1 --out DIR
"""
import argparse
import json
import os
import struct
import sys
import time
from pathlib import Path

import numpy as np
import pyproj
from scipy import ndimage

sys.path.insert(0, str(Path(__file__).resolve().parent))
import albedo_fetch as af  # noqa: E402
import build_albedo as ba  # noqa: E402
import build_pages as bp  # noqa: E402
from wide_fetch import DEM_NEAR, DEM_WIDE, MODIS_TILES, S2_NEAR  # noqa: E402

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
SRC = Path("/dev/shm/orbit/src")
PAGE = 64
FINE = (-112.96, 39.04, -110.04, 41.96)  # v4's Copernicus region, less its feathered edge
L13_BOX = (-123.6, 32.4, -101.0, 48.6)
L14_BOX = (-118.6, 36.0, -104.0, 45.6)
L16_BOX = (-114.1, 38.9, -109.3, 42.4)
CAL_CELLS = 5.0  # Gaussian sigma in level-14 cells (2.6 km; 6 km full width at half maximum)
SUN = {"fall": (43.0, 160.0), "june": (22.0, 142.0)}  # Sentinel-2 mean solar zenith, azimuth at 41 N


def inside(lat, lon, b):
    return (lon >= b[0]) & (lon <= b[2]) & (lat >= b[1]) & (lat <= b[3])


def pages_in(level, box):
    """Keys of every page of `level` with a cell in the lon/lat box (both cube faces)."""
    d = 0.4 * 90.0 * 64 / (1 << level)  # under half a page
    lat = np.arange(box[1], box[3] + d, d).clip(box[1], box[3])
    lon = np.arange(box[0], box[2] + d, d).clip(box[0], box[2])
    LO, LA = np.meshgrid(lon, lat)
    f, i, j = af.latlon_to_face_cell(LA.ravel(), LO.ravel(), level)
    return sorted(set(zip(f.tolist(), (i // PAGE).tolist(), (j // PAGE).tolist())))


def cells(key, level, border=0):
    a = np.arange(-border, PAGE + border)
    ii, jj = np.meshgrid(key[1] * PAGE + a, key[2] * PAGE + a)
    return ii, jj


# ---------------------------------------------------------------- heights


class Dem:
    """Mosaic of the overview tiles at `n` samples per degree; NaN where there is no tile."""

    def __init__(self, box, n):
        self.box, self.n = box, n
        w, h = (box[2] - box[0]) * n, (box[3] - box[1]) * n
        self.z = np.full((h, w), np.nan, np.float32)
        for la in range(box[1], box[3]):
            for lo in range(box[0], box[2]):
                a = np.load(SRC / f"dem/N{la:02d}W{-lo:03d}.npy")
                if a.shape == (1, 1):
                    a = np.zeros((n, n), np.float32)
                elif a.shape[0] != n:
                    k = a.shape[0] // n
                    a = a.reshape(n, k, n, k).mean(axis=(1, 3))
                r, c = (box[3] - 1 - la) * n, (lo - box[0]) * n
                self.z[r:r + n, c:c + n] = a

    def __call__(self, lat, lon):
        # sample k of a tile is the mean of 3600 / n posts starting at a whole arc-second
        o = (3600 // self.n - 1) / 2 / 3600
        r = (self.box[3] - np.asarray(lat) - o) * self.n
        c = (np.asarray(lon) - self.box[0] - o) * self.n
        return ndimage.map_coordinates(self.z, [r, c], order=1, mode="nearest")


def load_level(base, level):
    import reborder_pages as rb
    lv, dirs, q = rb.load(base / f"L{level:02d}.pages")
    L = bp.Level(lv)
    for d, s in zip(dirs, q):
        L.pages[(d[0], d[1], d[2])] = (d[3] + d[4] * s[2:-2, 2:-2].astype(np.float64))
    return L


def heights(a):
    a.out.mkdir(parents=True, exist_ok=True)
    t0 = time.time()
    old = {L: load_level(a.base, L) for L in range(6, 17)}
    egm = bp.egm_sampler(31.0, 50.0, -125.0, -99.0, 1.0 / 20.0)
    etopo = old[11]

    def native(dem, level, key):
        """Area mean of 2 x 2 bilinear samples per cell, ellipsoidal height; ETOPO at sea."""
        f = key[0]
        ii, jj = cells(key, level)
        z = 0.0
        for dj in (0, 1):
            for di in (0, 1):
                la, lo = bp.cell_latlon(f, level + 1, 2 * ii + di, 2 * jj + dj)
                z = z + 0.25 * dem(la, lo)
        la, lo = bp.cell_latlon(f, level, ii, jj)
        h = z + egm(la, lo) - bp.COP_BIAS
        sea = z == 0.0
        if sea.any() or not np.isfinite(h).all():
            e = bp.upsample_from(etopo, f, level, ii, jj)
            h = np.where(sea & (e < egm(la, lo)) | ~np.isfinite(h) | ~np.isfinite(z), e, h)
        o = old[level].get(f, ii, jj)
        keep = inside(la, lo, FINE) & np.isfinite(o)
        return np.where(keep, o, np.where(np.isfinite(h), h, 0.0))

    new = {}
    inset = lambda b, m: (b[0] + m, b[1] + m, b[2] - m, b[3] - m)  # noqa: E731
    for level, dem, box in ((16, Dem(DEM_NEAR, 900), inset(DEM_NEAR, 0.15)), (14, Dem(DEM_WIDE, 450), inset(DEM_WIDE, 0.5))):
        lev = bp.Level(level)
        for k in sorted(set(pages_in(level, box)) | set(old[level].pages)):
            lev.pages[k] = native(dem, level, k)
        new[level] = lev
        print(f"level {level}: {len(lev.pages)} pages, {time.time() - t0:.0f} s", flush=True)
    for L in range(15, 5, -1):
        lev = new.get(L) or bp.Level(L)
        fine = new[L + 1]
        for f, pi, pj in {(f, pi // 2, pj // 2) for f, pi, pj in fine.pages}:
            m = bp.mean_from_children(fine, f, pi, pj)
            if np.isnan(m).any():
                nat = lev.pages.get((f, pi, pj))
                if nat is None:
                    nat = old[L].pages.get((f, pi, pj)) if L <= 11 else None
                if nat is None:
                    nat = native(Dem_wide_cache(), L, (f, pi, pj)) if L > 11 else None
                m = np.where(np.isnan(m), nat, m)
            lev.pages[(f, pi, pj)] = m
        for k, v in old[L].pages.items():
            lev.pages.setdefault(k, v)
        new[L] = lev
    index = json.loads((a.base / "index.json").read_text())
    files = []
    for e in index["levels"]:
        if e["level"] <= 16:
            e = bp.write_level(a.out, new[e["level"]])
        else:
            p = a.out / e["file"]
            p.unlink(missing_ok=True)
            p.symlink_to((a.base / e["file"]).resolve())
        files.append(e)
        print(e["level"], e["pages"], flush=True)
    index["levels"] = files
    index["wide"] = {"source": "Copernicus GLO-30 overviews (wide_fetch.py)", "l14_box": DEM_WIDE, "l16_box": DEM_NEAR}
    (a.out / "index.json").write_text(json.dumps(index, indent=1))
    p = a.out / "checkpoints.bin"
    p.unlink(missing_ok=True)
    p.symlink_to((a.base / "checkpoints.bin").resolve())
    print(f"heights done, {time.time() - t0:.0f} s", flush=True)


_wide = []


def Dem_wide_cache():
    if not _wide:
        _wide.append(Dem(DEM_WIDE, 450))
    return _wide[0]


# ---------------------------------------------------------------- albedo


class Modis:
    def __init__(self, season):
        z = np.load(SRC / f"modis_{season}.npz")
        a = z["rgb"].astype(np.float32) / 1e4
        self.h0, self.v0 = MODIS_TILES[0]
        self.a = np.concatenate([np.concatenate([a[MODIS_TILES.index((h, v))] for h in (8, 9, 10)], axis=2) for v in (4, 5)], axis=1)

    def __call__(self, lat, lon):
        """Bilinear over valid pixels: (rgb, valid)."""
        r, c = ba.sin_rowcol(lat, lon, self.h0, self.v0)
        nr, nc = self.a.shape[1:]
        ins = (r >= 1) & (r < nr - 1) & (c >= 1) & (c < nc - 1)
        fr, fc = np.where(ins, r - 0.5, 1), np.where(ins, c - 0.5, 1)
        r0, c0 = np.floor(fr).astype(int), np.floor(fc).astype(int)
        tr, tc = fr - r0, fc - c0
        acc, ws = np.zeros(np.shape(lat) + (3,)), np.zeros(np.shape(lat))
        for dr, dc, w in ((0, 0, (1 - tr) * (1 - tc)), (0, 1, (1 - tr) * tc), (1, 0, tr * (1 - tc)), (1, 1, tr * tc)):
            v = self.a[:, r0 + dr, c0 + dc]
            w = np.where(v[0] > 0, w, 0)
            acc += w[..., None] * np.moveaxis(v, 0, -1)
            ws += w
        return acc / np.maximum(ws, 1e-9)[..., None], ins & (ws > 0.5)


def s2_grid(season, face, level, i0, j0, ni, nj):
    """Sentinel-2 median reflectance at the cells (i0.., j0..) of `level`: rgb (nj, ni, 3), NaN = none.
    Overlapping tiles are averaged, weighted by the distance to the tile edge (no tile seams)."""
    ii, jj = np.meshgrid(i0 + np.arange(ni), j0 + np.arange(nj))
    lat, lon = bp.cell_latlon(face, level, ii, jj)
    acc, ws = np.zeros((nj, ni, 3), np.float32), np.zeros((nj, ni), np.float32)
    tr = {}
    for p in sorted((SRC / f"s2_{season}").glob("*.npz")):
        z = np.load(p)
        epsg = int(z["epsg"])
        if epsg not in tr:
            tr[epsg] = pyproj.Transformer.from_crs("EPSG:4326", f"EPSG:{epsg}", always_xy=True).transform(lon, lat)
        x, y = tr[epsg]
        w0, s0, e0, n0 = z["bounds"]
        rgb = z["rgb"].astype(np.float32) / 1e4
        n = rgb.shape[1]
        c, r = (x - w0) / (e0 - w0) * n - 0.5, (n0 - y) / (n0 - s0) * n - 0.5
        m = (r > 1) & (r < n - 2) & (c > 1) & (c < n - 2)
        if not m.any():
            continue
        ok = ndimage.map_coordinates((rgb[0] > 0).astype(np.float32), [r[m], c[m]], order=1)
        w = np.minimum(np.minimum(r[m], n - 1 - r[m]), np.minimum(c[m], n - 1 - c[m])) / 30.0
        w = np.clip(w, 0.01, 1.0) * (ok > 0.99)
        acc[m] += np.stack([ndimage.map_coordinates(b, [r[m], c[m]], order=1) for b in rgb], axis=-1) * w[:, None]
        ws[m] += w
    return np.where(ws[..., None] > 0.005, acc / np.maximum(ws, 1e-9)[..., None], np.nan), lat, lon


def cover_grid(lat, lon):
    """WorldCover shares at the points: (cropland and built-up, water)."""
    out = np.zeros((2,) + lat.shape, np.float32)
    for p in sorted((SRC / "cover").glob("N*W*.npy")):
        la, lo = int(p.stem[1:3]), -int(p.stem[4:7])
        m = (lat >= la) & (lat < la + 3) & (lon >= lo) & (lon < lo + 3)
        if m.any():
            a = np.load(p)
            r, c = np.minimum((la + 3 - lat[m]) * 600, 1799).astype(int), np.minimum((lon[m] - lo) * 600, 1799).astype(int)
            out[:, m] = a[:, r, c] / 255.0
    return out


def without_people(rgb, lat, lon, dem, cell_m):
    """Fields and towns take the colour of the flat, dry, natural ground around them (2 km, then
    10 and 40 km where there is none so near): this world has no built things."""
    human, water = cover_grid(lat, lon)
    human = ndimage.gaussian_filter(ndimage.maximum_filter(human, 3), 1.0)
    keep = 1.0 - np.clip((human - 0.05) / 0.25, 0, 1)
    dla, dlo = 90.0 / 111_000.0, 90.0 / (111_320.0 * np.cos(np.radians(lat)))
    slope = np.hypot(dem(lat, lon + dlo) - dem(lat, lon - dlo), dem(lat + dla, lon) - dem(lat - dla, lon)) / 180.0
    ok = np.isfinite(rgb[..., 0])
    w = ((keep > 0.99) & (water < 0.02) & ok) * np.exp(-((slope / 0.04) ** 2))
    num, den = 0.0, 1e-12
    for sigma_m, gain in ((2e3, 1.0), (1e4, 1e-2), (4e4, 1e-4)):
        k = max(1, int(sigma_m / cell_m / 6))  # blur on a coarser grid: same result, far cheaper
        def blur(x):
            c = np.pad(x, ((0, -x.shape[0] % k), (0, -x.shape[1] % k)))
            c = c.reshape(c.shape[0] // k, k, c.shape[1] // k, k).mean(axis=(1, 3))
            c = ndimage.gaussian_filter(c, sigma_m / cell_m / k)
            jj, ii = np.mgrid[0:x.shape[0], 0:x.shape[1]]
            return ndimage.map_coordinates(c, [(jj + 0.5) / k - 0.5, (ii + 0.5) / k - 0.5], order=1, mode="nearest")
        num = num + gain * np.stack([blur(np.where(ok, rgb[..., b], 0) * w) for b in range(3)], -1)
        den = den + gain * blur(w)
    fill = num / den[..., None]
    good = den > 1e-9
    k = np.where(good, keep, 1.0)[..., None]
    return np.where(ok[..., None], rgb * k + np.where(good[..., None], fill, 0) * (1 - k), np.nan), round(float((keep < 0.5).mean()), 4)


def meet_kept(full, keep, f, i0, j0):
    """Scales the level-16 cells near the kept pages (levels 17 and 18 of the base set) to their
    broad colour, in place, fading out over about 5 km: no tone edge where the two sets meet."""
    K, M = np.zeros(full.shape[:2] + (3,), np.float32), np.zeros(full.shape[:2], np.float32)
    for g, i, j in keep[17]:
        v = keep[16].get((g, i // 2, j // 2))
        r, c = j * 32 - j0, i * 32 - i0
        if g == f and v is not None and 0 <= r < M.shape[0] and 0 <= c < M.shape[1]:
            q = v[(j % 2) * 32:(j % 2) * 32 + 32, (i % 2) * 32:(i % 2) * 32 + 32]
            K[r:r + 32, c:c + 32], M[r:r + 32, c:c + 32] = q[..., :3], q[..., 3] > 0.99
    if not M.any():
        return
    blur = lambda x: ndimage.gaussian_filter(x, 19.0, truncate=3)  # noqa: E731  (2.5 km)
    m = blur(M)
    w = np.clip(2.0 * m, 0, 1)
    w = w * w * (3 - 2 * w)
    for b in range(3):
        ratio = np.clip(blur(K[..., b] * M) / np.maximum(blur(full[..., b] * M), 1e-6), 0.5, 2.0)
        full[..., b] *= np.where(m > 1e-4, 1 + w * (ratio - 1), 1.0)


def flatten_sun(rgb, lat, lon, dem, season):
    """Removes the overpass sun's shading: rho (cos sz + C) / (cos i + C), C = a / b of the
    regression rho = a + b cos i per band on slopes over 5 degrees."""
    sz, az = np.radians(SUN[season])
    h = 90.0  # m, half baseline of the central differences
    dla, dlo = h / 111_000.0, h / (111_320.0 * np.cos(np.radians(lat)))
    gx = (dem(lat, lon + dlo) - dem(lat, lon - dlo)) / (2 * h)
    gy = (dem(lat + dla, lon) - dem(lat - dla, lon)) / (2 * h)
    ci = (np.cos(sz) - np.sin(sz) * (gx * np.sin(az) + gy * np.cos(az))) / np.sqrt(1 + gx * gx + gy * gy)
    fit = np.isfinite(rgb[..., 0]) & (np.hypot(gx, gy) > 0.087)
    out, rep = rgb.copy(), []
    for b in range(3):
        k, a = np.polyfit(ci[fit], rgb[..., b][fit], 1)
        C = np.clip(a / max(k, 1e-5), 0.2, 20.0)
        out[..., b] = rgb[..., b] * (np.cos(sz) + C) / np.maximum(ci + C, 0.2)
        rep.append([round(float(C), 3), round(float(np.corrcoef(ci[fit], rgb[..., b][fit])[0, 1]), 3),
                    round(float(np.corrcoef(ci[fit], out[..., b][fit])[0, 1]), 3)])
    return out, rep


def albedo(a):
    a.out.mkdir(parents=True, exist_ok=True)
    t0 = time.time()
    base = json.loads((a.base / "index.json").read_text())
    keep = {}
    for L in range(11, 19):
        keep[L] = {k: np.concatenate([v[2:-2, 2:-2, :3] * v[2:-2, 2:-2, 3:], v[2:-2, 2:-2, 3:]], -1)
                   for k, v in ba.read_written(a.base, L).items()}
    ba.SRC = STW / "derived/terrain/albedo" / ba.SEASONS[a.season][0]
    gprem, _, _ = ba.load_global()
    mod = Modis(a.season)
    dem = Dem(DEM_NEAR, 900)
    rep = {}

    def gup(level, key):
        ii, jj = cells(key, level)
        return ba.bilinear_grid(gprem[key[0]], 11, level, ii, jj)

    def modis_src(level, key):
        la, lo = bp.cell_latlon(key[0], level, *cells(key, level))
        rgb, ok = mod(la, lo)
        p = np.concatenate([np.clip(rgb, ba.ALB_MIN, 1.0), np.ones(la.shape + (1,))], -1)
        return np.where(ok[..., None], p, gup(level, key))

    st = ba.Store()
    k15 = pages_in(15, S2_NEAR)
    k14 = sorted(set(pages_in(14, L14_BOX)) | {(f, i // 2, j // 2) for f, i, j in k15} | set(keep[14]))
    m14 = {k: modis_src(14, k) for k in k14}
    print(f"level 14 MODIS: {len(k14)} pages, {time.time() - t0:.0f} s", flush=True)

    def measured(f, ks, level, dem):
        """Sentinel-2 at MODIS colour on the cells of `level` over the level-14 pages `ks` of
        face f: ({(pi, pj) of the bounding rectangle}, array of rgb, alpha)."""
        i0, i1 = min(k[0] for k in ks), max(k[0] for k in ks) + 1
        j0, j1 = min(k[1] for k in ks), max(k[1] for k in ks) + 1
        d = 1 << (level - 14)
        ni, nj = (i1 - i0) * 64 * d, (j1 - j0) * 64 * d
        T = np.zeros((nj // d, ni // d, 4))
        for i in range(i0, i1):
            for j in range(j0, j1):
                v = m14.get((f, i, j))
                T[(j - j0) * 64:(j - j0 + 1) * 64, (i - i0) * 64:(i - i0 + 1) * 64] = modis_src(14, (f, i, j)) if v is None else v
        s2, lat, lon = s2_grid(a.season, f, level, i0 * 64 * d, j0 * 64 * d, ni, nj)
        s2, rep[f"c_correction_l{level}_face{f}"] = flatten_sun(s2, lat, lon, dem, a.season)
        ii, jj = np.meshgrid(i0 * 64 * d + np.arange(ni), j0 * 64 * d + np.arange(nj))
        up = lambda x: ba.bilinear_grid(x, 14, level, ii, jj, i0 * 64, j0 * 64)  # noqa: E731
        ok = np.isfinite(s2[..., :1])
        n14 = ok.reshape(nj // d, d, ni // d, d, 1).mean(axis=(1, 3))
        s14 = np.where(ok, s2, 0).reshape(nj // d, d, ni // d, d, 3).mean(axis=(1, 3)) / np.maximum(n14, 1e-6)
        both = ((n14[..., 0] > 0.9) & (T[..., 3] > 0.9)).astype(np.float64)
        blur = lambda x: ndimage.gaussian_filter(x, CAL_CELLS)  # noqa: E731
        num = np.stack([blur(T[..., b] * both) for b in range(3)], -1)
        den = np.stack([blur(s14[..., b] * both) for b in range(3)], -1)
        mean = (s14[both > 0].mean(0), T[..., :3][both > 0].mean(0))
        eps = 1e-3  # where neither has data near, the region's mean ratio
        ratio = np.clip((num + eps * mean[1]) / (den + eps * mean[0]), 0.4, 2.5)
        have = T[..., 3:] > 0.5
        t = np.where(have, T[..., :3] / np.maximum(T[..., 3:], 1e-6), 0.06)
        s2, rep[f"people_l{level}_face{f}"] = without_people(s2, lat, lon, dem, 265.0 / (1 << (level - 15)))
        y = np.where(ok, s2 * up(ratio), up(t))
        rep[f"ratio_l{level}_face{f}"] = np.percentile(ratio.reshape(-1, 3), [5, 50, 95], axis=0).round(3).tolist()
        print(f"level {level} face {f}: {ni} x {nj} cells, {time.time() - t0:.0f} s", flush=True)
        return i0, j0, np.concatenate([np.clip(y, 0.004, 1.0), np.ones((nj, ni, 1))], -1).astype(np.float32)

    # level 14 from Sentinel-2 at level 15 (its 160 m samples, averaged in pairs)
    wide = Dem(DEM_WIDE, 450)
    for f in sorted({k[0] for k in k14}):
        ks = [k[1:] for k in k14 if k[0] == f]
        i0, j0, y = measured(f, ks, 15, wide)
        y = y.reshape(y.shape[0] // 2, 2, y.shape[1] // 2, 2, 4).mean(axis=(1, 3))
        for i, j in ks:
            m14[(f, i, j)] = y[(j - j0) * 64:(j - j0 + 1) * 64, (i - i0) * 64:(i - i0 + 1) * 64].astype(np.float64)
    modis14 = m14
    p16, p15 = {}, {}
    k16 = set(pages_in(16, L16_BOX)) | {(f, i, j) for f, i, j in keep[16]}
    m14 = {}  # calibrate on MODIS again, not on the pages just made
    for f in sorted({k[0] for k in k15}):
        i0, j0, full = measured(f, [(i // 2, j // 2) for g, i, j in k15 if g == f], 16, dem)
        nj, ni = full.shape[:2]
        meet_kept(full, keep, f, i0 * 256, j0 * 256)
        half = full.reshape(nj // 2, 2, ni // 2, 2, 4).mean(axis=(1, 3))
        for g, i, j in k16:
            q, r = i * 64 - i0 * 256, j * 64 - j0 * 256
            if g == f and 0 <= q < ni and 0 <= r < nj:
                p16[(f, i, j)] = full[r:r + 64, q:q + 64].astype(np.float64)
        for g, i, j in k15:
            if g == f:
                q, r = i * 64 - i0 * 128, j * 64 - j0 * 128
                p15[(f, i, j)] = half[r:r + 64, q:q + 64].astype(np.float64)
    m14 = modis14
    for L in (17, 18):
        st.lv[L] = keep[L]
    # the base set's 15 and 16 stay where its own finer model lies under them; its edge pages
    # hold plain 500 m fill elsewhere, which the Sentinel-2 cells replace
    st.lv[16], st.lv[15] = p16, p15
    for L in (16, 15):
        under = keep[17] if L == 16 else keep[16]
        for k, v in keep[L].items():
            f, i, j = k
            cur = st.lv[L].get(k)
            if cur is None:
                st.lv[L][k] = v
                continue
            for qj in range(2):
                for qi in range(2):
                    c = (f, 2 * i + qi, 2 * j + qj)
                    q = (slice(qj * 32, qj * 32 + 32), slice(qi * 32, qi * 32 + 32))
                    if c in under:
                        cur[q] = v[q] if L == 16 else ba.area_mean2(st.lv[16][c], 16, c[1] * PAGE, c[2] * PAGE)
    ba.means_up(st, 14, k14, lambda k: m14[k])
    for L, box in ((13, L13_BOX), (12, L13_BOX)):
        ks = set(pages_in(L, box)) | {(f, i // 2, j // 2) for f, i, j in st.lv[L + 1]}
        src = modis_src if L == 13 else gup
        ba.means_up(st, L, sorted(ks), (lambda L, src: lambda k: src(L, k))(L, src))
    land = {(f, pi, pj) for f in range(6) for pj in range(32) for pi in range(32)
            if (gprem[f, pj * 64:pj * 64 + 64, pi * 64:pi * 64 + 64, 3] > 0).any()}
    ba.means_up(st, 11, sorted(land | {(f, i // 2, j // 2) for f, i, j in st.lv[12]}), lambda k: gup(11, k))
    g = gprem.copy()
    for (f, pi, pj), p in st.lv[11].items():
        g[f, pj * 64:pj * 64 + 64, pi * 64:pi * 64 + 64] = p
    cur = np.stack([ba.area_mean2(g[f], 11, 0, 0) for f in range(6)])
    for L in range(10, 5, -1):
        n = (1 << L) // 64
        st.lv[L] = {(f, pi, pj): cur[f, pj * 64:pj * 64 + 64, pi * 64:pi * 64 + 64] for f in range(6) for pj in range(n) for pi in range(n)}
        if L > 6:
            cur = np.stack([ba.area_mean2(cur[f], L, 0, 0) for f in range(6)])
    # finer base pages are copied as bytes: the Wasatch model must not move by a rounding step
    files = []
    fine = {L: st.lv.pop(L) for L in (17, 18)}
    files = ba.write_pages(a.out, st)
    for e in base["levels"]:
        if e["level"] in fine:
            (a.out / e["file"]).write_bytes((a.base / e["file"]).read_bytes())
            files.append(e)
    rep["pyramid"] = ba.pyramid_check(a.out, range(6, 17))
    print(rep, [(e["level"], e["pages"]) for e in files], flush=True)
    base["levels"] = files
    base["wide"] = {"base": a.base.name, "source": "MODIS MCD43A4 500 m tiles h08 to h10, Sentinel-2 L2A 160 m below 6 km (wide_fetch.py)", "report": rep}
    (a.out / "index.json").write_text(json.dumps(base, indent=1))
    print(f"albedo done, {time.time() - t0:.0f} s", flush=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("what", choices=["heights", "albedo"])
    ap.add_argument("--season", default="fall", choices=["fall", "june"])
    ap.add_argument("--base", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    a = ap.parse_args()
    {"heights": heights, "albedo": albedo}[a.what](a)


if __name__ == "__main__":
    main()
