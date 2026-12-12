"""water-rivers-0001: stream network product for the Salt Lake region.

Stages (each writes its outputs as soon as they exist; a rerun skips stages whose outputs exist
unless --force):

  dem       USGS 3DEP 1/3 arc-second (about 10 m, NAVD88, public domain) read from the AWS COGs,
            warped to NAD83 / UTM 12N at 10 m (bilinear).                       -> dem10.tif
  condition Un-human the routing surface the cheap way: NHD canal, ditch and pipeline corridors
            (FType 336, 428) are masked and inpainted from their surroundings (normalized Gaussian
            convolution), and natural NHD channels (FType 460 StreamRiver, 558 ArtificialPath)
            are burned 5 m, but only below BURN_MAX_ELEV, where the valley floor is graded and
            piped. Above it the network is pure DEM routing, so the comparison with NHD there
            is a real test, not a copy.                                           -> cond10.tif
  route     Priority-flood (Barnes et al. 2014) with flood-order receivers on flats and filled
            pits, steepest-descent D8 elsewhere (O'Callaghan and Mark 1984); accumulation of
            area and of elevation (mean basin elevation). The Jordan's inflow from Utah Lake
            enters at the south edge with NHDPlus HR's drainage area.            -> acc.npz
  extract   Channels where drainage area >= A0 (km^2, calibrated against NHD drainage density
            in the mountains), cut into reaches at confluences and every 500 m, Chaikin-smoothed
            for display, stopped at the Great Salt Lake natural level.          -> reaches.gpkg
  hydro     Late-June discharge (regional regression on gauges), hydraulic geometry (fitted on
            USGS channel measurements), velocity, depth, Froude number, unit stream power,
            Montgomery-Buffington bed class.                                     -> reaches.gpkg
  validate  rivers.network_match_m against NHD in the mountains, drainage area at gauges,
            discharge and width cross-validation.                                -> metrics.json

Run: nice -n 19 /data/stw/tools/venv-rivers/bin/python -I build_network.py [stage ...] [--force]
"""
import argparse
import csv
import glob
import json
import math
import os
import sys
import time
from collections import defaultdict

import numpy as np

DATA = os.environ.get("STW_DATA", "/data/stw")
RAW = os.path.join(DATA, "raw/water-rivers")
OUT = os.path.join(DATA, "derived/water-rivers/v1")
CRS = "EPSG:26912"                      # NAD83 / UTM 12N, 3DEP's horizontal datum
RES = 10.0
X0, X1, Y0, Y1 = 394000.0, 460000.0, 4471000.0, 4529000.0   # covers -112.25..-111.48, 40.40..40.90
BURN_MAX_ELEV = 1600.0                  # m NAVD88: valley floor and benches below the canyon mouths
BURN_DEPTH = 5.0
LAKE_LEVEL = 1282.3                     # m, water-lakes Decision 1 (NGVD29 value; NAVD88 offset open there)
REACH_MAX_M = 500.0
COG = "https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/13/TIFF/current/{t}/USGS_13_{t}.tif"
TILES = ["n41w112", "n41w113"]
NATURAL = (460, 558)
HUMAN = (336, 428)                      # CanalDitch, Pipeline (334 Connector kept: it joins natural lines)


def log(*a):
    print(time.strftime("%H:%M:%S"), *a, flush=True)


def grid():
    from rasterio.transform import from_origin
    W, H = int(round((X1 - X0) / RES)), int(round((Y1 - Y0) / RES))
    return from_origin(X0, Y1, RES, RES), W, H


def save_tif(path, arr, nodata=None):
    import rasterio
    tr, W, H = grid()
    prof = dict(driver="GTiff", width=W, height=H, count=1, dtype=arr.dtype, crs=CRS, transform=tr,
                compress="deflate", tiled=True, blockxsize=512, blockysize=512, predictor=2 if arr.dtype.kind != "f" else 3)
    if nodata is not None:
        prof["nodata"] = nodata
    with rasterio.open(path + ".tmp", "w", **prof) as d:
        d.write(arr, 1)
    os.replace(path + ".tmp", path)


def read_tif(path):
    import rasterio
    with rasterio.open(path) as s:
        return s.read(1)


