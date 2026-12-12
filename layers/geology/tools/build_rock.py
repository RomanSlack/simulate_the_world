"""geology-0001: the rock exposure field on terrain's cube-sphere page grid (runs on the pod).

Per level-18 cell (about 38 m) of the HLS June grid (terrain-0017, face 4, 1920 x 1920 cells):

  f      fraction of the cell that is bare rock (0 to 1)
  mask   for cells on lidar (levels 23, 21) with 0 < f < 1: which of the cell's 16 x 16
         sub-cells (2.4 m) are rock: the round(256 f) with the highest structure score q
  lith   lithology class of the cell centre (LITH below)

f = min(bare, cliff share):
  bare         1 - fractional vegetation cover from June NDVI, FVC = (NDVI - NDVI_bare) /
               (NDVI_veg - NDVI_bare) clamped to [0, 1] (Gutman and Ignatov 1998), the end
               members the 1st and 99th NDVI percentiles of the land cells in the box; times
               UNCONS on unconsolidated units, 0 where there is no unit
  cliff share  mean over the cell's finest height samples of smoothstep(Q_CLIFF - Q_RAMP,
               Q_CLIFF + Q_RAMP, q), q = slope + CONV_W x convexity (degrees; convexity the
               height over the mean of the four samples CURV_M away, as an angle): cliff bands
               and ribs, not the 25 to 38 deg slopes (lead review of gallery 1052)

Sources:
  NDVI   HLS v2.0 June median composite, $STW_DATA/derived/terrain/albedo/hls-june/composite.npz
         (terrain-0017, hls_fetch.py; NIR S30 B8A / L30 B05)
  slope  terrain height pages ($STW_TERRAIN_PAGES or derived/terrain/v4): level 23 (1.2 m, the
         lidar of terrain-0018) where present, else 21, 19, 18
  lith   USGS State Geologic Map Compilation, Utah (Horton et al. 2017, from Hintze et al. 2000,
         1:500,000), https://mrdata.usgs.gov/geology/state/shp/UT.zip into raw/geology/
  albedo terrain's June albedo level 18 (derived/terrain/albedo/v4-june, topographically
         corrected by terrain-0022) for the end members (see "end members" in main)

Output $STW_DATA/derived/geology/rock/v2/:
  R18.pages ... R12.pages  "STWRPG01", level, count, 64; directory of (face, pi, pj) u32; then per
                           page 64 x 64 x 4 u8 (f x 255, page-local mask index u16 (0xFFFF none),
                           lith | k code << 4 | rest class << 7; k is 1, code 3, since terrain corrects), rows j.
                           Coarser levels: area means of f, lith the mode, no masks.
  M18.masks                "STWRMK01", level, count; per page (face, pi, pj, n); then per page n
                           masks of 8 u32 (bit y * 16 + x = sub-cell (x, y) is rock)
  index.json               levels, masks, classes, end members, sources, metrics
  preview_l18.png          f over the box (diagnostic)

Usage (pod): /workspace/venv-pipe/bin/python -I build_rock.py [--box lat0,lat1,lon0,lon1]
"""
import argparse
import csv
import json
import os
import struct
import sys
import time
from pathlib import Path

import numpy as np
from scipy import ndimage

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "terrain/tools"))
from build_pages import cell_latlon  # noqa: E402

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
HLS = STW / "derived/terrain/albedo/hls-june"
PAGES = Path(os.environ.get("STW_TERRAIN_PAGES", STW / "derived/terrain/v4"))
ALBEDO = STW / "derived/terrain/albedo/v4-june"  # terrain-0022: topographically corrected
GEOL = STW / "raw/geology"
OUT = Path(os.environ.get("STW_GEOLOGY_ROCK", STW / "derived/geology/rock/v2"))  # same override as RockField::default_dir
PAGE = 64
L_FIELD = 18
L_COARSEST = 12
# rock score q = slope + CONV_W x convexity at CURV_M (degrees); cells' cliff share is the
# smoothstep of q over Q_CLIFF +- Q_RAMP (lead 2026-12-11: rock comes from the cliff bands, lidar
# slope over 45 to 50 deg and convex, not from the 25 to 38 deg slopes)
Q_CLIFF, Q_RAMP = 47.0, 5.0
CONV_W = 0.5
CURV_M = 2.4
K_MIN, K_MAX = 0.76, 1.96  # topographic correction factor range (4 bits, step 0.08, code 3 is k = 1 exactly)
UNCONS = 0.2
# conifer canopy end member (dense steep forest on bedrock) and the cliff share above which a
# bedrock cell's rest is conifers on rock (rest class 1)
CONIFER_NDVI, CONIFER_SLOPE, CLASS1_CLIFF = 0.75, 25.0, 0.2
# share of the shade member that lies on rock in class 1 cells (crown shadows fall on the rock
# gaps). Calibrated, not measured: 0.75 brings the Olympus west face (1,144 cells) from 0.42
# (shade split in proportion, a / (a + b)) to 0.51, the photo's hand count of about 0.5
# (vv014 cliff band: 59% rock on screen in the photo, 49% rendered at f 0.42).
CLASS1_SHADE_ROCK = 0.75
# cliff share over which the split ramps in from proportional (lower band) to CLASS1_SHADE_ROCK:
# west face cells with cliff share > 0.5 keep 0.56, those under 0.35 drop to 0.36 (0.46 before)
CLASS1_SPLIT_CLIFF = (0.3, 0.5)
# class 1 f outside the lidar near its edge: the local lidar bias, faded out over this many cells
CLASS1_EDGE_CELLS, CLASS1_EDGE_SIGMA = 3.0, 1.0  # edge pairs: step +0.158 (|df| 0.221) -> -0.044 (0.114; 0.106 between measured neighbours)
# Measured cover from lidar (ADR 0025 decision 7, data-pipeline-0011, forest1): per field cell,
# tree = share of 1 m columns whose highest multi-return point is above 3 m, bare = share at or
# below 0.5 m (map view, centre +-19 m). Measured = valid (coverage > 0.5) and not flag_epoch_mix
# (more than 10% of the cell's 5 m blocks with a ground offset over 1 m).
# lidar_canopy v2 (data-pipeline-0012): cells_filled.npz has every front rock cell, one source
# each (2013 = measured lidar; 1 = forest1's prior, a group mean by rock class, BpS, aspect and
# slope, held-out cell RMSE about 0.18 for tree). Tree cover comes from both; f (decision 7)
# only from measured cells, since the prior's bare is off by about 0.1 per tile.
LIDAR_COVER = STW / "derived/geology/lidar_canopy/v2"
# purest rock cells for the end member
LUM = np.array([0.2126, 0.7152, 0.0722])
# Rock chroma (r, g, b; scaled to luminance later) from USGS splib07b convolved to Sentinel-2
# B4, B3, B2 (Kokaly et al. 2017, doi:10.5066/F7RR1WDJ, ASCIIdata_splib07b_rsSentinel2.zip):
# weathered quartzite as half grey foliose lichen (Lichen_Xanthoparmelia-1: 0.228, 0.223,
# 0.188) and half iron-stained quartz (Goethite0.02+Quartz_GDS240: 0.654, 0.553, 0.380); for
# scale, pure quartz HS32.4B is b/r 0.96, Ottawa sand 0.82, 2% hematite 0.40.
LAB_CHROMA = {"quartzite-sandstone": [0.441, 0.388, 0.284]}
PURE_F, PURE_NDVI, PURE_COS = 0.5, 0.3, 0.7

