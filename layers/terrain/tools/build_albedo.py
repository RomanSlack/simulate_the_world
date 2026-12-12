"""terrain-0011: diffuse albedo pages (land surface colour) from measured data.

Pyramid on the same cube-sphere page grid as the height pages (64 x 64 cells of level P under
one level P - 6 node, 2-cell border, rows along j), one RGBA sample per cell centre:
linear albedo at the render channels (ADR 0016: 630 / 550 / 445 nm, from MODIS bands 1, 4, 3)
and coverage alpha (0 where the source has no land value: ocean, fill). Stored as u16 x 4
(value x 65535), rgb not premultiplied; means are taken on premultiplied values (rgb x alpha),
area-weighted (sphere cell areas), so every coarser cell is the mean of its four children
(AGENTS.md rule 4). Where alpha is 0 the rgb is filled from coarser levels so bilinear
filtering never darkens a coast.

Levels and sources (albedo_fetch.py makes the composites on the pod):
  6..10   global. Level 11 cells from MCD43A4 NBAR /8 overviews (block means, 3.7 km),
          median of the snow-free dates (14 Sep to 16 Oct, 2019 to 2023), then means.
  11..14  region (38 to 42 N, 114 to 109.5 W, face 4): level 14 (about 530 m) bilinear
          samples of the full 500 m composite of tiles h09v04 and h09v05, 2019 to 2022 only
          (2023 is held out for the error metric), then means.
  15..18  AOI (the ecology-0005 community field, 64 x 64 km around the Dive): level 18
          (about 33 m) = sum over the cell's top two communities of (share x community
          albedo), community albedos fitted to the MODIS pixels of natural ground (NLCD 2021
          not developed or cultivated) by ridge non-negative least squares; then scaled by a
          smooth ratio field so every level-14 cell's mean equals its MODIS value exactly.
          Under human land cover (NLCD 21-24, 81, 82) the level-14 target blends from MODIS
          to the community model (natural present, ADR 0004): weight clip((h - 0.1) / 0.4).

Output: $STW_DATA/derived/terrain/albedo/v1/A<level>.pages, index.json (metrics included).

Seasons (terrain-0016, ADR 0020 decision 3): `--season june` builds the same pyramid from the
June composites (albedo_fetch.py --season june: windows centred on day 169 and 177) into
v2-june/. Cells with no snow-free June date (seasonal snow in every window, or no data: the
southern polar night) take the fall composite's value where that one is snow-free, so the
background stays snow-free (snow comes from snow-ice) and keeps land everywhere. The community
model (levels 15 to 18) is refitted to the June pixels.
Page file: b"STWAPG01", u32 level, u32 count, u32 side (68); count x (u32 face, pi, pj)
sorted; then count x 68 x 68 x 4 u16 (r, g, b, alpha), rows along j.

Usage: python -I build_albedo.py [--season fall|june] [--out DIR]   (pod: /workspace/venv-pipe/bin/python)
"""
import argparse
import csv
import hashlib
import json
import os
import struct
import sys
import time
from pathlib import Path

import numpy as np
from scipy.optimize import nnls

sys.path.insert(0, str(Path(__file__).resolve().parent))
from build_pages import cell_area_weight, cell_latlon, face_uv_to_xyz, st_to_uv  # noqa: E402
from albedo_fetch import PIX, R_SIN, TILE_M, latlon_to_face_cell  # noqa: E402

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
SRC = STW / "derived/terrain/albedo/src"  # main() switches it per season
FALL_SRC = STW / "derived/terrain/albedo/src"
SEASONS = {  # name: (source dir, default output, days of year of the window centres)
    "fall": ("src", "v1", (266, 282)),
    "june": ("src-june", "v2-june", (169, 177)),
    "july": ("src-july", "v5-july", (190, 196)),  # terrain-0034; global levels from src-june's global (copied)
}
ROOT = Path(__file__).resolve().parents[3]
PAGE, BORDER = 64, 2
SIDE = PAGE + 2 * BORDER
L_G, L_GSRC, L_R, L_A = 10, 11, 14, 18
FACE = 4
REGION_BOX = (-114.0, 38.0, -109.5, 42.0)  # lon0, lat0, lon1, lat1 (north of 42 N at 114 W is face 2)
FIELD = STW / "derived/ecology/field/v1/S18.pages"  # main() --field picks the version
HLS = None  # terrain-0017: path of hls_fetch.py's composite.npz (June 30 m), or None
# terrain-0033: lidar cover un-mix (data-pipeline-0015 cells_filled.npz on the community-field grid), or None.
# HLS keeps only about 60% of the open-to-thicket contrast NEON REDB measures (pipeline/studies/neon_psf_check.py);
# the missing part is added as K_UNMIX x (c - cbar), c = canopy cover >= 2 m, cbar its Gaussian mean at UNMIX_R_M,
# zero-mean locally, so the level-14 forcing below keeps every MODIS mean (rule 4).
UNMIX = None
K_UNMIX = np.array([-0.0173, -0.0085, -0.0082])  # per band (r, g, b), fitted on 5,303 NEON REDB cells, r = 300 m
UNMIX_R_M = 300.0
NLCD = STW / "derived/ecology/aoi/nlcd.tif"
COMMUNITIES = ROOT / "layers/ecology/data/community_ids.csv"
HUMAN = (21, 22, 23, 24, 81, 82)
ALB_MIN, ALB_MAX = 0.005, 1.0
WATER_ALBEDO = 0.06  # ADR 0016 (Payne 1972) if the lake has no MODIS value
RIDGE = 5.0  # prior weight toward the mean, in pure-pixel equivalents
HELDOUT = 0x4D  # sha256 first byte below this: about 30% of 8 x 8 pixel blocks held out


# ---------------------------------------------------------------- small helpers