# ---------------------------------------------------------------- dem
def stage_dem():
    import rasterio
    from rasterio.vrt import WarpedVRT
    from rasterio.enums import Resampling
    tr, W, H = grid()
    out = np.full((H, W), np.nan, np.float32)
    for t in TILES:
        url = "/vsicurl/" + COG.format(t=t)
        log("warp", t)
        with rasterio.Env(GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR", GDAL_HTTP_MAX_RETRY=4):
            with rasterio.open(url) as src, WarpedVRT(src, crs=CRS, transform=tr, width=W, height=H,
                                                      resampling=Resampling.bilinear, src_nodata=src.nodata,
                                                      nodata=np.nan, dtype="float32") as v:
                a = v.read(1)
        m = np.isfinite(a) & (a > -1000)
        out[m] = a[m]
    log("dem nan fraction", float(np.isnan(out).mean()))
    save_tif(os.path.join(OUT, "dem10.tif"), out, nodata=np.nan)


# ---------------------------------------------------------------- NHD
def load_nhd():
    import geopandas as gpd
    import pandas as pd
    fl = pd.concat([gpd.read_file(f) for f in sorted(glob.glob(os.path.join(RAW, "nhdplus_hr/flowline/*.geojson")))])
    fl = fl.drop_duplicates("nhdplusid").to_crs(CRS)
    return fl


HUMAN_NAME = r"Canal|Drain|Ditch|Conduit|Aqueduct|Tailrace|Flume|Pipeline"


def classify(fl):
    """(natural, human) masks. NHD codes some canals as ArtificialPath (558) where they run through a
    canal area polygon: the Surplus Canal and Goggin Drain carried the whole Jordan west in v1a.
    Names decide for those."""
    named_human = fl.gnis_name.fillna("").str.contains(HUMAN_NAME, regex=True)
    nat = fl.ftype.isin(NATURAL) & ~named_human
    hum = fl.ftype.isin(HUMAN) | (fl.ftype.isin(NATURAL) & named_human)
    return nat, hum


def rasterize_lines(gdf, value=1):
    from rasterio.features import rasterize
    tr, W, H = grid()
    shapes = [(g, value) for g in gdf.geometry if g is not None and not g.is_empty]
    if not shapes:
        return np.zeros((H, W), np.uint8)
    return rasterize(shapes, out_shape=(H, W), transform=tr, fill=0, dtype="uint8", all_touched=False)


def stage_condition():
    from scipy import ndimage
    dem = read_tif(os.path.join(OUT, "dem10.tif")).astype(np.float64)
    nan = ~np.isfinite(dem)
    dem[nan] = np.nanmax(dem)          # outside both tiles (none expected): treat as high ground
    fl = load_nhd()
    nm, hm = classify(fl)
    nat = rasterize_lines(fl[nm])
    hum = rasterize_lines(fl[hm])
    # canal and pipe corridors (about 50 m wide) out, unless a natural channel runs there too
    corr = ndimage.binary_dilation(hum > 0, iterations=2) & ~(nat > 0)
    log("canal corridor cells", int(corr.sum()))
    w = (~corr).astype(np.float64)
    filled = dem.copy()
    for sig in (3.0, 8.0, 20.0):
        num = ndimage.gaussian_filter(dem * w, sig)
        den = ndimage.gaussian_filter(w, sig)
        ok = corr & (den > 0.05)
        filled[ok] = num[ok] / den[ok]
        w = np.where(ok, 1.0, w)
        dem = np.where(ok, filled, dem)
        if (w > 0).all():
            break
    burn = (nat > 0) & (dem < BURN_MAX_ELEV)
    cond = dem - BURN_DEPTH * burn
    log("burned cells", int(burn.sum()))
    save_tif(os.path.join(OUT, "cond10.tif"), cond.astype(np.float32))
    save_tif(os.path.join(OUT, "burn10.tif"), (burn.astype(np.uint8) | (corr.astype(np.uint8) << 1)))


# ---------------------------------------------------------------- route
def route_kernel():
    import heapq

    import numba

    @numba.njit(cache=True)
    def run(h):
        ny, nx = h.shape
        n = ny * nx
        f = h.copy()
        closed = np.zeros(n, np.bool_)
        parent = np.full(n, -1, np.int64)
        order = np.empty(n, np.int64)           # flood order: every cell after its parent
        k = 0
        heap = [(np.float64(0.0), np.int64(0))]
        heap.pop()
        for y in range(ny):
            for x in range(nx):
                if y == 0 or x == 0 or y == ny - 1 or x == nx - 1:
                    c = y * nx + x
                    closed[c] = True
                    heapq.heappush(heap, (f[y, x], np.int64(c)))
        while len(heap) > 0:
            hc, c = heapq.heappop(heap)
            order[k] = c
            k += 1
            cy, cx = c // nx, c % nx
            for dy in (-1, 0, 1):
                for dx in (-1, 0, 1):
                    if dy == 0 and dx == 0:
                        continue
                    yy, xx = cy + dy, cx + dx
                    if yy < 0 or xx < 0 or yy >= ny or xx >= nx:
                        continue
                    cc = yy * nx + xx
                    if closed[cc]:
                        continue
                    closed[cc] = True
                    parent[cc] = c
                    if f[yy, xx] <= hc:
                        f[yy, xx] = hc + 1e-5    # float64: exact enough at 1,300 to 3,500 m
                    heapq.heappush(heap, (f[yy, xx], np.int64(cc)))
        rec = np.full(n, -1, np.int64)
        for y in range(1, ny - 1):
            for x in range(1, nx - 1):
                c = y * nx + x
                raised = f[y, x] > h[y, x] + 1e-9
                best, bi = 0.0, np.int64(-1)
                for dy in (-1, 0, 1):
                    for dx in (-1, 0, 1):
                        if dy == 0 and dx == 0:
                            continue
                        dist = 1.4142135623730951 if dy != 0 and dx != 0 else 1.0
                        g = (f[y, x] - f[y + dy, x + dx]) / dist
                        if g > best:
                            best, bi = g, np.int64((y + dy) * nx + x + dx)
                # on flats and in filled pits (gradient only from the epsilon) follow the flood
                if raised or best < 1e-3:
                    rec[c] = parent[c]
                else:
                    rec[c] = bi
        return f, rec, order

    @numba.njit(cache=True)
    def accumulate(order, rec, w):
        n = order.shape[0]
        acc = w.copy()
        for i in range(n - 1, -1, -1):
            c = order[i]
            r = rec[c]
            if r >= 0:
                acc[r] += acc[c]
        return acc

    return run, accumulate


def stage_route():
    cond = read_tif(os.path.join(OUT, "cond10.tif")).astype(np.float64)
    dem = read_tif(os.path.join(OUT, "dem10.tif")).astype(np.float64)
    ny, nx = cond.shape
    run, accumulate = route_kernel()
    log("priority flood", cond.shape)
    f, rec, order = run(cond)
    # rec must point downstream in flood order: checked (a receiver is always earlier in the order)
    pos = np.empty_like(order)
    pos[order] = np.arange(order.size)
    bad = (rec >= 0) & (pos[np.maximum(rec, 0)] > pos)
    log("receivers later than donor (must be 0):", int(bad.sum()))
    cell_km2 = RES * RES * 1e-6
    w = np.full(order.size, cell_km2)
    # Jordan inflow from Utah Lake (outside the grid) at the burned Jordan cell nearest the south edge
    fl = load_nhd()
    jd = fl[(fl.gnis_name == "Jordan River") & fl.ftype.isin(NATURAL)]
    tr, W, H = grid()
    best = None
    for _, r in jd.iterrows():
        for x, y in r.geometry.coords if r.geometry.geom_type == "LineString" else []:
            if best is None or y < best[1]:
                best = (x, y, r.totdasqkm)
    inflow_cell = -1
    if best is not None:
        col = int((best[0] - X0) / RES)
        row = min(int((Y1 - best[1]) / RES), ny - 2)
        inflow_cell = row * nx + col
    acc0 = accumulate(order, rec, w)
    if inflow_cell >= 0:
        ext = max(float(best[2]) - acc0[inflow_cell], 0.0)
        w[inflow_cell] += ext
        log("Jordan inflow at", inflow_cell, "km2", ext)
    acc = accumulate(order, rec, w)
    hsum = accumulate(order, rec, np.where(np.arange(order.size) == inflow_cell, 0.0, dem.ravel() * cell_km2))
    ext_mask = np.zeros(order.size, np.float64)
    if inflow_cell >= 0:
        ext_mask[inflow_cell] = 1.0
    ext = accumulate(order, rec, ext_mask) > 0
    local_area = acc - np.where(ext, w[inflow_cell] - cell_km2, 0.0) if inflow_cell >= 0 else acc
    hmean = hsum / np.maximum(local_area, cell_km2)
    np.savez_compressed(os.path.join(OUT, "acc.npz"), acc=acc.astype(np.float32), rec=rec.astype(np.int32),
             order=order.astype(np.int32), hmean=hmean.astype(np.float32), ext=ext)
    save_tif(os.path.join(OUT, "acc_km2.tif"), acc.reshape(ny, nx).astype(np.float32))


# ---------------------------------------------------------------- extract
def chaikin(xy, it=2):
    for _ in range(it):
        if len(xy) < 3:
            return xy
        q = 0.75 * xy[:-1] + 0.25 * xy[1:]
        r = 0.25 * xy[:-1] + 0.75 * xy[1:]
        mid = np.empty((2 * len(q), 2))
        mid[0::2], mid[1::2] = q, r
        xy = np.vstack([xy[:1], mid, xy[-1:]])
    return xy


def channels(A0):
    z = np.load(os.path.join(OUT, "acc.npz"))
    return z["acc"] >= A0, z


def drainage_density(A0, mask_mountain, z=None):
    """km of channel per km^2 inside the mask (D8 steps: 10 or 14.1 m)."""
    if z is None:
        z = np.load(os.path.join(OUT, "acc.npz"))
    acc, rec = z["acc"], z["rec"]
    ch = (acc >= A0) & mask_mountain & (rec >= 0)
    idx = np.nonzero(ch)[0]
    nx = int(round((X1 - X0) / RES))
    d = np.where(((idx % nx) != (rec[idx] % nx)) & ((idx // nx) != (rec[idx] // nx)), 14.142, 10.0)
    return d.sum() / 1000.0 / (mask_mountain.sum() * RES * RES * 1e-6)


def nhd_density(fl, mask_poly_area_km2, sel):
    return fl[sel].length.sum() / 1000.0 / mask_poly_area_km2


def mountain_mask(dem):
    return (dem >= BURN_MAX_ELEV).ravel()


def calibrate_A0():
    dem = read_tif(os.path.join(OUT, "dem10.tif"))
    mm = mountain_mask(dem)
    fl = load_nhd()
    tr, W, H = grid()
    from rasterio.features import rasterize
    lines = fl[fl.ftype == 460]
    # NHD length inside the mountain mask, by flow regime
    res = {}
    for name, codes in (("perennial", (46006,)), ("per+int", (46006, 46003)), ("all", (46006, 46003, 46007, 46000))):
        r = rasterize([(g, 1) for g in lines[lines.fcode.isin(codes)].geometry], out_shape=(H, W), transform=tr,
                      fill=0, dtype="uint8").ravel()
        # rasterized cells x mean step (about 11.4 m for random orientation) as length
        res[name] = float((r[mm] > 0).sum() * 11.4 / 1000.0 / (mm.sum() * RES * RES * 1e-6))
    z = np.load(os.path.join(OUT, "acc.npz"))
    cand = {}
    for A0 in (0.02, 0.05, 0.1, 0.2, 0.3, 0.5, 1.0, 2.0, 5.0):
        cand[A0] = drainage_density(A0, mm, z)
    return res, cand


def stage_extract(A0):
    import geopandas as gpd
    from shapely.geometry import LineString
    z = np.load(os.path.join(OUT, "acc.npz"))
    acc, rec, hmean, ext = z["acc"], z["rec"].astype(np.int64), z["hmean"], z["ext"]
    dem = read_tif(os.path.join(OUT, "dem10.tif")).ravel()
    burn = read_tif(os.path.join(OUT, "burn10.tif")).ravel()
    ny = int(round((Y1 - Y0) / RES)); nx = int(round((X1 - X0) / RES))
    ch = (acc >= A0) & (rec >= 0)
    ch &= ~(dem < LAKE_LEVEL)                # below the natural lake: the lake's, not a river's
    nd = np.zeros(acc.size, np.int32)
    idx = np.nonzero(ch)[0]
    np.add.at(nd, rec[idx], 1)
    # Strahler order in flood order (donors before receivers when iterating order backwards)
    order = z["order"].astype(np.int64)
    so = np.zeros(acc.size, np.int8)
    top = np.zeros(acc.size, np.int8); cnt = np.zeros(acc.size, np.int8)
    for c in order[::-1]:
        if not ch[c]:
            continue
        o = top[c] + (1 if cnt[c] >= 2 else 0) if top[c] > 0 else 1
        so[c] = o
        r = rec[c]
        if r >= 0 and ch[r]:
            if o > top[r]:
                top[r], cnt[r] = o, 1
            elif o == top[r]:
                cnt[r] += 1
    start = ch & ((nd == 0) | (nd >= 2))
    # a cell that is the receiver of a confluence starts a reach; walk from every start
    starts = np.nonzero(start)[0]
    is_start = np.zeros(acc.size, np.bool_); is_start[starts] = True
    rows = []
    rid_of_start = {int(s): i for i, s in enumerate(starts)}
    for s in starts:
        path = [int(s)]
        c = int(s)
        while True:
            r = int(rec[c])
            if r < 0 or not ch[r]:
                path.append(r if r >= 0 else c); dn = -1; break
            path.append(r)
            if is_start[r]:
                dn = rid_of_start[r]; break
            c = r
        rows.append((rid_of_start[int(s)], path, dn))
    log("reaches before splitting", len(rows))
    feats = []
    def xy(c):
        return X0 + (c % nx + 0.5) * RES, Y1 - (c // nx + 0.5) * RES
    for rid, path, dn in rows:
        P = np.array([xy(c) for c in path])
        seg = np.hypot(*np.diff(P, axis=0).T)
        cum = np.concatenate([[0], np.cumsum(seg)])
        L = cum[-1]
        nsub = max(1, int(math.ceil(L / REACH_MAX_M)))
        cuts = np.searchsorted(cum, np.linspace(0, L, nsub + 1)[1:-1])
        bounds = [0, *cuts.tolist(), len(path) - 1]
        for k in range(nsub):
            a, b = bounds[k], max(bounds[k + 1], bounds[k] + 1)
            cells = path[a:b + 1]
            inner = [c for c in cells[:-1]] or cells[:1]
            zz = dem[cells]
            zu, zd = float(np.max(zz[: max(1, len(zz) // 3)])), float(np.min(zz[-max(1, len(zz) // 3):]))
            g = LineString(chaikin(P[a:b + 1]) if b - a >= 2 else P[a:b + 1])
            feats.append(dict(rid=f"{rid}.{k}", src=rid, part=k, nparts=nsub, dn=(f"{rid}.{k+1}" if k + 1 < nsub else (f"{dn}.0" if dn >= 0 else "")),
                              area_km2=float(acc[inner[-1]]), area_up_km2=float(acc[inner[0]]),
                              hmean_m=float(hmean[inner[-1]]), z_up=zu, z_dn=zd, length_m=float(cum[b] - cum[a]),
                              strahler=int(so[inner[-1]]), external=bool(ext[inner[-1]]),
                              burned=bool((burn[inner] & 1).any()), cells=len(cells), geometry=g))
    gdf = gpd.GeoDataFrame(feats, crs=CRS)
    # slope over at least 200 m: walk downstream through the reach graph from each reach's top
    by = {r.rid: r for r in gdf.itertuples()}
    sl = []
    for r in gdf.itertuples():
        L, zu, cur = r.length_m, r.z_up, r
        zd = r.z_dn
        while L < 200.0 and cur.dn in by:
            cur = by[cur.dn]; L += cur.length_m; zd = cur.z_dn
        sl.append(max((zu - zd) / max(L, 1.0), 1e-4))
    gdf["slope"] = sl
    gdf.to_file(os.path.join(OUT, "reaches.gpkg"), layer="reaches", driver="GPKG")
    log("reaches", len(gdf), "length km", round(gdf.length_m.sum() / 1000, 1))


# ---------------------------------------------------------------- gauges and hydrology
def read_dv(site):
    p = os.path.join(RAW, "nwis", f"dv_{site}.rdb")
    out = []
    for line in open(p):
        if not line.startswith("USGS"):
            continue
        f = line.rstrip("\n").split("\t")
        try:
            out.append((f[2], float(f[3])))
        except (ValueError, IndexError):
            pass
    return out


def site_meta():
    m = {}
    rows = [l for l in open(os.path.join(RAW, "nwis", "sites.rdb")) if not l.startswith("#")]
    r = list(csv.reader(rows, delimiter="\t"))
    h = r[0]
    for x in r[2:]:
        d = dict(zip(h, x))
        m[d["site_no"]] = d
    js = json.load(open(os.path.join(RAW, "nwis", "monloc_aoi.json")))
    for f in js["features"]:
        p = f["properties"]
        s = p["monitoring_location_number"]
        g = f.get("geometry") or {}
        if s not in m and g:
            m[s] = {"site_no": s, "station_nm": p["monitoring_location_name"], "drain_area_va": p.get("drainage_area") or "",
                    "dec_long_va": g["coordinates"][0], "dec_lat_va": g["coordinates"][1], "alt_va": p.get("altitude") or ""}
    return m


CFS = 0.0283168
SQMI = 2.58999
# Canyon-mouth and mountain gauges that record total flow (channel plus conduits) and have no large
# reservoir upstream: the natural-flow sample. Parleys only 1909 to 1914, before Mountain Dell dam.
NATURAL_GAUGES = ["10168500", "10170000", "10167500", "10172500", "10171500", "10172000", "10172200",
                  "10169800", "10167450", "10164500"]


def june_q(site, doy0=172, half=7, years=None):
    """Mean daily discharge (m^3/s) over day of year doy0 +- half (21 June +- 7 d), and the June mean."""
    by = defaultdict(list); jun = []
    for d, q in read_dv(site):
        t = time.strptime(d, "%Y-%m-%d")
        if years and not (years[0] <= t.tm_year <= years[1]):
            continue
        if abs(t.tm_yday - doy0) <= half:
            by[t.tm_year].append(q)
        if t.tm_mon == 6:
            jun.append(q)
    yrs = {y: np.mean(v) for y, v in by.items() if len(v) >= 10}
    if not yrs:
        return None
    v = np.array(list(yrs.values())) * CFS
    return dict(q21=float(v.mean()), q21_median=float(np.median(v)), q21_p10=float(np.percentile(v, 10)),
                q21_p90=float(np.percentile(v, 90)), years=len(yrs), y0=min(yrs), y1=max(yrs),
                qjune=float(np.mean(jun) * CFS))


def snap_gauge(lon, lat, da_km2, z, search_m=300.0):
    from pyproj import Transformer
    x, y = Transformer.from_crs("EPSG:4326", CRS, always_xy=True).transform(lon, lat)
    nx = int(round((X1 - X0) / RES))
    c0, r0 = int((x - X0) / RES), int((Y1 - y) / RES)
    k = int(search_m / RES)
    best = None
    for r in range(r0 - k, r0 + k + 1):
        for c in range(c0 - k, c0 + k + 1):
            a = float(z["acc"][r * nx + c])
            if a < 0.05:
                continue
            err = abs(math.log(a / da_km2)) if da_km2 else -a
            dist = math.hypot(r - r0, c - c0) * RES
            score = err + dist / 2000.0
            if best is None or score < best[0]:
                best = (score, r * nx + c, a, dist)
    return best


def fit_q_regression(rows):
    """log Q21 = b0 + b1 log A + b2 (Hmean / 1000): least squares; leave-one-out errors."""
    X = np.array([[1.0, math.log(r["area_km2"]), r["hmean_m"] / 1000.0] for r in rows])
    yv = np.array([math.log(r["q21"]) for r in rows])
    b = np.linalg.lstsq(X, yv, rcond=None)[0]
    loo = []
    for i in range(len(rows)):
        m = np.arange(len(rows)) != i
        bi = np.linalg.lstsq(X[m], yv[m], rcond=None)[0]
        loo.append(float(math.exp(X[i] @ bi - yv[i]) - 1.0))
    return b, loo


def hydraulic_geometry(meta):
    """Pooled fit over mountain-stream measurements: log y = a + b log Q + c log A, y in (w, d, v).
    Sites: USGS stream gauges at >= 1,450 m with drainage area <= 300 km^2 (natural-ish mountain and
    canyon channels; valley sites are graded or lined)."""
    rows = []
    for x in csv.DictReader(open(os.path.join(RAW, "nwis", "channel_meas_aoi.csv"))):
        s = x["monitoring_location_id"].replace("USGS-", "")
        md = meta.get(s)
        if not md:
            continue
        try:
            Q = float(x["channel_flow"]) * CFS; w = float(x["channel_width"]) * 0.3048
            Ar = float(x["channel_area"]) * 0.3048 ** 2; v = float(x["channel_velocity"]) * 0.3048
            da = float(md["drain_area_va"]) * SQMI; alt = float(md["alt_va"]) * 0.3048
        except (ValueError, TypeError):
            continue
        if Q <= 0.005 or w <= 0.3 or Ar <= 0 or v <= 0:
            continue
        if not (alt >= 1450.0 and da <= 300.0):
            continue
        rows.append((s, Q, w, Ar / w, v, da))
    sites = sorted({r[0] for r in rows})
    X = np.array([[1.0, math.log(r[1]), math.log(r[5])] for r in rows])
    out = {"sites": sites, "n": len(rows)}
    for k, name in ((2, "w"), (3, "d"), (4, "v")):
        yv = np.log([r[k] for r in rows])
        b = np.linalg.lstsq(X, yv, rcond=None)[0]
        # leave one site out: median absolute relative error of that site's points
        errs = []
        for s in sites:
            m = np.array([r[0] != s for r in rows])
            bi = np.linalg.lstsq(X[m], yv[m], rcond=None)[0]
            e = np.exp(X[~m] @ bi - yv[~m]) - 1.0
            errs.append(float(np.median(np.abs(e))))
        out[name] = dict(coef=[float(c) for c in b], loso_median_abs_err=float(np.median(errs)),
                         resid_sd=float(np.std(X @ b - yv)))
    return out


def regime(S):
    # Montgomery and Buffington 1997 typical slopes: cascade > 0.08, step-pool 0.03 to 0.08,
    # plane-bed 0.01 to 0.03, pool-riffle < 0.02 (overlap split at 0.015), dune-ripple < 0.001
    if S >= 0.08: return "cascade"
    if S >= 0.03: return "step-pool"
    if S >= 0.015: return "plane-bed"
    if S >= 0.001: return "pool-riffle"
    return "dune-ripple"


def stage_hydro():
    import geopandas as gpd
    meta = site_meta()
    z = dict(np.load(os.path.join(OUT, "acc.npz")))   # NpzFile reloads an array on every key access
    grows = []
    for s in NATURAL_GAUGES:
        md = meta[s]
        jq = june_q(s)
        if jq is None:
            continue
        da = float(md["drain_area_va"]) * SQMI
        sn = snap_gauge(float(md["dec_long_va"]), float(md["dec_lat_va"]), da, z)
        grows.append(dict(site=s, name=md["station_nm"], da_usgs_km2=da, area_km2=sn[2], snap_dist_m=sn[3],
                          area_err=sn[2] / da - 1.0, hmean_m=float(z["hmean"][sn[1]]), **jq))
    b, loo = fit_q_regression(grows)
    for g, e in zip(grows, loo):
        g["q21_loo_err"] = e
    # climate check: Red Butte 1991 to 2020 vs its whole record
    rb_all, rb_n = june_q("10172200"), june_q("10172200", years=(1991, 2020))
    # Jordan: measured (depleted by canals) and an estimate of the natural river
    jor = {s: june_q(s) for s in ("10167000", "10171000", "10172600")}
    hg = hydraulic_geometry(meta)
    gdf = gpd.read_file(os.path.join(OUT, "reaches.gpkg"), layer="reaches")
    A = gdf.area_km2.clip(lower=0.01).values
    q = np.exp(b[0] + b[1] * np.log(A) + b[2] * gdf.hmean_m.values / 1000.0)
    # The Jordan: natural Utah Lake outflow plus the regression for the local tributaries.
    # Natural June outflow is not measured; JORDAN_JUNE_Q is a documented estimate (research 10).
    ext = gdf.external.values.astype(bool)
    q = np.where(ext, JORDAN_JUNE_Q + np.exp(b[0] + b[1] * np.log(np.maximum(A - JORDAN_EXT_KM2, 1.0)) + b[2] * 1.9), q)
    hw, hd = hg["w"]["coef"], hg["d"]["coef"]
    w = np.exp(hw[0] + hw[1] * np.log(q) + hw[2] * np.log(A))
    d = np.exp(hd[0] + hd[1] * np.log(q) + hd[2] * np.log(A))
    # the Jordan is outside the mountain fit: its own measured section (wide, low gradient)
    jw = jordan_geometry(meta)
    w = np.where(ext, jw["w_a"] * q ** jw["w_b"], w)
    d = np.where(ext, jw["d_a"] * q ** jw["d_b"], d)
    v = q / (w * d)                         # continuity, so the three agree exactly
    gdf["q21_m3s"], gdf["width_m"], gdf["depth_m"], gdf["velocity_ms"] = q, w, d, v
    gdf["froude"] = v / np.sqrt(9.81 * d)
    gdf["stream_power_wm2"] = 1000 * 9.81 * q * gdf.slope.values / w
    gdf["bed"] = [regime(s) for s in gdf.slope.values]
    gdf["wet_june"] = ((A >= A_WET) & (q >= WET_Q)) | ext
    gdf.to_file(os.path.join(OUT, "reaches.gpkg"), layer="reaches", driver="GPKG")
    hyd = dict(q_regression=dict(coef=[float(x) for x in b], form="ln Q21 = b0 + b1 ln A_km2 + b2 Hmean_km",
                                 loo_err=loo, loo_median_abs=float(np.median(np.abs(loo)))),
               gauges=grows, red_butte_all=rb_all, red_butte_1991_2020=rb_n, jordan_measured=jor,
               jordan_natural_june_q_m3s=JORDAN_JUNE_Q, hydraulic_geometry=hg, jordan_geometry=jw,
               wet_area_km2=A_WET, wet_q_m3s=WET_Q)
    json.dump(hyd, open(os.path.join(OUT, "hydro.json"), "w"), indent=1)
    log("Q regression", b, "LOO median abs", np.median(np.abs(loo)))


JORDAN_JUNE_Q = 40.0     # m^3/s, natural Jordan at the Utah Lake outlet on 21 June; see research 10
JORDAN_EXT_KM2 = 7390.0  # drainage area entering at the south edge (set from NHD in route; reported)
WET_Q = 0.01             # m^3/s: valley-floor channels fed only by local low-elevation runoff carry less in late June
A_WET = 2.3              # km^2: perennial + intermittent NHD drainage density in the mountains (0.374 km/km^2)
                         # matches D8 channels from 2.3 km^2; intermittent channels run in late June (snowmelt)


def jordan_geometry(meta):
    """w = a Q^b and d = a Q^b fitted on the Jordan's own gauging sections (all channel measurements
    at the Narrows, 90th South, 1700 South, 500 North, Cudahy Lane)."""
    rows = []
    for x in csv.DictReader(open(os.path.join(RAW, "nwis", "channel_meas_aoi.csv"))):
        s = x["monitoring_location_id"].replace("USGS-", "")
        if s not in ("10167000", "10167230", "10171000", "10172550", "10172600"):
            continue
        try:
            Q = float(x["channel_flow"]) * CFS; w = float(x["channel_width"]) * 0.3048
            Ar = float(x["channel_area"]) * 0.3048 ** 2
        except ValueError:
            continue
        if Q > 0.1 and w > 1 and Ar > 0:
            rows.append((Q, w, Ar / w))
    a = np.array(rows)
    X = np.c_[np.ones(len(a)), np.log(a[:, 0])]
    bw = np.linalg.lstsq(X, np.log(a[:, 1]), rcond=None)[0]
    bd = np.linalg.lstsq(X, np.log(a[:, 2]), rcond=None)[0]
    return dict(n=len(a), w_a=float(math.exp(bw[0])), w_b=float(bw[1]), d_a=float(math.exp(bd[0])), d_b=float(bd[1]),
                q_range=[float(a[:, 0].min()), float(a[:, 0].max())])


# ---------------------------------------------------------------- validate
def stage_validate(A0):
    import geopandas as gpd
    from scipy.spatial import cKDTree
    gdf = gpd.read_file(os.path.join(OUT, "reaches.gpkg"), layer="reaches")
    fl = load_nhd()
    dem = read_tif(os.path.join(OUT, "dem10.tif"))
    tr, W, H = grid()
    z = dict(np.load(os.path.join(OUT, "acc.npz")))
    nx = W
    # our channel cells (raw D8, unsmoothed) in the mountains
    ch = (z["acc"] >= A0) & mountain_mask(dem)
    cy, cx = np.divmod(np.nonzero(ch)[0], nx)
    tree = cKDTree(np.c_[X0 + (cx + 0.5) * RES, Y1 - (cy + 0.5) * RES])
    res = {}
    for label, sel in (("perennial", fl.fcode == 46006), ("named_perennial", (fl.fcode == 46006) & fl.gnis_name.notna())):
        pts = []
        for g, da in zip(fl[sel & (fl.totdasqkm >= 2 * A0)].geometry, fl[sel & (fl.totdasqkm >= 2 * A0)].totdasqkm):
            L = g.length
            for t in np.arange(0, L, 20.0):
                p = g.interpolate(t)
                r, c = int((Y1 - p.y) / RES), int((p.x - X0) / RES)
                if 0 <= r < H and 0 <= c < W and dem[r, c] >= BURN_MAX_ELEV:
                    pts.append((p.x, p.y))
        if not pts:
            continue
        d, _ = tree.query(np.array(pts))
        res[label] = dict(points=len(pts), median_m=float(np.median(d)), p90_m=float(np.percentile(d, 90)),
                          p95_m=float(np.percentile(d, 95)), within_30m=float((d <= 30).mean()))
    # display lines (smoothed) against NHD for the named canyon creeks
    named = {}
    for n in ("Big Cottonwood Creek", "Mill Creek", "Little Cottonwood Creek", "Bells Canyon Creek", "Red Butte Creek",
              "Emigration Creek", "City Creek", "Parleys Creek", "Jordan River"):
        s = fl[(fl.gnis_name == n) & fl.ftype.isin(NATURAL)]
        if len(s) == 0:
            continue
        pts = np.array([(p.x, p.y) for g in s.geometry for p in (g.interpolate(t) for t in np.arange(0, g.length, 20.0))])
        d, _ = cKDTree(np.c_[X0 + (np.nonzero(z["acc"] >= A0)[0] % nx + 0.5) * RES,
                              Y1 - (np.nonzero(z["acc"] >= A0)[0] // nx + 0.5) * RES]).query(pts)
        named[n] = dict(points=len(pts), median_m=float(np.median(d)), p95_m=float(np.percentile(d, 95)))
    dd_nhd, dd_ours = calibrate_A0()
    hyd = json.load(open(os.path.join(OUT, "hydro.json")))
    m = dict(A0_km2=A0, network_match_mountain=res, named=named, drainage_density_nhd=dd_nhd,
             drainage_density_ours=dd_ours, gauge_area_err={g["site"]: g["area_err"] for g in hyd["gauges"]},
             q21_loo_median_abs=hyd["q_regression"]["loo_median_abs"],
             width_loso_median_abs=hyd["hydraulic_geometry"]["w"]["loso_median_abs_err"],
             reaches=len(gdf), length_km=float(gdf.length_m.sum() / 1000),
             wet_length_km=float(gdf[gdf.wet_june].length_m.sum() / 1000))
    json.dump(m, open(os.path.join(OUT, "metrics.json"), "w"), indent=1)
    print(json.dumps(m, indent=1))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("stages", nargs="*", default=["dem", "condition", "route", "extract", "hydro", "validate"])
    ap.add_argument("--force", action="store_true")
    ap.add_argument("--A0", type=float, default=0.3)
    a = ap.parse_args()
    os.makedirs(OUT, exist_ok=True)
    outputs = {"dem": "dem10.tif", "condition": "cond10.tif", "route": "acc.npz", "extract": "reaches.gpkg"}
    for s in a.stages:
        o = outputs.get(s)
        if o and os.path.exists(os.path.join(OUT, o)) and not a.force:
            log("skip", s, "(exists)")
            continue
        log("stage", s)
        if s == "calibrate":
            print(json.dumps(calibrate_A0(), indent=1))
        elif s in ("extract", "validate"):
            globals()["stage_" + s](a.A0)
        else:
            globals()["stage_" + s]()


if __name__ == "__main__":
    main()