# lithology classes (u8 ids); names are the contract (layers/geology/README.md)
LITH = ["none", "unconsolidated", "quartzite-sandstone", "carbonate", "shale-mudstone",
        "granitic", "volcanic", "metamorphic", "other"]
ROCKTYPE = {
    "quartzite": 2, "orthoquartzite": 2, "arenite": 2, "sandstone": 2, "conglomerate": 2,
    "medium-grained mixed clastic": 2, "coarse-grained mixed clastic": 2,
    "limestone": 3, "dolostone (dolomite)": 3, "carbonate": 3,
    "shale": 4, "mudstone": 4, "siltstone": 4, "fine-grained mixed clastic": 4,
    "granodiorite": 5, "quartz monzonite": 5, "granitoid": 5, "diorite": 5,
    "rhyolite": 6, "basalt": 6, "andesite": 6, "ash-flow tuff": 6, "dacite": 6,
    "volcanic rock (aphanitic)": 6,
    "metamorphic rock": 7, "schist": 7, "metasedimentary rock": 7,
    "alluvium": 1, "clay or mud": 1, "landslide": 1, "playa": 1, "glacial drift": 1,
    "eolian": 1, "mud flat": 1, "biogenic sediment": 1, "evaporite": 8, "water": 0,
}


# fallback on SGMC's GENERALIZE field (units missing from UT_units.csv)
GENERAL = {"Sedimentary, clastic": 2, "Sedimentary, carbonate": 3, "Igneous, intrusive": 5,
           "Igneous, volcanic": 6, "Metamorphic, undifferentiated": 7, "Metamorphic, sedimentary clastic": 7}


def log(*a):
    print(time.strftime("%H:%M:%S"), *a, flush=True)


# ---------------------------------------------------------------- terrain height pages

class HeightLevel:
    """One level of a terrain page set: directory in memory, pages read on demand."""

    def __init__(self, level):
        self.path = PAGES / f"L{level:02d}.pages"
        self.dir = {}
        if not self.path.exists():
            return
        with open(self.path, "rb") as fh:
            magic = fh.read(8)
            assert magic == b"STWTPG01", magic
            lvl, n, side = struct.unpack("<III", fh.read(12))
            self.side = side
            d = np.frombuffer(fh.read(28 * n), dtype=np.dtype([("f", "<u4"), ("pi", "<u4"), ("pj", "<u4"),
                                                                 ("lo", "<f4"), ("sc", "<f4"), ("mn", "<f4"), ("mx", "<f4")]))
            self.base = 20 + 28 * n
        for k, r in enumerate(d):
            self.dir[(int(r["f"]), int(r["pi"]), int(r["pj"]))] = (k, float(r["lo"]), float(r["sc"]))
        self.mm = np.memmap(self.path, dtype="<u2", mode="r", offset=self.base, shape=(n, side, side))

    def page(self, key):
        e = self.dir.get(key)
        if e is None:
            return None
        k, lo, sc = e
        return lo + sc * self.mm[k].astype(np.float64)


def cell_metres(level, face, i, j):
    """Metric spacing (east-west, north-south) between cell centres around (i, j)."""
    a = 6371008.8
    la0, lo0 = cell_latlon(face, level, i, j)
    la1, lo1 = cell_latlon(face, level, i + 1, j)
    la2, lo2 = cell_latlon(face, level, i, j + 1)
    def dist(la, lo, lb, lob):
        x = np.radians(lob - lo) * np.cos(np.radians(0.5 * (la + lb)))
        y = np.radians(lb - la)
        return a * np.hypot(x, y)
    return float(dist(la0, lo0, la1, lo1)), float(dist(la0, lo0, la2, lo2))


HEIGHT_LEVELS = {}


def smoothstep(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0.0, 1.0)
    return t * t * (3 - 2 * t)


def slope_stats(face, ci0, cj0, ni, nj, avail):
    """Per level-18 cell of the box, from its finest terrain samples: the rock score
    q = slope + CONV_W x convexity (degrees; convexity = atan((h - mean of the 4 samples at
    +-CURV_M) / CURV_M), positive on ribs and cliff tops), the cliff share (smoothstep of q
    over Q_CLIFF +- Q_RAMP), the rock fraction f = min(avail, cliff share), the threshold t
    with share(q > t) = f, the spread of q, mean slope and gradient, and the source level.
    Convexity only where the samples resolve CURV_M (level 23 and 21); coarser levels slope only."""
    out = {k: np.zeros((nj, ni)) for k in ("f", "t", "sq", "mu", "cliff", "gxm", "gym")}
    lidar_pages = []
    seen = np.zeros((nj, ni), bool)
    src = np.zeros((nj, ni), np.uint8)
    for L in (23, 21, 19, 18):
        lev = HEIGHT_LEVELS.setdefault(L, HeightLevel(L))
        if not lev.dir:
            continue
        r = 1 << (L - L_FIELD)  # samples per field cell along an axis
        cells = PAGE // r      # field cells per height page along an axis
        pi0, pj0 = (ci0 * r) // PAGE, (cj0 * r) // PAGE
        pi1, pj1 = ((ci0 + ni) * r - 1) // PAGE, ((cj0 + nj) * r - 1) // PAGE
        done = 0
        for pj in range(pj0, pj1 + 1):
            for pi in range(pi0, pi1 + 1):
                h = lev.page((face, pi, pj))
                if h is None:
                    continue
                # field cells this page covers (box-relative)
                fi0, fj0 = pi * cells - ci0, pj * cells - cj0
                sl = (slice(max(fj0, 0), min(fj0 + cells, nj)), slice(max(fi0, 0), min(fi0 + cells, ni)))
                if sl[0].start >= sl[0].stop or sl[1].start >= sl[1].stop:
                    continue
                if seen[sl].all():
                    continue
                dx, dy = cell_metres(L, face, pi * PAGE + 32, pj * PAGE + 32)
                b = (h.shape[0] - PAGE) // 2
                gx = (h[b:b + PAGE, b + 1:b + PAGE + 1] - h[b:b + PAGE, b - 1:b + PAGE - 1]) / (2 * dx)
                gy = (h[b + 1:b + PAGE + 1, b:b + PAGE] - h[b - 1:b + PAGE - 1, b:b + PAGE]) / (2 * dy)
                s = np.degrees(np.arctan(np.hypot(gx, gy)))  # [j][i]
                q = s.copy()
                st = int(round(CURV_M / dx))
                if 1 <= st <= b:
                    c = h[b:b + PAGE, b:b + PAGE]
                    nb = 0.25 * (h[b:b + PAGE, b + st:b + PAGE + st] + h[b:b + PAGE, b - st:b + PAGE - st]
                                 + h[b + st:b + PAGE + st, b:b + PAGE] + h[b - st:b + PAGE - st, b:b + PAGE])
                    q = s + CONV_W * np.degrees(np.arctan((c - nb) / (st * dx)))
                def blocks(a):
                    return a.reshape(cells, r, cells, r).transpose(0, 2, 1, 3).reshape(cells, cells, r * r)
                jj = np.arange(cells) + fj0
                ii = np.arange(cells) + fi0
                mj = (jj >= 0) & (jj < nj)
                mi = (ii >= 0) & (ii < ni)
                tj, ti = np.meshgrid(jj[mj], ii[mi], indexing="ij")
                e = ~seen[tj, ti]
                tj, ti = tj[e], ti[e]
                qb = blocks(q)[mj][:, mi][e]
                cliff = smoothstep(Q_CLIFF - Q_RAMP, Q_CLIFF + Q_RAMP, qb).mean(-1)
                f = np.minimum(avail[tj, ti], cliff)
                qs = np.sort(qb, -1)
                n = qs.shape[-1]
                # t: share(q > t) = f, between the order statistics (t above the max where f = 0)
                pos = np.clip((1.0 - f) * n - 0.5, 0, n - 1)
                lo = np.floor(pos).astype(int)
                hi = np.minimum(lo + 1, n - 1)
                fr = pos - lo
                t = (1 - fr) * np.take_along_axis(qs, lo[:, None], -1)[:, 0] + fr * np.take_along_axis(qs, hi[:, None], -1)[:, 0]
                t = np.where(f <= 0.0, qs[:, -1] + 1.0, t)
                if r >= 8:
                    lidar_pages.append((L, pi, pj))
                out["f"][tj, ti] = f
                out["t"][tj, ti] = t
                out["sq"][tj, ti] = qb.std(-1)
                out["cliff"][tj, ti] = cliff
                out["mu"][tj, ti] = blocks(s)[mj][:, mi][e].mean(-1)
                out["gxm"][tj, ti] = blocks(gx)[mj][:, mi][e].mean(-1)
                out["gym"][tj, ti] = blocks(gy)[mj][:, mi][e].mean(-1)
                src[tj, ti] = L
                seen[tj, ti] = True
                done += 1
        log(f"slope: level {L}: {done} pages, cells still empty {int((~seen).sum())}")
    out["src"] = src
    out["lidar_pages"] = lidar_pages
    return out