def area_mean2(prem, level, i0, j0):
    """2 x 2 area-weighted means of premultiplied (n, n, 4) cells starting at (i0, j0) of `level`."""
    n = prem.shape[0]
    ii, jj = np.meshgrid(i0 + np.arange(n), j0 + np.arange(n))
    w = cell_area_weight(level, ii, jj)[..., None]
    s = (prem * w).reshape(n // 2, 2, n // 2, 2, 4).sum(axis=(1, 3))
    ws = w.reshape(n // 2, 2, n // 2, 2, 1).sum(axis=(1, 3))
    return s / ws


def bilinear_grid(arr, level_src, level_dst, ii, jj, i_off=0, j_off=0):
    """Bilinear sample of the (n, n, C) cell array `arr` (cells of `level_src` starting at
    (i_off, j_off)) at the centres of level `level_dst` cells (ii, jj); clamped at the edges."""
    d = level_dst - level_src
    fi = (np.asarray(ii, np.float64) + 0.5) / (1 << d) - 0.5 - i_off
    fj = (np.asarray(jj, np.float64) + 0.5) / (1 << d) - 0.5 - j_off
    nj, ni = arr.shape[:2]
    i0 = np.clip(np.floor(fi).astype(np.int64), 0, ni - 2)
    j0 = np.clip(np.floor(fj).astype(np.int64), 0, nj - 2)
    tx = np.clip(fi - i0, 0, 1)[..., None]
    ty = np.clip(fj - j0, 0, 1)[..., None]
    return ((1 - tx) * (1 - ty) * arr[j0, i0] + tx * (1 - ty) * arr[j0, i0 + 1]
            + (1 - tx) * ty * arr[j0 + 1, i0] + tx * ty * arr[j0 + 1, i0 + 1])


def sin_rowcol(lat, lon, h, v):
    """Fractional (row, col) in pixels of tile (h, v) (centres at k + 0.5)."""
    la = np.radians(lat)
    x = R_SIN * np.radians(lon) * np.cos(la)
    y = R_SIN * la
    col = (x - (-20015109.354 + h * TILE_M)) / PIX
    row = ((10007554.677 - v * TILE_M) - y) / PIX
    return row, col


class Region:
    """The 500 m composites of tiles h09v04 (rows 0..2399) and h09v05 (rows 2400..4799)."""

    def __init__(self):
        z = np.load(SRC / "region.npz")
        assert [tuple(t) for t in z["tiles"]] == [(9, 4), (9, 5)]
        keys = [k[:-4] for k in z.files if k.endswith("_rgb")]
        self.c = {k: z[f"{k}_rgb"].astype(np.float64) / 1e4 for k in keys}
        self.fallback_px = {}
        if SRC != FALL_SRC:
            # no snow-free date this season: the fall composite (snow-free there) for the build
            # inputs; the held-out and diagnostic years drop those pixels instead
            fz = np.load(FALL_SRC / "region.npz")
            for k in keys:
                m = z[f"{k}_nfree"] == 0
                if k in ("all", "train"):
                    fb = m & (fz[f"{k}_nfree"] > 0)
                    self.c[k][:, fb] = fz[f"{k}_rgb"][:, fb].astype(np.float64) / 1e4
                    self.fallback_px[k] = int(fb.sum())
                else:
                    self.c[k][:, m] = 0.0
        if "y2023" not in self.c:  # quick test data (albedo_fetch.py --quick): no held-out year
            self.c["y2023"] = self.c["all"]

    def rowcol(self, lat, lon):
        r, c = sin_rowcol(lat, lon, 9, 4)
        return r, c  # v05 continues below v04 in the same column frame

    def sample(self, lat, lon, which="train"):
        """Bilinear, normalised by valid weights: (rgb (..., 3), valid, inside)."""
        a = self.c[which]
        r, c = self.rowcol(lat, lon)
        inside = (r >= 0) & (r < 4800) & (c >= 0) & (c < 2400)
        fr, fc = r - 0.5, c - 0.5
        r0 = np.clip(np.floor(fr).astype(np.int64), 0, 4798)
        c0 = np.clip(np.floor(fc).astype(np.int64), 0, 2398)
        tr, tc = np.clip(fr - r0, 0, 1), np.clip(fc - c0, 0, 1)
        acc = np.zeros(np.shape(lat) + (3,))
        wsum = np.zeros(np.shape(lat))
        for dr, dc, w in ((0, 0, (1 - tr) * (1 - tc)), (0, 1, (1 - tr) * tc), (1, 0, tr * (1 - tc)), (1, 1, tr * tc)):
            v = a[:, r0 + dr, c0 + dc]
            ok = v[0] > 0
            acc += np.where(ok, w, 0)[..., None] * np.moveaxis(v, 0, -1)
            wsum += np.where(ok, w, 0)
        valid = inside & (wsum > 0.5)
        rgb = acc / np.maximum(wsum, 1e-9)[..., None]
        return rgb, valid, inside

    def pixel(self, lat, lon):
        r, c = self.rowcol(lat, lon)
        return np.floor(r).astype(np.int64), np.floor(c).astype(np.int64)


# ---------------------------------------------------------------- the pyramid store


class Store:
    """level -> {(face, pi, pj): (64, 64, 4) premultiplied rgb x alpha, alpha}."""

    def __init__(self):
        self.lv = {}

    def page(self, level, key):
        return self.lv.get(level, {}).get(key)

    def lookup(self, level, face, i, j):
        """Premultiplied values at cells (i, j) of `level` on `face` (any ints, may be off the
        face: re-projected); missing pages fall back to the parent cell (nearest)."""
        i = np.asarray(i, np.int64)
        j = np.asarray(j, np.int64)
        out = np.zeros(i.shape + (4,))
        n = 1 << level
        off = (i < 0) | (i >= n) | (j < 0) | (j >= n)
        if off.any():
            s = (i[off] + 0.5) / n
            t = (j[off] + 0.5) / n
            x, y, z = face_uv_to_xyz(face, st_to_uv(s), st_to_uv(t))
            nrm = np.sqrt(x * x + y * y + z * z)
            lat = np.degrees(np.arcsin(z / nrm))
            lon = np.degrees(np.arctan2(y, x))
            f2, i2, j2 = latlon_to_face_cell(lat, lon, level)
            for f in np.unique(f2):
                m = f2 == f
                idx = np.flatnonzero(off)[m]
                out.reshape(-1, 4)[idx] = self.lookup(level, int(f), i2[m], j2[m]).reshape(-1, 4)
        on = ~off
        if on.any():
            ii, jj = i[on], j[on]
            pi, pj = ii // PAGE, jj // PAGE
            vals = np.zeros(ii.shape + (4,))
            miss = np.ones(ii.shape, bool)
            pages = self.lv.get(level, {})
            for key in set(zip(pi.tolist(), pj.tolist())):
                p = pages.get((face, key[0], key[1]))
                if p is None:
                    continue
                m = (pi == key[0]) & (pj == key[1])
                vals[m] = p[jj[m] - key[1] * PAGE, ii[m] - key[0] * PAGE]
                miss[m] = False
            if miss.any():
                if level <= 6:
                    vals[miss] = 0.0
                else:
                    vals[miss] = self.lookup(level - 1, face, ii[miss] >> 1, jj[miss] >> 1)
            out[on] = vals
        return out

    def rgb_filled(self, level, face, i, j):
        """Un-premultiplied rgb; where alpha is 0, the rgb of the nearest coarser level with land."""
        p = self.lookup(level, face, i, j)
        a = p[..., 3:]
        rgb = np.where(a > 1e-6, p[..., :3] / np.maximum(a, 1e-6), np.nan)
        bad = np.isnan(rgb[..., 0])
        if bad.any():
            if level > 6:
                rgb[bad] = self.rgb_filled(level - 1, face, np.asarray(i)[bad] >> 1, np.asarray(j)[bad] >> 1)[0]
            else:
                rgb[bad] = 0.2
        return rgb, a[..., 0]

    def bordered(self, level, key):
        f, pi, pj = key
        a = np.arange(-BORDER, PAGE + BORDER)
        ii, jj = np.meshgrid(pi * PAGE + a, pj * PAGE + a)
        rgb, al = self.rgb_filled(level, f, ii, jj)
        return np.concatenate([rgb, al[..., None]], axis=-1)


def means_up(store, level, keys, source):
    """Pages `keys` of `level`: per quadrant the area mean of the child page if it exists,
    else `source(key)` (premultiplied (64, 64, 4))."""
    out = {}
    for key in keys:
        f, pi, pj = key
        v = None
        for qj in range(2):
            for qi in range(2):
                c = store.page(level + 1, (f, 2 * pi + qi, 2 * pj + qj))
                if c is None:
                    continue
                if v is None:
                    v = np.full((PAGE, PAGE, 4), np.nan)
                v[qj * 32:(qj + 1) * 32, qi * 32:(qi + 1) * 32] = area_mean2(c, level + 1, (2 * pi + qi) * PAGE, (2 * pj + qj) * PAGE)
        if v is None:
            v = source(key)
        elif np.isnan(v).any():
            v = np.where(np.isnan(v), source(key), v)
        out[key] = v
    store.lv[level] = out
    return out


# ---------------------------------------------------------------- sources


def load_global():
    z = np.load(SRC / "global_l11.npz")
    assert int(z["level"]) == L_GSRC
    n = 1 << L_GSRC
    rgb = z["rgb"].astype(np.float64).reshape(3, 6, n, n) / 1e4
    snow = z["snow"].reshape(6, n, n)
    nfb = 0
    if SRC != FALL_SRC:
        # no snow-free date this season (seasonal snow, polar night): the fall value where
        # that is snow-free or where this season has no data at all
        fz = np.load(FALL_SRC / "global_l11.npz")
        frgb = fz["rgb"].astype(np.float64).reshape(3, 6, n, n) / 1e4
        fsnow = fz["snow"].reshape(6, n, n)
        have, fhave = rgb[0] > 0, frgb[0] > 0
        fb = (z["n_free"].reshape(6, n, n) == 0) & fhave & (~fsnow.astype(bool) | ~have)
        rgb[:, fb] = frgb[:, fb]
        snow = np.where(fb, fsnow, snow)
        nfb = int(fb.sum())
    alpha = (rgb[0] > 0).astype(np.float64)
    rgb = np.clip(rgb, ALB_MIN, ALB_MAX)
    prem = np.concatenate([np.moveaxis(rgb, 0, -1) * alpha[..., None], alpha[..., None]], axis=-1)  # (6, n, n, 4)
    return prem, snow, nfb


def region_pages(L):
    """Pages of level L on face 4 covering REGION_BOX (a rectangle of page keys)."""
    lon0, lat0, lon1, lat1 = REGION_BOX
    t = np.linspace(0, 1, 200)
    lat = np.concatenate([lat0 + 0 * t, lat1 + 0 * t, lat0 + (lat1 - lat0) * t, lat0 + (lat1 - lat0) * t])
    lon = np.concatenate([lon0 + (lon1 - lon0) * t, lon0 + (lon1 - lon0) * t, lon0 + 0 * t, lon1 + 0 * t])
    f, i, j = latlon_to_face_cell(lat, lon, L)
    assert (f == FACE).all()
    return [(FACE, pi, pj) for pj in range(j.min() // PAGE, j.max() // PAGE + 1) for pi in range(i.min() // PAGE, i.max() // PAGE + 1)]


def read_field():
    with open(FIELD, "rb") as fh:
        assert fh.read(8) == b"STWEPG01"
        level, n, page, words = struct.unpack("<IIII", fh.read(16))
        keys = [struct.unpack("<III", fh.read(12)) for _ in range(n)]
        data = np.frombuffer(fh.read(), "<u4").reshape(n, page, page, words)
    assert level == L_A and page == PAGE and words == 1
    return {k: data[q, ..., 0] for q, k in enumerate(keys)}


def nlcd_at(lat, lon):
    import rasterio
    from pyproj import Transformer
    tr = Transformer.from_crs("EPSG:4326", "EPSG:5070", always_xy=True)
    x, y = tr.transform(lon, lat)
    with rasterio.open(NLCD) as d:
        a = d.read(1)
        r, c = rasterio.transform.rowcol(d.transform, x, y)
    r, c = np.asarray(r).reshape(np.shape(lat)), np.asarray(c).reshape(np.shape(lat))
    ok = (r >= 0) & (r < a.shape[0]) & (c >= 0) & (c < a.shape[1])
    out = np.zeros(r.shape, np.uint8)
    out[ok] = a[r[ok], c[ok]]
    return out


def heldout_block(brow, bcol):
    return np.array([hashlib.sha256(f"terrain-0011:{r}:{c}".encode()).digest()[0] < HELDOUT for r, c in zip(brow.ravel(), bcol.ravel())]).reshape(brow.shape)


def fit_communities(F, y, train, k):
    """Ridge NNLS per band: F (n, k) shares, y (n, 3). Returns (k, 3)."""
    A = np.zeros((k, 3))
    ybar = y[train].mean(axis=0)
    lam = np.sqrt(RIDGE)
    for b in range(3):
        M = np.vstack([F[train], lam * np.eye(k)])
        rhs = np.concatenate([y[train, b], lam * np.full(k, ybar[b])])
        A[:, b], _ = nnls(M, rhs)
    return A


def fit_cells(c0, c1, w0, y, sel, k):
    """fit_communities for cells with at most two communities each (shares w0, 1 - w0):
    the same ridge NNLS, solved through its normal equations (millions of rows)."""
    a, b, wa = c0[sel], c1[sel], w0[sel]
    wb = np.where(b >= 0, 1 - wa, 0.0)
    b = np.maximum(b, 0)
    G = np.zeros((k, k))
    np.add.at(G, (a, a), wa * wa)
    np.add.at(G, (b, b), wb * wb)
    np.add.at(G, (a, b), wa * wb)
    np.add.at(G, (b, a), wa * wb)
    G += RIDGE * np.eye(k)
    R = np.linalg.cholesky(G).T  # G = R^T R
    ybar = y[sel].mean(axis=0)
    A = np.zeros((k, 3))
    for band in range(3):
        h = np.zeros(k)
        np.add.at(h, a, wa * y[sel, band])
        np.add.at(h, b, wb * y[sel, band])
        h += RIDGE * ybar[band]
        A[:, band], _ = nnls(R, np.linalg.solve(R.T, h))
    return A


def build_aoi(store, reg, metrics, figs):
    """Level 18 pages over the community field; the targets are store.lv[14] source values."""
    field = read_field()
    pis = sorted({k[1] for k in field})
    pjs = sorted({k[2] for k in field})
    ci0, cj0 = pis[0] * PAGE, pjs[0] * PAGE
    ni, nj = (pis[-1] - pis[0] + 1) * PAGE, (pjs[-1] - pjs[0] + 1) * PAGE
    assert ni % 16 == 0 and nj % 16 == 0 and ci0 % 16 == 0 and cj0 % 16 == 0
    state = np.full((nj, ni), (1023 | (1023 << 10)), np.uint32)
    for (f, pi, pj), p in field.items():
        assert f == FACE
        state[(pj - pjs[0]) * PAGE:(pj - pjs[0] + 1) * PAGE, (pi - pis[0]) * PAGE:(pi - pis[0] + 1) * PAGE] = p
    id0 = (state & 1023).astype(np.int64)
    id1 = ((state >> 10) & 1023).astype(np.int64)
    w0 = ((state >> 20) & 255).astype(np.float64) / 255.0
    with open(COMMUNITIES) as fh:
        names = {int(r["id"]): r["name"] for r in csv.DictReader(fh)}
    K = max(names) + 2  # communities, then water
    WATER = K - 1

    def col(x):
        return np.where(x == 1022, WATER, np.where(x == 1023, -1, x))

    c0, c1 = col(id0), col(id1)
    has = c0 >= 0
    ii, jj = np.meshgrid(ci0 + np.arange(ni), cj0 + np.arange(nj))
    lat, lon = cell_latlon(FACE, L_A, ii, jj)
    land = nlcd_at(lat, lon)
    human = np.isin(land, HUMAN)

    # ---- fit at MODIS pixels
    pr, pc = reg.pixel(lat, lon)
    r0, c0p = pr.min(), pc.min()
    nr, nc = pr.max() - r0 + 1, pc.max() - c0p + 1
    px = (pr - r0) * nc + (pc - c0p)
    npx = nr * nc
    cnt = np.bincount(px.ravel(), minlength=npx).astype(np.float64)
    cov = np.bincount(px[has], minlength=npx) / np.maximum(cnt, 1)
    hum = np.bincount(px[human], minlength=npx) / np.maximum(cnt, 1)
    F = np.zeros((npx, K))
    for cc, w in ((c0, w0), (c1, 1 - w0)):
        m = has & (cc >= 0)
        np.add.at(F, (px[m], cc[m]), w[m])
    F /= np.maximum(cnt, 1)[:, None]
    rr, ccol = np.divmod(np.arange(npx), nc)
    y = reg.c["train"][:, r0 + rr, c0p + ccol].T  # (npx, 3)
    y23 = reg.c["y2023"][:, r0 + rr, c0p + ccol].T
    full = cnt >= 0.8 * cnt.max()
    nat = full & (cov >= 0.95) & (hum < 0.05) & (y[:, 0] > 0)
    held = heldout_block((r0 + rr) // 8, (c0p + ccol) // 8)
    train = nat & ~held
    test = nat & held
    A_tr = fit_communities(F, y, train, K)
    pred = F @ A_tr
    base = y[train].mean(axis=0)
    rm = lambda e: np.sqrt((e ** 2).mean(axis=0))  # noqa: E731
    metrics["community_model"] = {
        "pixels_natural": int(nat.sum()), "pixels_train": int(train.sum()), "pixels_heldout": int(test.sum()),
        "heldout_rmse_rgb": rm(pred[test] - y[test]).round(5).tolist(),
        "heldout_bias_rgb": (pred[test] - y[test]).mean(axis=0).round(5).tolist(),
        "heldout_constant_rmse_rgb": rm(base - y[test]).round(5).tolist(),
        "heldout_mean_rgb": y[test].mean(axis=0).round(5).tolist(),
        "train_rmse_rgb": rm(pred[train] - y[train]).round(5).tolist(),
    }
    A = fit_communities(F, y, nat, K)
    if (F[nat, WATER] > 0.5).sum() < 5:
        A[WATER] = WATER_ALBEDO
    used = np.bincount(c0[has], minlength=K)
    metrics["community_albedo"] = [{"id": int(k), "name": names.get(k, "water"), "rgb": A[k].round(4).tolist(),
                                    "leaves_l18": int(used[k])} for k in range(K) if used[k] > 0]
    print("community model:", json.dumps(metrics["community_model"]), flush=True)
    measured = None
    if HLS is not None:
        A, measured = hls_model(metrics, names, K, WATER, c0, c1, w0, has, human, px, npx, cnt, full, y, r0, c0p, nc, (ci0, cj0, ni, nj))
        metrics["community_albedo_modis_fit"] = metrics["community_albedo"]
        metrics["community_albedo"] = [{"id": int(k), "name": names.get(k, "water"), "rgb": A[k].round(4).tolist(),
                                        "leaves_l18": int(used[k])} for k in range(K) if used[k] > 0]

    # ---- level 18 model and the level 14 targets
    model = np.where(has[..., None], w0[..., None] * A[np.maximum(c0, 0)] + (1 - w0[..., None]) * A[np.maximum(c1, 0)], np.nan)
    if measured is not None:  # natural ground with a clear June HLS value: the measurement itself
        model = np.where(measured[1][..., None], measured[0], model)
        if UNMIX is not None:
            model = unmix(model, measured[1], ni, nj, metrics)
    i14, j14 = ci0 // 16, cj0 // 16
    n14i, n14j = ni // 16, nj // 16
    I14, J14 = np.meshgrid(i14 + np.arange(n14i), j14 + np.arange(n14j))
    lat14, lon14 = cell_latlon(FACE, L_R, I14, J14)
    m14rgb, m14ok, _ = reg.sample(lat14, lon14, "train")
    # cells without a community take the MODIS value (bilinear from level 14) as their model
    up = bilinear_grid(np.where(m14ok[..., None], m14rgb, np.nan), L_R, L_A, ii, jj, i14, j14)
    model = np.where(np.isnan(model), up, model)
    nodata = np.isnan(model[..., 0])
    model = np.where(nodata[..., None], 0.2, model)
    w = cell_area_weight(L_A, ii, jj)

    def bmean(x):
        return (x * w[..., None]).reshape(n14j, 16, n14i, 16, -1).sum(axis=(1, 3)) / w.reshape(n14j, 16, n14i, 16).sum(axis=(1, 3))[..., None]

    mod14 = bmean(model)
    h14 = bmean(human[..., None].astype(np.float64))[..., 0]
    wh = np.clip((h14 - 0.1) / 0.4, 0, 1)[..., None]
    T = np.where(m14ok[..., None], (1 - wh) * m14rgb + wh * mod14, mod14)
    ratio = np.clip(T / np.maximum(mod14, 1e-4), 0.25, 4.0)
    for _ in range(4):
        r18 = bilinear_grid(ratio, L_R, L_A, ii, jj, i14, j14)
        m = bmean(model * r18)
        ratio = ratio * T / np.maximum(m, 1e-5)
    a18 = model * bilinear_grid(ratio, L_R, L_A, ii, jj, i14, j14)
    fix = T / np.maximum(bmean(a18), 1e-5)
    metrics["aoi_forcing_last_fix"] = {"p99": float(np.percentile(np.abs(fix - 1), 99)), "max": float(np.abs(fix - 1).max())}
    a18 = a18 * np.repeat(np.repeat(fix, 16, axis=0), 16, axis=1)
    a18 = np.clip(a18, ALB_MIN, ALB_MAX)
    alpha = (~nodata).astype(np.float64)
    prem = np.concatenate([a18 * alpha[..., None], alpha[..., None]], axis=-1)
    pages = {}
    for pj in pjs:
        for pi in pis:
            sl = (slice((pj - pjs[0]) * PAGE, (pj - pjs[0] + 1) * PAGE), slice((pi - pis[0]) * PAGE, (pi - pis[0] + 1) * PAGE))
            pages[(FACE, pi, pj)] = prem[sl]
    store.lv[L_A] = pages
    metrics["aoi"] = {"pages_l18": len(pages), "cells_l18": int(ni * nj), "human_share": float(human.mean()),
                      "community_share": float(has.mean()), "human_l14_cells_blended": int((wh[..., 0] > 0).sum())}
    figs["aoi"] = (a18, model, np.where(m14ok[..., None], m14rgb, 0), human)
    return (i14, j14, n14i, n14j), h14


def unmix(model, meas, ni, nj, metrics):
    """terrain-0033: model + K_UNMIX x (c - cbar) on measured natural cells with lidar cover."""
    from scipy.ndimage import gaussian_filter
    z = np.load(UNMIX)
    c = np.full((nj, ni), np.nan)
    c[z["j"], z["i"]] = z["h_2_3"] + z["h_3_6"] + z["h_gt6"]
    have = np.isfinite(c) & meas
    sig = UNMIX_R_M / 33.0
    num = gaussian_filter(np.where(have, c, 0.0), sig)
    den = gaussian_filter(have.astype(np.float64), sig)
    dc = np.where(have, c - num / np.maximum(den, 1e-6), 0.0)
    out = np.clip(model + dc[..., None] * K_UNMIX, ALB_MIN, ALB_MAX)
    src = z["source"]
    metrics["unmix"] = {"cover": str(UNMIX), "k_rgb": K_UNMIX.tolist(), "radius_m": UNMIX_R_M, "cells": int(have.sum()),
                        "cells_by_source": {int(v): int((src == v).sum()) for v in np.unique(src)},
                        "dc_p5_p95": np.percentile(dc[have], [5, 95]).round(3).tolist() if have.any() else None,
                        "mean_change_rgb": (out[have] - model[have]).mean(axis=0).round(5).tolist() if have.any() else None}
    print("unmix:", json.dumps(metrics["unmix"]), flush=True)
    return out


def hls_model(metrics, names, K, WATER, c0, c1, w0, has, human, px, npx, cnt, full, y, r0, c0p, nc, box):
    """terrain-0017: June HLS 30 m reflectance (hls_fetch.py) on the level 18 cells.
    Calibrated to MODIS NBAR by a per-band gain at 500 m pixels fully covered by clear HLS
    cells; the community albedos refitted to the calibrated 33 m cells of natural ground
    (much purer than 500 m pixels). Returns (community albedos (K, 3), (measured rgb
    (nj, ni, 3), where to use it))."""
    z = np.load(HLS)
    assert (int(z["ci0"]), int(z["cj0"]), int(z["ni"]), int(z["nj"])) == box, "HLS grid != community field grid"
    hb = z["train_bgrn"].astype(np.float64) / 1e4
    h23 = z["y2023_bgrn"].astype(np.float64) / 1e4
    hrgb = np.stack([hb[2], hb[1], hb[0]], axis=-1)
    hok = hb[0] > 0
    ndvi = (hb[3] - hb[2]) / np.maximum(hb[3] + hb[2], 1e-4)
    rm = lambda e: np.sqrt((e ** 2).mean(axis=0))  # noqa: E731
    # ---- calibration against MODIS NBAR at 500 m
    hc = np.bincount(px[hok], minlength=npx).astype(np.float64)
    hs = np.stack([np.bincount(px[hok], hrgb[hok][:, b], minlength=npx) for b in range(3)], axis=-1) / np.maximum(hc, 1)[:, None]
    cal = full & (hc >= 0.9 * cnt) & (y[:, 0] > 0)
    gain = (hs[cal] * y[cal]).sum(axis=0) / (hs[cal] ** 2).sum(axis=0)
    gr = lambda x: float(np.median(x[:, 1] / x[:, 0]))  # noqa: E731
    metrics["hls_vs_modis_500m"] = {
        "pixels": int(cal.sum()), "gain_rgb": gain.round(4).tolist(),
        "rmse_rgb_raw": rm(hs[cal] - y[cal]).round(5).tolist(), "rmse_rgb_calibrated": rm(hs[cal] * gain - y[cal]).round(5).tolist(),
        "mean_modis_rgb": y[cal].mean(axis=0).round(4).tolist(), "mean_hls_rgb": hs[cal].mean(axis=0).round(4).tolist(),
        "median_g_over_r_modis": round(gr(y[cal]), 3), "median_g_over_r_hls": round(gr(hs[cal]), 3),
        "hls_cells_with_data": float(hok.mean()), "median_clear_dates": float(np.median(z["train_nobs"][hok])),
    }
    print("HLS vs MODIS:", json.dumps(metrics["hls_vs_modis_500m"]), flush=True)
    hrgb = np.clip(hrgb * gain, ALB_MIN, ALB_MAX)
    # ---- community fit at 33 m cells of natural ground
    nat = hok & has & ~human
    flat = lambda x: x.reshape(-1)  # noqa: E731
    yc = hrgb.reshape(-1, 3)
    pr_blk = (px // nc + r0) // 8
    pc_blk = (px % nc + c0p) // 8
    ub, inv = np.unique(np.stack([flat(pr_blk), flat(pc_blk)]), axis=1, return_inverse=True)
    held = heldout_block(ub[0], ub[1])[inv.reshape(-1)]
    c0f, c1f, w0f, natf = flat(c0), flat(c1), flat(w0), flat(nat)
    train, test = natf & ~held, natf & held
    A_tr = fit_cells(c0f, c1f, w0f, yc, train, K)

    def pred(A, sel):
        p = w0f[sel, None] * A[np.maximum(c0f[sel], 0)]
        return p + np.where(c1f[sel] >= 0, 1 - w0f[sel], 0)[:, None] * A[np.maximum(c1f[sel], 0)]

    e = pred(A_tr, test) - yc[test]
    h23f = np.stack([h23[2], h23[1], h23[0]], axis=-1).reshape(-1, 3) * gain
    yr = natf & (h23f[:, 0] > 0)
    metrics["community_model_33m"] = {
        "cells_train": int(train.sum()), "cells_heldout": int(test.sum()),
        "heldout_rmse_rgb": rm(e).round(5).tolist(), "heldout_bias_rgb": e.mean(axis=0).round(5).tolist(),
        "heldout_constant_rmse_rgb": rm(yc[train].mean(axis=0) - yc[test]).round(5).tolist(),
        "hls_train_vs_2023_rmse_rgb": rm(yc[yr] - h23f[yr]).round(5).tolist(), "cells_2023": int(yr.sum()),
    }
    print("community model 33 m:", json.dumps(metrics["community_model_33m"]), flush=True)
    A = fit_cells(c0f, c1f, w0f, yc, natf, K)
    if (natf & (c0f == WATER)).sum() < 5:
        A[WATER] = WATER_ALBEDO
    # ---- Gambel oak (1098 continuous, patchy, mixed montane): what pure cells measure
    ndf = flat(ndvi)
    oak = []
    for k, name in sorted(names.items()):
        if "Gambel Oak" not in name:
            continue
        pure = natf & (c0f == k) & (w0f >= 0.9)
        if pure.sum() < 20:
            continue
        v = yc[pure]
        dense = pure & (ndf >= 0.5)
        oak.append({"id": k, "name": name, "rgb_fit": A[k].round(4).tolist(), "g_over_r_fit": round(float(A[k, 1] / A[k, 0]), 3),
                    "pure_cells": int(pure.sum()), "pure_median_rgb": np.median(v, axis=0).round(4).tolist(),
                    "pure_median_g_over_r": round(gr(v), 3), "pure_median_ndvi": round(float(np.median(ndf[pure])), 3),
                    "pure_ndvi_ge_0.5_share": round(float(dense.sum() / pure.sum()), 3),
                    "dense_median_rgb": np.median(yc[dense], axis=0).round(4).tolist() if dense.any() else None,
                    "dense_median_g_over_r": round(gr(yc[dense]), 3) if dense.sum() > 5 else None})
    metrics["gambel_oak"] = oak
    # per community, pure natural cells: what a stand shader under the albedo should keep
    # (cover proxy NDVI; terrain-0017 for trees-conifer and trees-broadleaf)
    table = []
    for k in range(K):
        pure = natf & (c0f == k) & (w0f >= 0.9)
        if pure.sum() < 200:
            continue
        v, nd = yc[pure], ndf[pure]
        table.append({"id": int(k), "name": names.get(k, "water"), "pure_cells": int(pure.sum()),
                      "ndvi_p10_p50_p90": np.percentile(nd, [10, 50, 90]).round(3).tolist(),
                      "share_ndvi_ge_0.5": round(float((nd >= 0.5).mean()), 3),
                      "median_rgb": np.median(v, axis=0).round(4).tolist(), "median_g_over_r": round(gr(v), 3),
                      "fit_rgb": A[k].round(4).tolist()})
    metrics["community_june_hls"] = table
    print("Gambel oak:", json.dumps(oak), flush=True)
    return A, (hrgb, nat)


# ---------------------------------------------------------------- output


def write_pages(out, store):
    files = []
    for level in sorted(store.lv):
        keys = sorted(store.lv[level])
        name = f"A{level:02d}.pages"
        h = hashlib.sha256()
        with open(out / name, "wb") as fh:
            hdr = b"STWAPG01" + struct.pack("<III", level, len(keys), SIDE)
            dirb = b"".join(struct.pack("<III", *k) for k in keys)
            fh.write(hdr)
            fh.write(dirb)
            h.update(hdr + dirb)
            for k in keys:
                b = store.bordered(level, k)
                q = np.round(np.clip(b, 0, 1) * 65535).astype("<u2").tobytes()
                fh.write(q)
                h.update(q)
        files.append({"level": level, "file": name, "pages": len(keys), "bytes": (out / name).stat().st_size, "sha256": h.hexdigest()})
        print(f"wrote {name}: {len(keys)} pages", flush=True)
    return files


def read_written(out, level):
    with open(out / f"A{level:02d}.pages", "rb") as fh:
        assert fh.read(8) == b"STWAPG01"
        lv, n, side = struct.unpack("<III", fh.read(12))
        keys = [struct.unpack("<III", fh.read(12)) for _ in range(n)]
        data = np.frombuffer(fh.read(), "<u2").reshape(n, side, side, 4).astype(np.float64) / 65535.0
    return {k: data[q] for q, k in enumerate(keys)}


def pyramid_check(out, levels):
    """Decoded pages: every parent cell against the area mean of its four children
    (premultiplied), relative per band, cells with alpha > 0.5 and value > 0.01."""
    rel_all, abs_all = [], []
    pages = {L: read_written(out, L) for L in levels}
    for L in levels:
        if L + 1 not in pages:
            continue
        for (f, pi, pj), p in pages[L].items():
            par = p[BORDER:-BORDER, BORDER:-BORDER]
            parp = np.concatenate([par[..., :3] * par[..., 3:], par[..., 3:]], axis=-1)
            for qj in range(2):
                for qi in range(2):
                    c = pages[L + 1].get((f, 2 * pi + qi, 2 * pj + qj))
                    if c is None:
                        continue
                    ci = c[BORDER:-BORDER, BORDER:-BORDER]
                    cp = np.concatenate([ci[..., :3] * ci[..., 3:], ci[..., 3:]], axis=-1)
                    m = area_mean2(cp, L + 1, (2 * pi + qi) * PAGE, (2 * pj + qj) * PAGE)
                    q = parp[qj * 32:(qj + 1) * 32, qi * 32:(qi + 1) * 32]
                    ok = (q[..., 3] > 0.5) & (q[..., :3].min(axis=-1) > 0.01)
                    d = np.abs(q[..., :3] - m[..., :3])[ok]
                    rel_all.append((d / q[..., :3][ok]).ravel())
                    abs_all.append(d.ravel())
    rel = np.concatenate(rel_all)
    ab = np.concatenate(abs_all)
    return {"cells_x_bands": int(rel.size), "rel_max": float(rel.max()), "rel_p99": float(np.percentile(rel, 99)),
            "rel_mean": float(rel.mean()), "abs_max": float(ab.max()), "share_over_1pct": float((rel > 0.01).mean())}


def eval_heldout_year(out, reg, aoi_box, h14):
    """Final level-14 pages vs the 2023 composite (not used in the build), level-14 cells of the
    region with both valid and outside the AOI human blend; plus the floor (2019-2022 vs 2023)."""
    pages = read_written(out, L_R)
    got, ref, flo = [], [], []
    i14, j14, n14i, n14j = aoi_box
    for (f, pi, pj), p in pages.items():
        ii, jj = np.meshgrid(pi * PAGE + np.arange(PAGE), pj * PAGE + np.arange(PAGE))
        lat, lon = cell_latlon(f, L_R, ii, jj)
        lon0, lat0, lon1, lat1 = REGION_BOX
        inbox = (lat >= lat0) & (lat <= lat1) & (lon >= lon0) & (lon <= lon1)
        r23, ok23, _ = reg.sample(lat, lon, "y2023")
        rtr, oktr, _ = reg.sample(lat, lon, "train")
        v = p[BORDER:-BORDER, BORDER:-BORDER]
        ok = inbox & ok23 & oktr & (v[..., 3] > 0.999)
        ai, aj = ii - i14, jj - j14
        inaoi = (ai >= 0) & (ai < n14i) & (aj >= 0) & (aj < n14j)
        hb = np.zeros(ii.shape)
        hb[inaoi] = h14[aj[inaoi], ai[inaoi]]
        ok &= hb <= 0.1
        got.append(v[..., :3][ok])
        ref.append(r23[ok])
        flo.append(rtr[ok])
    g, r, fl = np.concatenate(got), np.concatenate(ref), np.concatenate(flo)
    rm = lambda e: np.sqrt((e ** 2).mean(axis=0))  # noqa: E731
    return {"cells_l14": int(len(g)), "rmse_rgb": rm(g - r).round(5).tolist(), "bias_rgb": (g - r).mean(axis=0).round(5).tolist(),
            "rel_rmse_rgb": (rm(g - r) / r.mean(axis=0)).round(4).tolist(), "mean_ref_rgb": r.mean(axis=0).round(4).tolist(),
            "floor_rmse_rgb_train_vs_2023": rm(fl - r).round(5).tolist()}


def eval_overview_vs_full(gprem, reg):
    """Global level-11 cells (from /8 overviews) vs the full-resolution composite (all years)
    averaged into the same cells, over the region box: is the overview path unbiased?"""
    lon0, lat0, lon1, lat1 = REGION_BOX
    f, i, j = latlon_to_face_cell(np.array([lat0, lat1]), np.array([lon0, lon1]), L_GSRC)
    I, J = np.meshgrid(np.arange(i.min(), i.max() + 1), np.arange(min(j), max(j) + 1))
    sub = 8  # 8 x 8 level-14 samples per level-11 cell
    ii = (I[..., None, None] * sub + np.arange(sub)[None, None, None, :])
    jj = (J[..., None, None] * sub + np.arange(sub)[None, None, :, None])
    ii, jj = np.broadcast_arrays(ii, jj)
    lat, lon = cell_latlon(FACE, L_GSRC + 3, ii, jj)
    rgb, ok, _ = reg.sample(lat, lon, "all")
    full = np.where(ok[..., None], rgb, 0).sum(axis=(2, 3)) / np.maximum(ok.sum(axis=(2, 3)), 1)[..., None]
    allok = ok.all(axis=(2, 3))
    g = gprem[FACE, J, I]
    m = allok & (g[..., 3] > 0)
    d = g[..., :3][m] - full[m]
    return {"cells_l11": int(m.sum()), "rmse_rgb": np.sqrt((d ** 2).mean(axis=0)).round(5).tolist(), "bias_rgb": d.mean(axis=0).round(5).tolist()}


def to_srgb8(x):
    x = np.clip(x, 0, 1)
    s = np.where(x <= 0.0031308, 12.92 * x, 1.055 * np.power(x, 1 / 2.4) - 0.055)
    return np.round(s * 255).astype(np.uint8)


def figures(out, store, figs):
    from PIL import Image
    # global equirectangular from level 10, 1440 x 720, scaled x 2 for visibility (labelled)
    lat = 90 - (np.arange(720) + 0.5) / 4
    lon = -180 + (np.arange(1440) + 0.5) / 4
    LO, LA = np.meshgrid(lon, lat)
    f, i, j = latlon_to_face_cell(LA, LO, L_G)
    img = np.zeros(LA.shape + (3,))
    for ff in range(6):
        m = f == ff
        rgb, a = store.rgb_filled(L_G, ff, i[m], j[m])
        img[m] = np.where(a[:, None] > 0.5, rgb, [0.02, 0.03, 0.06])
    Image.fromarray(to_srgb8(img)).save(out / "global_l10.png")
    a18, model, modis14, human = figs["aoi"]
    s = 2
    def ds(x):
        n0, n1 = x.shape[0] // s * s, x.shape[1] // s * s
        return x[:n0, :n1].reshape(n0 // s, s, n1 // s, s, -1).mean(axis=(1, 3))
    m14 = np.repeat(np.repeat(modis14, 16, 0), 16, 1)
    # face 4 near the AOI: i grows south, j grows east, so the transpose puts north up, east right
    row = np.concatenate([ds(x).transpose(1, 0, 2) for x in (m14, model, a18)], axis=1)
    Image.fromarray(to_srgb8(row)).save(out / "aoi_l18.png")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--season", default="fall", choices=sorted(SEASONS))
    ap.add_argument("--out", default=None)
    ap.add_argument("--field", default="v1", help="ecology community field version (v1 built terrain-0011/0016)")
    ap.add_argument("--hls", action="store_true", help="terrain-0017: June HLS 30 m in the AOI (hls_fetch.py)")
    ap.add_argument("--topo", action="store_true", help="terrain-0022: the topographically corrected HLS composite (hls_topo.py)")
    ap.add_argument("--unmix", default=None, help="terrain-0033: lidar cover cells_filled.npz (data-pipeline-0015) for the open/thicket un-mix")
    a = ap.parse_args()
    global SRC, FIELD, HLS, UNMIX
    UNMIX = Path(a.unmix) if a.unmix else None
    FIELD = STW / f"derived/ecology/field/{a.field}/S18.pages"
    if a.hls:
        HLS = STW / "derived/terrain/albedo" / f"hls-{a.season}" / ("composite_topo.npz" if a.topo else "composite.npz")
    sub, vname, doys = SEASONS[a.season]
    SRC = STW / "derived/terrain/albedo" / sub
    out = Path(a.out or STW / "derived/terrain/albedo" / vname)
    out.mkdir(parents=True, exist_ok=True)
    t0 = time.time()
    metrics, figs = {}, {}
    gprem, gsnow, gfb = load_global()
    metrics["global_l11"] = {"land_cells": int((gprem[..., 3] > 0).sum()), "permanent_snow_cells": int(gsnow.sum()),
                             "fall_fallback_cells": gfb}
    reg = Region()
    metrics["region_fall_fallback_px"] = reg.fallback_px
    store = Store()

    def global_up(level, key):
        f, pi, pj = key
        ii, jj = np.meshgrid(pi * PAGE + np.arange(PAGE), pj * PAGE + np.arange(PAGE))
        return bilinear_grid(gprem[f], L_GSRC, level, ii, jj)

    def region_src(level, key):
        """MODIS 500 m (2019-2022) bilinear at level cell centres; global outside the tiles."""
        f, pi, pj = key
        ii, jj = np.meshgrid(pi * PAGE + np.arange(PAGE), pj * PAGE + np.arange(PAGE))
        lat, lon = cell_latlon(f, level, ii, jj)
        rgb, ok, inside = reg.sample(lat, lon, "train")
        g = global_up(level, key)
        rgb = np.clip(rgb, ALB_MIN, ALB_MAX)
        prem = np.concatenate([rgb, np.ones(ii.shape + (1,))], axis=-1)
        prem = np.where(ok[..., None], prem, 0.0)
        return np.where(inside[..., None], prem, g)

    # region level 14 sources first (the AOI forcing targets come from the same function)
    rkeys = region_pages(L_R)
    aoi_box, h14 = build_aoi(store, reg, metrics, figs)
    for L in range(L_A - 1, L_R, -1):
        keys = sorted({(f, pi // 2, pj // 2) for (f, pi, pj) in store.lv[L + 1]})
        means_up(store, L, keys, (lambda L: (lambda k: region_src(L, k)))(L))
    keys14 = sorted(set(rkeys) | {(f, pi // 2, pj // 2) for (f, pi, pj) in store.lv[L_R + 1]})
    means_up(store, L_R, keys14, lambda k: region_src(L_R, k))
    for L in range(L_R - 1, L_GSRC - 1, -1):
        keys = sorted({(f, pi // 2, pj // 2) for (f, pi, pj) in store.lv[L + 1]})
        means_up(store, L, keys, (lambda L: (lambda k: global_up(L, k)))(L))
    # global level 11 with the region pages in, then levels 10..6 for all faces
    g11 = gprem.copy()
    for (f, pi, pj), p in store.lv[L_GSRC].items():
        g11[f, pj * PAGE:(pj + 1) * PAGE, pi * PAGE:(pi + 1) * PAGE] = p
    cur = np.stack([area_mean2(g11[f], L_GSRC, 0, 0) for f in range(6)])  # level 10
    for L in range(L_G, 5, -1):
        np_ = (1 << L) // PAGE
        store.lv[L] = {(f, pi, pj): cur[f, pj * PAGE:(pj + 1) * PAGE, pi * PAGE:(pi + 1) * PAGE]
                       for f in range(6) for pj in range(np_) for pi in range(np_)}
        if L > 6:
            cur = np.stack([area_mean2(cur[f], L, 0, 0) for f in range(6)])
    files = write_pages(out, store)
    metrics["pyramid"] = pyramid_check(out, sorted(store.lv))
    print("pyramid:", metrics["pyramid"], flush=True)
    metrics["heldout_year_l14"] = eval_heldout_year(out, reg, aoi_box, h14)
    print("held-out year:", metrics["heldout_year_l14"], flush=True)
    metrics["overview_vs_full_l11"] = eval_overview_vs_full(gprem, reg)
    print("overview vs full:", metrics["overview_vs_full_l11"], flush=True)
    figures(out, store, figs)
    index = {
        "format": "stw-terrain-albedo/1", "page_cells": PAGE, "border": BORDER, "side": SIDE,
        "season": a.season, "window_doy": [doys[0] - 8, doys[-1] + 8], "centre_doy": sum(doys) / len(doys),
        "sample": "cell centre; u16 r, g, b, alpha (x 65535); rgb linear albedo at 630/550/445 nm (MODIS bands 1, 4, 3), not premultiplied; alpha = land coverage",
        "source": "MODIS MCD43A4 v6.1 NBAR (Planetary Computer modis-43A4-061), ecology-0005 community field, NLCD 2021"
                  + (", HLS v2.0 S30/L30 June 30 m (hls2-s30, hls2-l30)" if HLS else "")
                  + (", topographic C-correction per community (hls_topo.py, lidar v4)" if a.hls and a.topo else "")
                  + (", lidar cover un-mix (terrain-0033, data-pipeline-0015)" if UNMIX else ""), "field": a.field,
        "levels": files, "region_box": REGION_BOX, "metrics": metrics,
        "build_seconds": round(time.time() - t0, 1),
    }
    if HLS is not None and HLS.name == "composite_topo.npz":
        t = json.loads((HLS.parent / "topo.json").read_text())
        index["metrics"]["topographic_correction"] = {k: t.get(k, t.get(k + "_2023")) for k in ("method", "C", "heldout_abs_corr_red_weighted", "heldout_2023", "olympus_barren_red")}
    (out / "index.json").write_text(json.dumps(index, indent=1))
    print(f"done in {time.time() - t0:.0f} s -> {out}", flush=True)


if __name__ == "__main__":
    main()