def sub_q16(q, r, cells):
    """Rock score of a height page's samples at 16 x 16 per field cell: [cj][ci][y][x]."""
    qc = q.reshape(cells, r, cells, r).transpose(0, 2, 1, 3)
    if r == 32:
        return qc.reshape(cells, cells, 16, 2, 16, 2).mean((3, 5))
    if r == 16:
        return qc
    return qc.repeat(16 // r, 2).repeat(16 // r, 3)


def page_q(h, dx, dy):
    """Slope + CONV_W x convexity (deg) of a height page's 64 x 64 samples."""
    b = (h.shape[0] - PAGE) // 2
    gx = (h[b:b + PAGE, b + 1:b + PAGE + 1] - h[b:b + PAGE, b - 1:b + PAGE - 1]) / (2 * dx)
    gy = (h[b + 1:b + PAGE + 1, b:b + PAGE] - h[b - 1:b + PAGE - 1, b:b + PAGE]) / (2 * dy)
    s = np.degrees(np.arctan(np.hypot(gx, gy)))
    st = int(round(CURV_M / dx))
    if 1 <= st <= b:
        c = h[b:b + PAGE, b:b + PAGE]
        nb = 0.25 * (h[b:b + PAGE, b + st:b + PAGE + st] + h[b:b + PAGE, b - st:b + PAGE - st]
                     + h[b + st:b + PAGE + st, b:b + PAGE] + h[b - st:b + PAGE - st, b:b + PAGE])
        return s + CONV_W * np.degrees(np.arctan((c - nb) / (st * dx)))
    return s


# geology-0006 (--subcell): {(cj, ci): 16 x 16 score} from subcell_score.py (fitted P(bare), or the 2013
# lidar's measured bare share), used before the height pages' q for the cells it covers
SUBCELL = None


def lidar_page_cells(face, ci0, cj0, ni, nj, lidar_pages):
    """Per lidar height page (finest first): its 16 x 16 q per field cell and the box cells
    (cj, ci) it covers that no finer page covered. With --subcell, the scored cells come first."""
    seen = np.zeros((nj, ni), bool)
    if SUBCELL is not None:
        for (cj, ci) in sorted(SUBCELL):
            seen[cj, ci] = True
            yield cj, ci, SUBCELL[(cj, ci)]
    for (L, pi, pj) in sorted(set(lidar_pages), reverse=True):
        h = HEIGHT_LEVELS[L].page((face, pi, pj))
        r = 1 << (L - L_FIELD)
        cells = PAGE // r
        dx, dy = cell_metres(L, face, pi * PAGE + 32, pj * PAGE + 32)
        q16 = sub_q16(page_q(h, dx, dy), r, cells)
        fi0, fj0 = pi * cells - ci0, pj * cells - cj0
        jj, ii = np.arange(cells) + fj0, np.arange(cells) + fi0
        for a, cj in enumerate(jj):
            if not 0 <= cj < nj:
                continue
            for bcol, ci in enumerate(ii):
                if 0 <= ci < ni and not seen[cj, ci]:
                    seen[cj, ci] = True
                    yield cj, ci, q16[a, bcol]


def cell_t16(face, ci0, cj0, ni, nj, f, lidar_pages):
    """Each lidar cell's own threshold on its 16 x 16 q: between the n-th and (n+1)-th highest,
    n = round(256 f) (above the max where n = 0, below the min where n = 256). NaN elsewhere."""
    t16 = np.full((nj, ni), np.nan)
    for cj, ci, q in lidar_page_cells(face, ci0, cj0, ni, nj, lidar_pages):
        qs = -np.sort(-q.reshape(256))
        n = int(np.rint(f[cj, ci] * 256))
        t16[cj, ci] = qs[0] + 1.0 if n <= 0 else (qs[-1] - 1.0 if n >= 256 else 0.5 * (qs[n - 1] + qs[n]))
    return t16


def continuous_masks(face, ci0, cj0, ni, nj, t16, lidar_pages):
    """Rock masks that continue across cells: sub-cell (x, y) is rock where its q exceeds the
    cell thresholds t16 interpolated bilinearly between cell centres (a cell without lidar
    uses its neighbour's). The cell's f becomes the mask's mean, so the mask is the fraction
    (rule 4) and edges follow q contours through cell borders instead of stopping on them.
    Returns (tj, ti, words) of cells with 0 < n < 256, and n per cell (-1 without a mask)."""
    t = t16.copy()
    for _ in range(2):  # fill cells without lidar from neighbours (edges of the lidar)
        nan = np.isnan(t)
        if not nan.any():
            break
        pad = np.pad(t, 1, mode="edge")
        nb = np.stack([pad[:-2, 1:-1], pad[2:, 1:-1], pad[1:-1, :-2], pad[1:-1, 2:]])
        t = np.where(nan, np.nanmean(np.where(np.isnan(nb), np.nan, nb), 0), t)
    tp = np.pad(np.nan_to_num(t, nan=90.0), 1, mode="edge")
    nmap = np.full((nj, ni), -1, np.int64)
    out_tj, out_ti, out_w = [], [], []
    u = (np.arange(16) + 0.5) / 16 - 0.5  # sub-cell centre relative to the cell centre
    w0, wc, w1 = np.where(u < 0, -u, 0.0), 1 - np.abs(u), np.where(u > 0, u, 0.0)
    for cj, ci, q in lidar_page_cells(face, ci0, cj0, ni, nj, lidar_pages):
        win = tp[cj:cj + 3, ci:ci + 3]  # tp is padded by one cell
        tv = w0[:, None] * win[0] + wc[:, None] * win[1] + w1[:, None] * win[2]  # [y][3]
        tt = tv[:, 0:1] * w0[None, :] + tv[:, 1:2] * wc[None, :] + tv[:, 2:3] * w1[None, :]
        if True:
            # geology-0006 (rule 4): the interpolated threshold moved each cell's count off
            # n = round(256 f) (field mean +4% in v20, more with the sub-cell score, whose
            # thresholds jump more between neighbours); a per-cell constant keeps the cell's own
            # count exactly and most of the continuity across cell borders
            n_t = int((q > t16[cj, ci]).sum()) if np.isfinite(t16[cj, ci]) else -1
            if 0 < n_t < 256:
                ms = -np.sort(-(q - tt).reshape(256))
                tt = tt + 0.5 * (ms[n_t - 1] + ms[n_t])
            elif n_t == 0 or n_t == 256:  # no rock / all rock: neighbours' thresholds do not leak in
                tt = np.full_like(tt, np.inf if n_t == 0 else -np.inf)
        bits = (q > tt).reshape(256)
        n = int(bits.sum())
        nmap[cj, ci] = n
        if 0 < n < 256:
            out_tj.append(cj); out_ti.append(ci)
            out_w.append(encode_margin((q - tt).reshape(256)))
    w = np.array(out_w, np.uint32).reshape(-1, 32)
    d = edge_offsets(w)
    log(f"edge offsets: p5/p50/p95 {np.percentile(d, [5, 50, 95]).round(2)} deg")
    w = np.concatenate([w, d.view(np.uint32)[:, None]], 1)
    return np.array(out_tj, int), np.array(out_ti, int), w, nmap


# Rock margins: q - threshold per sub-cell, 4 bits, u = 8 + floor(m / MARGIN_STEP) for m > 0
# (8..15) and 7 - floor(-m / MARGIN_STEP) otherwise (0..7), so u >= 8 is exactly rock and the
# decoded margin is (u - 7.5) MARGIN_STEP. Nibble i = y * 16 + x is bits 4 (i & 7) of word i >> 3.
# Word 32 is the cell's edge offset (f32 degrees, see edge_offsets).
MARGIN_STEP, MASK_WORDS = 2.0, 33


def encode_margin(m):
    u = np.where(m > 0, np.minimum(8 + np.floor(m / MARGIN_STEP), 15), np.maximum(7 - np.floor(-m / MARGIN_STEP), 0)).astype(np.uint64)
    return (u.reshape(32, 8) << (4 * np.arange(8, dtype=np.uint64))).sum(-1).astype(np.uint32)


def decode_margins(w):
    """[mask][32 words] -> decoded margins [mask][y][x] (degrees), as rock.slang's margin()."""
    u = (w[:, :32, None] >> (4 * np.arange(8, dtype=np.uint32))) & 15
    return (u.reshape(-1, 16, 16).astype(np.float32) - 7.5) * MARGIN_STEP


EDGE_NOISE_AMP = 5.0  # rock.slang NOISE_AMP


def lattice_noise(x, y, table):
    """Smoothed value noise on a unit lattice with the statistics of rock.slang's value_noise."""
    gx, gy = np.floor(x).astype(np.int64), np.floor(y).astype(np.int64)
    tx, ty = x - gx, y - gy
    tx, ty = tx * tx * (3 - 2 * tx), ty * ty * (3 - 2 * ty)
    def v(i, j):
        return table[(i * 73856093 ^ j * 19349663) % len(table)]
    return (v(gx, gy) * (1 - tx) + v(gx + 1, gy) * tx) * (1 - ty) + (v(gx, gy + 1) * (1 - tx) + v(gx + 1, gy + 1) * tx) * ty


def edge_offsets(w, chunk=1000, sps=4):
    """Per mask the offset d (degrees) for which the zero contour of the bilinear margin + d +
    edge noise (rock.slang's mask_contour) covers n / 256 of the cell in expectation: the
    contour of an isolated rock sub-cell is a diamond of half its area, and the noise grows
    sparse peaks, so without d sparse cells lose or gain much of their rock at close range
    (rule 4). Bisection on sps x sps samples per sub-cell, the noise drawn with the shader's
    statistics (octaves at 2 and 4 per sub-cell) at a seeded random offset per cell."""
    rng = np.random.default_rng(18)
    table = rng.uniform(-1, 1, 1 << 16)
    s = (np.arange(16 * sps) + 0.5) / sps
    u = np.clip(s - 0.5, 0, 15)
    i0 = np.floor(u).astype(int); i1 = np.minimum(i0 + 1, 15); t = (u - i0).astype(np.float32)
    out = np.zeros(len(w), np.float32)
    for a in range(0, len(w), chunk):
        m = decode_margins(w[a:a + chunk])
        target = (m > 0).mean((1, 2))
        rows = m[:, i0] * (1 - t)[None, :, None] + m[:, i1] * t[None, :, None]
        v = rows[:, :, i0] * (1 - t)[None, None, :] + rows[:, :, i1] * t[None, None, :]
        off = rng.uniform(0, 1e4, (len(m), 2, 1, 1))
        X, Y = s[None, None, :], s[None, :, None]
        v = v + EDGE_NOISE_AMP * (0.67 * lattice_noise(X * 2 + off[:, 0], Y * 2 + off[:, 1], table)
                                  + 0.33 * lattice_noise(X * 4 + off[:, 1], Y * 4 + off[:, 0], table)).astype(np.float32)
        lo = np.full(len(m), -20.0, np.float32); hi = np.full(len(m), 20.0, np.float32)
        for _ in range(14):
            mid = 0.5 * (lo + hi)
            cov = (v + mid[:, None, None] > 0).mean((1, 2))
            lo = np.where(cov < target, mid, lo); hi = np.where(cov < target, hi, mid)
        out[a:a + chunk] = 0.5 * (lo + hi)
    return out


# ---------------------------------------------------------------- geology

def lith_grid(lat, lon):
    """Lithology class at each (lat, lon) from the SGMC Utah polygons (rasterised at 1 arc s)."""
    import shapefile
    from rasterio import features
    from rasterio.transform import from_origin
    units = {}
    for r in csv.DictReader(open(GEOL / "UT_units.csv")):
        units[r["unit_link"].strip()] = (r["rocktype1"].strip(), r["rocktype2"].strip())
    step = 1.0 / 3600.0
    w, e, s, n = lon.min() - 0.01, lon.max() + 0.01, lat.min() - 0.01, lat.max() + 0.01
    W, H = int(np.ceil((e - w) / step)), int(np.ceil((n - s) / step))
    tr = from_origin(w, n, step, step)
    shp = shapefile.Reader(str(GEOL / "UT_geol_poly"))
    shapes = []
    unknown = {}
    for sr in shp.iterShapeRecords():
        b = sr.shape.bbox
        if b[2] < w or b[0] > e or b[3] < s or b[1] > n:
            continue
        rec = sr.record.as_dict()
        gen = rec["GENERALIZE"]
        rt1, rt2 = units.get(rec["UNIT_LINK"].strip(), ("", ""))
        if gen.startswith("Unconsolidated"):
            c = 1
        elif gen.startswith("Water"):
            c = 0
        else:
            c = ROCKTYPE.get(rt1, ROCKTYPE.get(rt2, GENERAL.get(gen, 8)))
            if c == 8:
                unknown[rt1] = unknown.get(rt1, 0) + 1
        shapes.append((sr.shape.__geo_interface__, c))
    if unknown:
        log("lith: rock types mapped to other:", unknown)
    ras = features.rasterize(shapes, out_shape=(H, W), transform=tr, fill=0, dtype="uint8")
    r = np.clip(((n - lat) / step).astype(np.int64), 0, H - 1)
    c = np.clip(((lon - w) / step).astype(np.int64), 0, W - 1)
    return ras[r, c]


# ---------------------------------------------------------------- albedo (end members)

def albedo_l18(face, ci0, cj0, ni, nj):
    """Terrain's June albedo (linear rgb) and land alpha at the box's level-18 cells."""
    path = ALBEDO / "A18.pages"
    out = np.full((nj, ni, 4), np.nan)
    with open(path, "rb") as fh:
        assert fh.read(8) == b"STWAPG01"
        lvl, n, side = struct.unpack("<III", fh.read(12))
        keys = np.frombuffer(fh.read(12 * n), "<u4").reshape(n, 3)
        base = 20 + 12 * n
    mm = np.memmap(path, dtype="<u2", mode="r", offset=base, shape=(n, side, side, 4))
    b = (side - PAGE) // 2
    for k, (f, pi, pj) in enumerate(keys):
        if f != face:
            continue
        fi0, fj0 = int(pi) * PAGE - ci0, int(pj) * PAGE - cj0
        if fi0 + PAGE <= 0 or fj0 + PAGE <= 0 or fi0 >= ni or fj0 >= nj:
            continue
        v = mm[k, b:b + PAGE, b:b + PAGE].astype(np.float64) / 65535.0
        sj = slice(max(fj0, 0), min(fj0 + PAGE, nj))
        si = slice(max(fi0, 0), min(fi0 + PAGE, ni))
        out[sj, si] = v[sj.start - fj0:sj.stop - fj0, si.start - fi0:si.stop - fi0]
    return out


# ---------------------------------------------------------------- pages

def lidar_cover(nj, ni):
    """Lidar tree and bare shares on the field grid (NaN where not measured). With v2's
    cells_filled.npz, tree also on the prior-filled cells (bare stays NaN there)."""
    tree = np.full((nj, ni), np.nan)
    bare = np.full((nj, ni), np.nan)
    filled = LIDAR_COVER / "cells_filled.npz"
    if filled.exists():
        z = np.load(filled)
        j, i, src = z["j"].astype(int), z["i"].astype(int), z["source"]
        tree[j, i] = np.clip(z["tree"], 0.0, 1.0)
        m = src == 2013
        bare[j[m], i[m]] = np.clip(z["bare"][m], 0.0, 1.0)
        log(f"lidar cover: {filled}: {len(src)} cells, {int(m.sum())} measured, {int((src == 1).sum())} prior (tree only)")
        return tree, bare
    path = LIDAR_COVER / "cells.npz"
    if not path.exists():
        log(f"lidar cover: {path} missing, none measured")
        return tree, bare
    z = np.load(path)
    ok = z["valid"] & ~z["flag_epoch_mix"] & np.isfinite(z["tree"]) & np.isfinite(z["bare"])
    j, i = z["j"][ok].astype(int), z["i"][ok].astype(int)
    tree[j, i] = np.clip(z["tree"][ok], 0.0, 1.0)
    bare[j, i] = np.clip(z["bare"][ok], 0.0, 1.0)
    log(f"lidar cover: {len(ok)} cells, {int(ok.sum())} measured (not valid {int((~z['valid']).sum())}, epoch mix {int(z['flag_epoch_mix'].sum())})")
    return tree, bare


def cover_code(tree):
    """u8 per cell: 0 not measured, 1 + round(254 tree) measured."""
    return np.where(np.isfinite(tree), 1 + np.rint(254.0 * np.nan_to_num(tree)), 0).astype(np.uint8)


def cover_down(c8):
    """Parent cover: the area mean of four measured children, else not measured (the fallback
    switches on whole parent cells, ADR 0025 decision 7)."""
    st = np.stack([c8[0::2, 0::2], c8[1::2, 0::2], c8[0::2, 1::2], c8[1::2, 1::2]], -1).astype(np.float64)
    meas = (st > 0).all(-1)
    return np.where(meas, 1 + np.rint(254.0 * ((st - 1.0) / 254.0).mean(-1)), 0).astype(np.uint8)


def write_cover(pages):
    """C.cover: "STWRCV01", page count; per page (level, face, pi, pj); then per page 64 x 64
    u8 cover codes in row order (cover_code). Only pages with a measured cell."""
    keys = sorted(pages)
    name = "C.cover"
    with open(OUT / name, "wb") as fh:
        fh.write(b"STWRCV01" + struct.pack("<I", len(keys)))
        fh.write(b"".join(struct.pack("<IIII", *k) for k in keys))
        for k in keys:
            fh.write(np.ascontiguousarray(pages[k], np.uint8).tobytes())
    return {"file": name, "pages": len(keys), "bytes": 12 + 16 * len(keys) + PAGE * PAGE * len(keys),
            "levels": sorted({k[0] for k in keys})}


def cover_pages(level, face, ci, cj, c8, pages):
    """Adds the pages of c8 ([nj][ni], cell (0, 0) at (ci, cj), page aligned) with a measured cell."""
    nj, ni = c8.shape
    for pj in range(nj // PAGE):
        for pi in range(ni // PAGE):
            p = c8[pj * PAGE:(pj + 1) * PAGE, pi * PAGE:(pi + 1) * PAGE]
            if p.any():
                pages[(level, face, ci // PAGE + pi, cj // PAGE + pj)] = p.copy()


def write_level(level, face, ci, cj, data):
    """data: [nj][ni][4] u8 at `level` whose cell (0, 0) is (ci, cj) (page aligned)."""
    nj, ni = data.shape[:2]
    keys, payload = [], bytearray()
    for pj in range(nj // PAGE):
        for pi in range(ni // PAGE):
            p = data[pj * PAGE:(pj + 1) * PAGE, pi * PAGE:(pi + 1) * PAGE]
            if not p[..., 0].any() and not p[..., 3].any():
                continue
            keys.append((face, ci // PAGE + pi, cj // PAGE + pj))
            payload += np.ascontiguousarray(p).tobytes()
    name = f"R{level:02d}.pages"
    with open(OUT / name, "wb") as fh:
        fh.write(b"STWRPG01" + struct.pack("<III", level, len(keys), PAGE))
        fh.write(b"".join(struct.pack("<III", *k) for k in keys))
        fh.write(payload)
    return {"level": level, "file": name, "pages": len(keys), "bytes": 20 + 12 * len(keys) + len(payload)}


def write_masks(level, page_masks):
    """M18.masks: "STWRMK02", level, page count, words per mask, margin step (f32); per page
    (face, pi, pj, count); then per page its masks, MASK_WORDS u32 each (32 words of 4-bit
    margins of sub-cell y*16+x, see encode_margin, then the edge offset as f32)."""
    keys = sorted(page_masks)
    name = f"M{level:02d}.masks"
    with open(OUT / name, "wb") as fh:
        fh.write(b"STWRMK02" + struct.pack("<IIIf", level, len(keys), MASK_WORDS, MARGIN_STEP))
        fh.write(b"".join(struct.pack("<IIII", *k, len(page_masks[k])) for k in keys))
        for k in keys:
            fh.write(np.ascontiguousarray(np.array(page_masks[k], np.uint32)).tobytes())
    n = sum(len(v) for v in page_masks.values())
    return {"level": level, "file": name, "pages": len(keys), "masks": n, "words_per_mask": MASK_WORDS, "margin_step_deg": MARGIN_STEP,
            "bytes": 24 + 16 * len(keys) + 4 * MASK_WORDS * n}


def downsample(f, mu, sd, lith):
    """Area means over 2 x 2 (cells of one level are equal-area enough within a page box: the
    quadratic projection's sibling area ratio is within 0.1% here); sigma pooled; lith mode."""
    def m(a):
        return 0.25 * (a[0::2, 0::2] + a[1::2, 0::2] + a[0::2, 1::2] + a[1::2, 1::2])
    mu2 = m(mu)
    var = m(sd * sd + mu * mu) - mu2 * mu2
    st = np.stack([lith[0::2, 0::2], lith[1::2, 0::2], lith[0::2, 1::2], lith[1::2, 1::2]], -1)
    # mode, ties to the lower id: count per class
    cnt = np.stack([(st == c).sum(-1) for c in range(len(LITH))], -1)
    return m(f), mu2, np.sqrt(np.maximum(var, 0.0)), cnt.argmax(-1).astype(np.uint8)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--preview", default="")
    ap.add_argument("--subcell", default="", help="geology-0006: model.npz of subcell_fit.py; masks ranked by the calibrated score")
    ap.add_argument("--subcell-fitted-only", action="store_true", help="ignore the measured 2013 labels (validation)")
    ap.add_argument("--subcell-rank", default="p", choices=["p", "q"], help="q: rock1's slope + convexity score from the 1 m DTM (control)")
    ap.add_argument("--rock-share", default="", help="geology-0010: naip_rock.py cells output; f = min(avail, NAIP rock share) off measured class 1 cells")
    ap.add_argument("--subcell-box", default="40.48,40.74,-111.86,-111.66", help="lat0,lat1,lon0,lon1 of the scored cells")
    a = ap.parse_args()
    OUT.mkdir(parents=True, exist_ok=True)
    g = json.loads((HLS / "grid.json").read_text())
    face, ci0, cj0, ni, nj = g["face"], g["ci0"], g["cj0"], g["ni"], g["nj"]
    assert g["level"] == L_FIELD and ci0 % PAGE == 0 and cj0 % PAGE == 0 and ni % PAGE == 0 and nj % PAGE == 0
    jj, ii = np.meshgrid(np.arange(nj) + cj0, np.arange(ni) + ci0, indexing="ij")
    lat, lon = cell_latlon(face, L_FIELD, ii, jj)

    log("NDVI")
    z = np.load(HLS / "composite.npz")
    bgrn = z["train_bgrn"].astype(np.float64)  # [4][j][i]? check orientation below
    nobs = z["train_nobs"]
    red, nir = bgrn[2], bgrn[3]
    ok = (nobs > 0) & (red + nir > 0)
    ndvi = np.where(ok, (nir - red) / np.maximum(nir + red, 1.0), np.nan)
    land_ndvi = ndvi[np.isfinite(ndvi) & (ndvi > 0.0)]  # water and playa below 0
    n_bare, n_veg = np.percentile(land_ndvi, 1), np.percentile(land_ndvi, 99)
    fvc = np.clip((ndvi - n_bare) / (n_veg - n_bare), 0.0, 1.0)
    bare = np.where(ok, 1.0 - fvc, 0.0)
    log(f"NDVI end members bare {n_bare:.3f} veg {n_veg:.3f}")

    log("lithology")
    lith = lith_grid(lat, lon)
    bedrock = (lith >= 2)
    avail = np.where(lith == 0, 0.0, bare * np.where(bedrock, 1.0, UNCONS))
    log("slope")
    st = slope_stats(face, ci0, cj0, ni, nj, avail)
    f, t_q, sq, mu, src, gxm, gym = st["f"], st["t"], st["sq"], st["mu"], st["src"], st["gxm"], st["gym"]
    if a.subcell:
        global SUBCELL
        import subcell_score
        b = [float(v) for v in a.subcell_box.split(",")]
        inbox = (lat > b[0]) & (lat < b[1]) & (lon > b[2]) & (lon < b[3])
        # every cell of the box, so thresholds interpolated between neighbours share one unit (the
        # score's, not q's degrees); cells with f = 0 or 1 keep exactly no or all rock
        cand = np.argwhere(inbox)
        log(f"subcell: {len(cand)} candidate cells (all cells) in {b}")
        SUBCELL, cliff1 = subcell_score.score_cells(face, ci0, cj0, cand, a.subcell, not a.subcell_fitted_only,
                                            workers=int(os.environ.get("STW_WORKERS", "16")), log=log, rank=a.subcell_rank)
        # Cells without terrain lidar pages (src < 21, e.g. Lone Peak) had their cliff share from
        # 10 to 30 m slopes, where q rarely reaches the cliff band, so f was about 0 on bare granite.
        # The 1 m DTM gives the same definition as the lidar pages do elsewhere.
        n_up = 0
        for (cj, ci), c in cliff1.items():
            if src[cj, ci] < 21:
                st["cliff"][cj, ci] = c
                f[cj, ci] = min(avail[cj, ci], c)
                n_up += 1
        log(f"subcell: cliff share from the 1 m DTM on {n_up} cells without lidar pages")

    alb = albedo_l18(face, ci0, cj0, ni, nj)
    # Topographic correction. The albedo pages are surface reflectance as the satellites saw
    # it (about 10:45 local solar time, day 173: sun elevation 63 deg, azimuth 118 deg at
    # 40.6 N), not corrected for the slope's illumination, so faces turned from the morning
    # sun read dark: quartzite cells with f > 0.5 rise from red 0.11 at cos i 0.3 to 0.5 to
    # 0.18 at cos i > 0.85. C-correction (Teillet et al. 1982): k = (cos i_flat + C) /
    # (cos i + C), C = a / b of the fit albedo = a + b cos i over bedrock cells with f > 0.3.
    la, lo = cell_latlon(face, L_FIELD, ci0 + ni // 2, cj0 + nj // 2)
    la1, lo1 = cell_latlon(face, L_FIELD, ci0 + ni // 2 + 1, cj0 + nj // 2)
    la2, lo2 = cell_latlon(face, L_FIELD, ci0 + ni // 2, cj0 + nj // 2 + 1)
    ei = np.array([(lo1 - lo) * np.cos(np.radians(la)), la1 - la]); ei /= np.linalg.norm(ei)
    ej = np.array([(lo2 - lo) * np.cos(np.radians(la)), la2 - la]); ej /= np.linalg.norm(ej)
    ge = gxm * ei[0] + gym * ej[0]  # dh/d(east), dh/d(north)
    gn = gxm * ei[1] + gym * ej[1]
    nrm = np.stack([-ge, -gn, np.ones_like(ge)], -1)
    nrm /= np.linalg.norm(nrm, axis=-1, keepdims=True)
    el, az = np.radians(63.0), np.radians(118.0)
    sun = np.array([np.cos(el) * np.sin(az), np.cos(el) * np.cos(az), np.sin(el)])
    cos_i = nrm @ sun
    log(f"grid axes in (east, north): i {ei.round(3)}, j {ej.round(3)}")
    fit = (lith >= 2) & (f > 0.3) & np.isfinite(alb[..., 0]) & (alb[..., 3] > 0.99)
    bb, aa = np.polyfit(cos_i[fit], alb[..., 0][fit], 1)
    C = float(aa / bb)
    k_topo = np.clip((np.sin(el) + C) / (np.maximum(cos_i, 0.05) + C), K_MIN, K_MAX)
    # ADR 0025 decision 6: terrain-0022's v4-june albedo is topographically corrected (per
    # community and band, SCS+C), so k is 1 everywhere (code 3); the fit above is diagnostic
    # (it should find little cos i dependence left)
    k_topo = np.ones_like(k_topo)
    kq = np.rint((k_topo - K_MIN) / (K_MAX - K_MIN) * 15)
    k_topo = K_MIN + kq * (K_MAX - K_MIN) / 15  # as stored
    log(f"topographic C {C:.3f} (red = {aa:.3f} + {bb:.3f} cos i); k p5/p50/p95 {np.percentile(k_topo[lith >= 2], [5, 50, 95]).round(2)}")
    alb_raw = alb

    log("end members")
    # The measured cell albedo is rho = f A_r / k + (1 - f) A_rest (k corrects the rock part
    # only: canopies are not Lambertian, terrain-0022 corrects them per community). A_r: the
    # median k-corrected albedo of the purest rock cells of the unit (f >= PURE_F, NDVI <
    # PURE_NDVI, sunlit cos i > PURE_COS); A_rest: least squares of rho - f A_r / k = (1 - f) A_rest.
    ends = {}
    for c, name in enumerate(LITH):
        m = (lith == c) & np.isfinite(alb[..., 0]) & (alb[..., 3] > 0.99) & (c >= 2)
        pure = m & (f >= PURE_F) & (ndvi < PURE_NDVI) & (cos_i > PURE_COS)
        if m.sum() < 200 or pure.sum() < 20:
            continue
        ac = alb[pure][:, :3] * k_topo[pure][:, None]
        ar_sat = np.median(ac, 0)
        ar = ar_sat
        if name in LAB_CHROMA:
            # Low NDVI is not only rock: June's cured cheatgrass and soil read NDVI 0.15 to 0.25
            # and tan (b/r about 0.5), so even the purest 30 m cliff cells are tan mixtures. The
            # rock's chroma comes from lab spectra instead and its brightness from the
            # brightest pure cells (95th percentile luminance), the least mixed.
            y = ac @ LUM
            ch = np.array(LAB_CHROMA[name])
            ar = ch * np.percentile(y, 95) / (ch @ LUM)
        x = 1.0 - f[m]
        rest = [float(np.dot(x, alb[..., k][m] - f[m] * ar[k] / k_topo[m]) / np.dot(x, x)) for k in range(3)]
        ends[name] = {"rgb": [round(float(v), 4) for v in ar], "rest_rgb": [round(v, 4) for v in rest],
                      "b_over_r": round(float(ar[2] / ar[0]), 3), "satellite_pure_median_rgb": [round(float(v), 4) for v in ar_sat], "cells": int(m.sum()), "pure_cells": int(pure.sum())}
    log("end members", ends)

    # Rest class 1, stand on rock (lead 2026-12-12): on the cliff band the non-rock part is
    # conifer crowns over rock, not ground. There June NDVI measures the trees, so the rock
    # fraction comes from spectral mixture analysis with a shade end member (Adams, Smith &
    # Gillespie 1993): rho = a A_r + b A_c + s 0 in rgb, least squares, s = 1 - a - b, and
    # f = (a + CLASS1_SHADE_ROCK s) / (a + b + s): the shade goes mostly to rock. Two-member red unmixing without shade gave 0.25 on
    # the Olympus face, because the overpass sees tree shadows on the rock gaps (s 0.27
    # there); those shadows are lighting, which the renderer makes itself.
    con = (lith >= 2) & (ndvi > CONIFER_NDVI) & (mu > CONIFER_SLOPE) & np.isfinite(alb[..., 0]) & (alb[..., 3] > 0.99)
    a_c = np.median(alb[con][:, :3], 0)
    log(f"conifer canopy end member {a_c.round(4)} from {int(con.sum())} cells")
    cls1 = (lith >= 2) & (src >= 21) & (st["cliff"] > CLASS1_CLIFF) & np.isfinite(alb[..., 0])
    f_before = f.copy()
    for c, name in enumerate(LITH):
        if name not in ends:
            continue
        m = cls1 & (lith == c)
        E = np.stack([np.array(ends[name]["rgb"]), a_c], 1)  # [rgb][rock, conifer]
        rho = np.nan_to_num(alb[m][:, :3])
        ab = np.clip(np.linalg.lstsq(E, rho.T, rcond=None)[0], 0.0, None)
        sh = np.clip(1.0 - ab.sum(0), 0.0, 1.0)  # shade member
        tot = ab.sum(0) + sh
        # the calibrated split on the cliff band only (lead 2026-12-12: the lower band overshot);
        # below it the shade splits in proportion (f = a / (a + b))
        prop = ab[0] / np.maximum(ab.sum(0), 1e-6)
        w_sh = prop + (CLASS1_SHADE_ROCK - prop) * smoothstep(CLASS1_SPLIT_CLIFF[0], CLASS1_SPLIT_CLIFF[1], st["cliff"][m])
        f[m] = np.where(ab.sum(0) > 1e-3, np.clip((ab[0] + w_sh * sh) / np.maximum(tot, 1e-6), 0.0, 0.97), 0.0)
    # ADR 0025 decision 7: where lidar measured the cell, class 1 f is its bare share
    tree_l, bare_l = lidar_cover(nj, ni)
    m1 = cls1 & np.isfinite(bare_l)
    if m1.any():
        log(f"class 1 cells measured by lidar {int(m1.sum())}: f {f[m1].mean():.3f} (mixture) -> {bare_l[m1].mean():.3f} (lidar bare)")
    # The lidar edge: just outside it the mixture's f runs 0.06 to 0.15 below the lidar's
    # bare share just inside, a step along whole cells. Outside, class 1 cells take
    # the local bias (bare - mixture f, Gaussian mean over measured class 1 cells within about
    # CLASS1_EDGE_SIGMA cells), faded out linearly over CLASS1_EDGE_CELLS cells from the edge.
    if m1.any():
        bias = np.where(m1, bare_l - f, 0.0)
        num = ndimage.gaussian_filter(bias, CLASS1_EDGE_SIGMA)
        den = ndimage.gaussian_filter(m1.astype(np.float64), CLASS1_EDGE_SIGMA)
        local = np.where(den > 1e-3, num / np.maximum(den, 1e-3), 0.0)
        d_out = ndimage.distance_transform_edt(~np.isfinite(bare_l))
        w_edge = np.clip(1.0 - (d_out - 0.5) / CLASS1_EDGE_CELLS, 0.0, 1.0)
        mo = cls1 & ~np.isfinite(bare_l) & (w_edge > 0) & (den > 1e-3)
        f[mo] = np.clip(f[mo] + w_edge[mo] * local[mo], 0.0, 0.97)
        log(f"class 1 edge blend: {int(mo.sum())} cells outside the lidar, mean bias added {(w_edge[mo] * local[mo]).mean():.3f}")
    f[m1] = np.minimum(bare_l[m1], 0.97)
    if a.rock_share:
        # geology-0010: the cliff share (q over 47 deg) missed granite slabs and talus (Lone Peak:
        # f 0.17 where the 2018 lidar measures 0.66 bare, rank correlation -0.31). Where NAIP
        # 0.6 m imagery saw the cell (lit share >= 0.3), its rock share (not vegetated, not shadow)
        # replaces the cliff share; avail (June NDVI bare, lithology) still caps it.
        # Only raises f, on bedrock: dark rock (shaded quartzite cliffs) reads as NDVI noise and
        # would lose its rock; soil and dry grass between trees read as rock (v22 trial: grass
        # cells +0.045). STW_ROCK_SHARE_KEY: share (NDVI rule) or share_ls (plus saturation < 0.2).
        zs = np.load(a.rock_share)
        sh, lt = zs[os.environ.get("STW_ROCK_SHARE_KEY", "share")], zs["lit"]
        use = np.isfinite(sh) & (lt >= 0.3) & ~m1 & (lith >= 2)
        f_old = f[use].copy()
        f_n = np.minimum(avail[use], np.minimum(sh[use], 0.97))
        # STW_ROCK_SHARE_MODE replace: where NAIP saw most of the cell lit (lit >= 0.6) its share
        # replaces f, below that it only raises f (shaded cliffs). raise: raise-only everywhere.
        if os.environ.get("STW_ROCK_SHARE_MODE", "raise") == "replace":
            f[use] = np.where(lt[use] >= 0.6, f_n, np.maximum(f[use], f_n))
        else:
            f[use] = np.maximum(f[use], f_n)
        log(f"rock share (NAIP): {int(use.sum())} cells, f {f_old.mean():.4f} -> {f[use].mean():.4f}")
    cov8 = np.where(lith >= 2, cover_code(tree_l), 0).astype(np.uint8)  # rock-bearing cells only
    cls1 &= f > 0
    land = lith > 0
    log(f"class 1 cells {int(cls1.sum())}; their f {f_before[cls1].mean():.3f} -> {f[cls1].mean():.3f}")

    log("masks")
    t16 = cell_t16(face, ci0, cj0, ni, nj, f, st["lidar_pages"])
    mtj, mti, mw, nmap = continuous_masks(face, ci0, cj0, ni, nj, t16, st["lidar_pages"])
    f_cell = f.copy()
    f = np.where(nmap >= 0, nmap / 256.0, f)
    log(f"masks {len(mtj)}; f from masks vs cell quantiles: mean {f[land].mean():.4f} vs {f_cell[land].mean():.4f}, "
        f"mean abs {np.abs(f - f_cell)[nmap >= 0].mean():.4f}")

    # pack level 18
    # masks: per field page, in row order; the cell word carries the page-local mask index
    midx = np.full((nj, ni), 0xFFFF, np.int64)
    page_masks = {}
    order = np.lexsort((mti, mtj, mti // PAGE, mtj // PAGE))
    for k in order:
        pk = (face, (ci0 + int(mti[k])) // PAGE, (cj0 + int(mtj[k])) // PAGE)
        lst = page_masks.setdefault(pk, [])
        midx[mtj[k], mti[k]] = len(lst)
        lst.append(mw[k])
    q = np.stack([np.rint(f * 255), midx & 255, midx >> 8, lith.astype(np.float64) + 16 * kq + 128 * cls1], -1).astype(np.uint8)
    levels = [write_level(L_FIELD, face, ci0, cj0, q)]
    cpages = {}
    cover_pages(L_FIELD, face, ci0, cj0, cov8, cpages)
    cl8 = cov8
    mfile = write_masks(L_FIELD, page_masks)
    fl, mul, sdl, ll = f, t_q, sq, lith  # (t, sigma_q pooled only for the diagnostics)
    # coarser levels carry k = 1: their albedo is mostly MODIS at 500 m, no slope resolved
    k1 = np.rint((1.0 - K_MIN) / (K_MAX - K_MIN) * 15)
    ci, cj = ci0, cj0
    for L in range(L_FIELD - 1, L_COARSEST - 1, -1):
        fl, mul, sdl, ll = downsample(fl, mul, sdl, ll)
        cl8 = cover_down(cl8)
        ci, cj = ci // 2, cj // 2
        # pad to page alignment
        pi0, pj0 = ci // PAGE * PAGE, cj // PAGE * PAGE
        ni2 = -(-(ci - pi0 + fl.shape[1]) // PAGE) * PAGE
        nj2 = -(-(cj - pj0 + fl.shape[0]) // PAGE) * PAGE
        qq = np.zeros((nj2, ni2, 4), np.uint8)
        qq[cj - pj0:cj - pj0 + fl.shape[0], ci - pi0:ci - pi0 + fl.shape[1]] = np.stack(
            [np.rint(fl * 255), np.full_like(fl, 255), np.full_like(fl, 255),
             ll.astype(np.float64) + 16 * k1], -1).astype(np.uint8)
        levels.append(write_level(L, face, pi0, pj0, qq))
        cq = np.zeros((nj2, ni2), np.uint8)
        cq[cj - pj0:cj - pj0 + fl.shape[0], ci - pi0:ci - pi0 + fl.shape[1]] = cl8
        cover_pages(L, face, pi0, pj0, cq, cpages)
    cfile = write_cover(cpages) if cpages else None
    log(f"cover: {cfile}")
    land = lith > 0
    idx = {
        "format": "stw-geology-rock/2",
        "page_cells": PAGE,
        "masks": mfile,
        "cover": cfile,
        "sample": "cell; u8 x 4: rock fraction x 255, page-local rock mask index (u16 little-endian in bytes 1-2, 0xFFFF none; masks file: 16 x 16 bits per cell, bit y*16+x set where rock, the round(256 f) sub-cells of highest q), lithology id | topographic albedo factor code << 4 (k = k_min + code (k_max - k_min) / 15)",
        "topographic": {"k_min": K_MIN, "k_max": K_MAX, "C": round(C, 4), "fit": [round(float(aa), 4), round(float(bb), 4)],
                        "sun_overpass_el_az_deg": [63.0, 118.0]},
        "lithology": LITH,
        "conifer_canopy_rgb": [round(float(v), 4) for v in a_c],
        "class1_cells": int(cls1.sum()),
        "end_members": ends,
        "params": {"q_cliff_deg": Q_CLIFF, "q_ramp_deg": Q_RAMP, "conv_weight": CONV_W, "curv_m": CURV_M, "unconsolidated_factor": UNCONS, "class1_shade_rock_calibrated_not_measured": CLASS1_SHADE_ROCK, "class1_split_cliff_ramp": list(CLASS1_SPLIT_CLIFF),
                   "pure": [PURE_F, PURE_NDVI, PURE_COS],
                   "ndvi_bare": round(float(n_bare), 4), "ndvi_veg": round(float(n_veg), 4)},
        "sources": {"ndvi": str(HLS / "composite.npz"), "heights": str(PAGES), "lithology": "USGS SGMC Utah (UT.zip, 2022-01-12)",
                    "albedo": str(ALBEDO)},
        "levels": sorted(levels, key=lambda l: l["level"]),
        "metrics": {"cells": int(land.sum()), "mean_f": round(float(f[land].mean()), 4),
                    "slope_source_cells": {str(L): int((src == L).sum()) for L in (18, 19, 21, 23)},
                    "lith_cells": {LITH[c]: int((lith == c).sum()) for c in range(len(LITH))}},
    }
    (OUT / "index.json").write_text(json.dumps(idx, indent=1))
    np.savez_compressed(OUT / "diag.npz", cos_i=cos_i.astype(np.float32), k=k_topo.astype(np.float32), alb=np.nan_to_num(alb_raw).astype(np.float32), f=f.astype(np.float32), bare=bare.astype(np.float32), mu=mu.astype(np.float32),
                        t=t_q.astype(np.float32), sq=sq.astype(np.float32), cliff=st["cliff"].astype(np.float32), lith=lith, ndvi=np.nan_to_num(ndvi).astype(np.float32),
                        lat=lat.astype(np.float32), lon=lon.astype(np.float32))
    from PIL import Image
    Image.fromarray(np.rint(f * 255).astype(np.uint8)).save(OUT / "preview_l18.png")
    log("done", json.dumps(idx["metrics"]))


if __name__ == "__main__":
    main()
