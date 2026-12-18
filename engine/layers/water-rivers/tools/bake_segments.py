"""water-rivers-0002: bake the engine product from the stream network.

Inputs ($STW_DATA/derived/water-rivers/v1/): reaches.gpkg (network v1, every reach) and
v2/centrelines_v2.gpkg (lidar-snapped chains, z = water surface NAVD88). Chains snapped in v2
replace their v1 reaches; every other reach wet on 21 June keeps its v1 line, smoothed (30 m
moving average) with a water surface interpolated from its D8 end heights.

Datum chain, the same as terrain's pages (layers/terrain/README.md "Datum chain"): UTM 12N
NAD83(2011) + NAVD88 -> NAD83(2011) geographic, + GEOID18 -> NAD83(2011) ellipsoidal, PROJ
time-dependent Helmert to ITRF2014 at 2020.0 (taken as WGS84). The 2020 QL1 project used
GEOID12B; GEOID18 minus GEOID12B over the box is reported in rivers.json (centimetres).

Geometry: every vertex is the ECEF point (lat, lon, water surface) projected orthographically on
the tangent plane at ANCHOR (east, north metres). The GPU does the same with the pixel's
position, so CPU and GPU agree by construction; heights stay ellipsoidal.

Output ($STW_DATA/derived/water-rivers/bake/v2/, format stw.water-rivers.segments/2):
  rivers.json     anchor, grid, reach table, mouths, checkpoints, provenance
  segments.f32    N x 16 f32 LE: e0 n0 e1 n1 | h0 h1 half_width depth | velocity froude reach(u32 bits) slope
                  | chainage at e0 n0 (m along the chain from its upstream end) bed(u32 bits, BED_CODE)
                    wave cycles at e0 n0 step cycles at e0 n0
                  (/2, water-rivers-0010: coordinates that run on across segment joints and reaches,
                  so surface patterns have no seams there; /1 had no d row. Wave cycles integrate
                  ds / l0 with the stationary wavelength l0 = 2 pi D F^2 / (1 + F^2 / 3), Muraro et
                  al. 2021; step cycles integrate ds / L with the step or riffle spacing step_spacing)
  cell_start.u32  rows*cols+1 offsets into cell_items (row-major, row 0 = south)
  cell_items.u32  segment indices per cell (segment bbox padded by half width + PAD_M)

Run: nice -n 19 /data/stw/tools/venv-rivers/bin/python -I bake_segments.py
"""
import hashlib
import json
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import build_network as bn  # noqa: E402

FORMAT = "stw.water-rivers.segments/2"
CYCLE_WRAP = 4096.0            # cycles are stored modulo this (an integer shift keeps every phase; f32 keeps 5e-4 cycles)
STEP_H_M = 0.5                  # step height, about D84 of the canyon cobble-boulder beds (UNVERIFIED)


def wave_length(depth, froude):
    """Stationary wavelength (m), Muraro et al. 2021 Eq. 6 with n = 1/3; >= 0.05 m."""
    return max(2 * np.pi * depth * froude * froude / (1 + froude * froude / 3), 0.05)


def step_spacing(bed, slope, width):
    """Spacing (m) of whitewater sources along the channel. Step-pool and cascade: L = H / (k S)
    with (H / L) / S = k = 1.6 (Abrahams et al. 1995; field means 1.36 to 1.82, Wilcox and Wohl
    2006), clamped to 1 to 2 widths (Chin 2002: of the order of one to two widths). Other beds:
    riffles every 6 widths (pool-riffle wavelength 5 to 7 widths, Chin 2002)."""
    w = max(width, 0.5)
    if bed in ("step-pool", "cascade"):
        return float(np.clip(STEP_H_M / (1.6 * max(slope, 1e-4)), w, 2 * w))
    return 6 * w
OUT = os.path.join(bn.DATA, "derived/water-rivers/bake/v2")
ANCHOR = (40.65, -111.85)       # deg, mid-region, h = 0
CELL_M = 64.0
PAD_M = 32.0                    # coverage footprints up to 2 x PAD_M are complete from one cell
LIFT_MAX_M = 2.0                # larger rises at a junction are filled pits (priority flood), left as breaks
SIMPLIFY_M = 0.2                # Douglas-Peucker tolerance in the plane
EPOCH = 2020.0
LAKES = os.path.join(bn.DATA, "derived/water-lakes/v1/m06")
BED_CODE = {"cascade": 1, "step-pool": 2, "plane-bed": 3, "pool-riffle": 4, "dune-ripple": 5}


def pav_decreasing(y):
    import snap_lidar
    return snap_lidar.pav_decreasing(y)


def to_wgs84(E, N, H):
    """UTM 12N NAD83(2011) + NAVD88 -> (lat, lon, h) WGS84 ~ ITRF2014 @ 2020.0."""
    from pyproj import Transformer
    utm = Transformer.from_crs("EPSG:6341", "EPSG:6318", always_xy=True)
    lon83, lat83 = utm.transform(E, N)
    g18 = Transformer.from_pipeline(
        "+proj=pipeline +step +proj=unitconvert +xy_in=deg +xy_out=rad "
        "+step +proj=vgridshift +grids=/data/stw/proj/us_noaa_g2018u0.tif +multiplier=1 "
        "+step +proj=unitconvert +xy_in=rad +xy_out=deg")
    n18 = g18.transform(lon83, lat83, np.zeros_like(lon83))[2]
    h83 = H + n18
    it = Transformer.from_crs("EPSG:6319", "EPSG:7912", always_xy=True, only_best=True)
    lon, lat, h, _ = it.transform(lon83, lat83, h83, np.full(len(E), EPOCH))
    return np.asarray(lat), np.asarray(lon), np.asarray(h)


A_WGS, F_WGS = 6378137.0, 1.0 / 298.257223563
E2 = F_WGS * (2 - F_WGS)


def ecef(lat, lon, h):
    p, l = np.radians(lat), np.radians(lon)
    n = A_WGS / np.sqrt(1 - E2 * np.sin(p) ** 2)
    return np.c_[(n + h) * np.cos(p) * np.cos(l), (n + h) * np.cos(p) * np.sin(l), (n * (1 - E2) + h) * np.sin(p)]


def plane_basis():
    p, l = np.radians(ANCHOR[0]), np.radians(ANCHOR[1])
    east = np.array([-np.sin(l), np.cos(l), 0.0])
    up = np.array([np.cos(p) * np.cos(l), np.cos(p) * np.sin(l), np.sin(p)])
    north = np.cross(up, east)
    return ecef(np.array([ANCHOR[0]]), np.array([ANCHOR[1]]), np.array([0.0]))[0], east, north


def to_plane(lat, lon, h):
    a, east, north = plane_basis()
    P = ecef(lat, lon, h) - a
    return P @ east, P @ north


def smooth_line(xy, n=15, step=2.0):
    import snap_lidar as sl
    P, _ = sl.resample(xy, step)
    return sl.moving_average(P, n) if len(P) > 3 else P


def main():
    import geopandas as gpd
    from shapely.geometry import LineString
    os.makedirs(OUT, exist_ok=True)
    g = gpd.read_file(os.path.join(bn.OUT, "reaches.gpkg"), layer="reaches")
    v2 = gpd.read_file(os.path.join(bn.OUT, "v2", "centrelines_v2.gpkg"), layer="centrelines")
    snapped = set()
    for r in v2.itertuples():
        snapped.update(r.rids.split(","))
    wet = g[g.wet_june].copy()
    rid_index = {}
    reaches = []

    def add_reach(rid, r, source):
        rid_index[rid] = len(reaches)
        reaches.append(dict(rid=rid, dn=r.dn or "", source=source, q21_m3s=round(float(r.q21_m3s), 4),
                            width_m=round(float(r.width_m), 3), depth_m=round(float(r.depth_m), 3),
                            velocity_ms=round(float(r.velocity_ms), 3), froude=round(float(r.froude), 3),
                            bed=r.bed, slope=round(float(r.slope), 5)))

    import rasterio
    dem = rasterio.open(os.path.join(bn.OUT, "dem10.tif"))
    demz = dem.read(1).astype(np.float64)

    def dem_at(P):
        r, c = (np.asarray(v, dtype=np.int64) for v in rasterio.transform.rowcol(dem.transform, P[:, 0], P[:, 1], op=np.floor))
        return demz[np.clip(r, 0, demz.shape[0] - 1), np.clip(c, 0, demz.shape[1] - 1)]

    chains = []   # dict(P xy, z orthometric, k reach index per vertex, dn rid of the last reach)
    for r in v2.sort_values("src").itertuples():
        base = r.rids.split(",")[-1]
        add_reach(base, wet.set_index("rid").loc[base] if base in set(wet.rid) else r, "lidar-v2")
        reaches[-1]["rids"] = r.rids
        for rid in r.rids.split(","):
            rid_index[rid] = len(reaches) - 1
        xyz = np.asarray(r.geometry.coords)
        chains.append(dict(P=xyz[:, :2].copy(), z=xyz[:, 2].copy(), k=np.full(len(xyz), rid_index[base]), dn=reaches[-1]["dn"]))
    rest = wet[~wet.rid.isin(snapped)].sort_values(["src", "part"])
    for src, grp in rest.groupby("src", sort=True):
        parts = list(grp.itertuples())
        xy = np.vstack([np.asarray(p.geometry.coords)[:, :2] if k == 0 else np.asarray(p.geometry.coords)[1:, :2]
                        for k, p in enumerate(parts)])
        if len(xy) < 2:
            continue
        P = smooth_line(xy)
        # reach per vertex by cumulative length share
        L = LineString(P)
        s = np.concatenate([[0.0], np.cumsum(np.hypot(*np.diff(P, axis=0).T))])
        knots = np.concatenate([[0.0], np.cumsum([float(p.length_m) for p in parts])]) * (L.length / max(sum(float(p.length_m) for p in parts), 1e-6))
        kk = np.clip(np.searchsorted(knots, s, side="right") - 1, 0, len(parts) - 1)
        for p in parts:
            add_reach(p.rid, p, "d8-v1")
        chains.append(dict(P=P, z=dem_at(P), k=np.array([rid_index[parts[i].rid] for i in kk]), dn=parts[-1].dn or ""))
    # surfaces: downstream chains first; a tributary ends on its receiving chain's line and surface
    reach_chain = {}
    for ci, c in enumerate(chains):
        for ri in set(c["k"].tolist()):
            reach_chain[ri] = ci
    down = [reach_chain.get(rid_index.get(c["dn"], -1), -1) for c in chains]
    depth = {}

    def chain_depth(ci):
        seen = []
        while ci not in depth and ci >= 0 and ci not in seen:
            seen.append(ci)
            ci = down[ci]
        d = depth.get(ci, -1)
        for x in reversed(seen):
            d += 1
            depth[x] = d
        return depth[seen[0]] if seen else depth[ci]

    for ci in range(len(chains)):
        chain_depth(ci)
    junction_lifts, junction_breaks = [], []
    for ci in sorted(range(len(chains)), key=lambda c: (depth[c], c)):
        c = chains[ci]
        z = pav_decreasing(c["z"])
        d = down[ci]
        if d >= 0 and d != ci:
            D = chains[d]
            L = LineString(D["P"])
            from shapely.geometry import Point
            t = L.project(Point(*c["P"][-1]))
            q = L.interpolate(t)
            sd = np.concatenate([[0.0], np.cumsum(np.hypot(*np.diff(D["P"], axis=0).T))])
            zj = float(np.interp(t, sd, D["z"]))
            jd = float(np.hypot(q.x - c["P"][-1][0], q.y - c["P"][-1][1]))
            if os.environ.get("BAKE_DEBUG") and zj - float(z[-1]) > 5:
                print("lift", round(zj - float(z[-1]), 1), "gap_m", round(jd, 1), "chain", ci, "->", d, "end", c["P"][-1].round(), "z_end", round(float(z[-1]), 1), "zj", round(zj, 1), "t", round(t), "of", round(L.length), file=sys.stderr)
            c["P"][-1] = (q.x, q.y)
            lift = max(0.0, zj - float(z[-1]))
            junction_lifts.append(lift)
            if lift <= LIFT_MAX_M:
                z = np.maximum(z, zj)
            else:
                junction_breaks.append(dict(chain=ci, x=float(q.x), y=float(q.y), lift_m=round(lift, 2)))
        c["z"] = z
    lines = []   # (reach index, E, N, H, chain) per reach polyline, deterministic order
    for ci, c in enumerate(chains):
        k = c["k"]
        for ri in sorted(set(k.tolist()), key=lambda x: int(np.nonzero(k == x)[0][0])):
            idx = np.nonzero(k == ri)[0]
            if idx[-1] + 1 < len(k):
                idx = np.r_[idx, idx[-1] + 1]
            if len(idx) < 2:
                continue
            lines.append((ri, c["P"][idx, 0], c["P"][idx, 1], c["z"][idx], ci))
    # datum and plane
    allE = np.concatenate([l[1] for l in lines]); allN = np.concatenate([l[2] for l in lines]); allH = np.concatenate([l[3] for l in lines])
    lat, lon, h = to_wgs84(allE, allN, allH)
    pe, pn = to_plane(lat, lon, h)
    orth = allH
    segs = []
    o = 0
    chk = []
    chainage = {}  # chain -> (running length (m), wave cycles, step cycles) of its plane polyline
    for ri, E, N, H, ci in lines:
        m = len(E)
        e, n, hh = pe[o:o + m], pn[o:o + m], h[o:o + m]
        if not chk or len(chk) < 8 and ri % 97 == 0:
            chk.append(dict(lat=float(lat[o]), lon=float(lon[o]), h=float(h[o]), e=float(e[0]), n=float(n[0])))
        o += m
        ls = LineString(np.c_[e, n, hh]).simplify(SIMPLIFY_M, preserve_topology=False)
        c = np.asarray(ls.coords)
        rr = reaches[ri]
        for a, b in zip(c[:-1], c[1:]):
            ln = float(np.hypot(*(b[:2] - a[:2])))
            if ln < 1e-3:
                continue
            s0, w0, k0 = chainage.get(ci, (0.0, 0.0, 0.0))
            lw = wave_length(rr["depth_m"], rr["froude"])
            ls_ = step_spacing(rr["bed"], rr["slope"], rr["width_m"])
            chainage[ci] = (s0 + ln, w0 + ln / lw, k0 + ln / ls_)
            segs.append((a[0], a[1], b[0], b[1], a[2], b[2], rr["width_m"] / 2, rr["depth_m"],
                         rr["velocity_ms"], rr["froude"], ri, rr["slope"], s0, BED_CODE.get(rr["bed"], 0),
                         w0 % CYCLE_WRAP, k0 % CYCLE_WRAP))
    S = np.array(segs, dtype=np.float64)
    rec = np.zeros((len(S), 16), "<f4")
    rec[:, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 14, 15]] = S[:, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 14, 15]].astype(np.float32)
    for k in (10, 13):
        rec[:, k] = S[:, k].astype("<u4").view("<f4")
    # cell grid
    hw = S[:, 6] + PAD_M
    x0 = np.floor((min(S[:, 0].min(), S[:, 2].min()) - 200) / CELL_M) * CELL_M
    y0 = np.floor((min(S[:, 1].min(), S[:, 3].min()) - 200) / CELL_M) * CELL_M
    cols = int(np.ceil((max(S[:, 0].max(), S[:, 2].max()) + 200 - x0) / CELL_M))
    rows = int(np.ceil((max(S[:, 1].max(), S[:, 3].max()) + 200 - y0) / CELL_M))
    cells = [[] for _ in range(rows * cols)]
    for i, s in enumerate(S):
        c0 = int((min(s[0], s[2]) - hw[i] - x0) // CELL_M); c1 = int((max(s[0], s[2]) + hw[i] - x0) // CELL_M)
        r0 = int((min(s[1], s[3]) - hw[i] - y0) // CELL_M); r1 = int((max(s[1], s[3]) + hw[i] - y0) // CELL_M)
        for r in range(r0, r1 + 1):
            for c in range(c0, c1 + 1):
                cells[r * cols + c].append(i)
    start = np.zeros(rows * cols + 1, "<u4")
    start[1:] = np.cumsum([len(c) for c in cells])
    items = np.array([i for c in cells for i in c], "<u4")
    # mouths: terminal wet reaches ending in a water-lakes body (June raster)
    lj = json.load(open(os.path.join(LAKES, "region.json")))
    body = np.fromfile(os.path.join(LAKES, "body.u8"), np.uint8).reshape(lj["rows"], lj["cols"])
    mouths = []
    last_vertex = {}
    o = 0
    for ri, E, N, H, _ in lines:
        last_vertex[ri] = o + len(E) - 1
        o += len(E)
    for ri, rr in enumerate(reaches):
        if rr["dn"] in rid_index or ri not in last_vertex:
            continue
        j = last_vertex[ri]
        y = int((lj["north"] - lat[j]) / lj["step_deg"]); x = int((lon[j] - lj["west"]) / lj["step_deg"])
        win = body[max(y - 2, 0):y + 3, max(x - 2, 0):x + 3]
        ids = win[win > 0]
        if len(ids):
            mouths.append(dict(reach=ri, lat=float(lat[j]), lon=float(lon[j]), h=float(h[j]),
                               q_m3s=rr["q21_m3s"], body=int(np.bincount(ids).argmax())))
    # The Jordan reaches the lake-level flats as several flood-order paths that each carry the
    # full accumulated flow (seen 2026-12-12: four mouths of 50.76 m3/s within 600 m). Keep one
    # mouth per (body, discharge within 1 %) cluster within 1 km: the first in reach order.
    kept = []
    for m in mouths:
        dup = any(k["body"] == m["body"] and abs(k["q_m3s"] - m["q_m3s"]) <= 0.01 * max(k["q_m3s"], 1e-6)
                  and np.hypot((k["lat"] - m["lat"]) * 111e3, (k["lon"] - m["lon"]) * 84e3) < 1000 for k in kept)
        if not dup:
            kept.append(m)
    dropped_mouths = len(mouths) - len(kept)
    mouths = kept
    for rr in reaches:
        rr["dn_index"] = rid_index.get(rr["dn"], -1)
    files = {"segments.f32": rec.tobytes(), "cell_start.u32": start.tobytes(), "cell_items.u32": items.tobytes()}
    for k, v in files.items():
        open(os.path.join(OUT, k), "wb").write(v)
    from pyproj import Transformer
    gdiff = Transformer.from_pipeline("+proj=pipeline +step +proj=unitconvert +xy_in=deg +xy_out=rad "
                                      "+step +proj=vgridshift +grids=/data/stw/proj/us_noaa_g2018u0.tif +multiplier=1 "
                                      "+step +proj=vgridshift +grids=/data/stw/proj/us_noaa_g2012bu0.tif +multiplier=-1 "
                                      "+step +proj=unitconvert +xy_in=rad +xy_out=deg")
    gd = gdiff.transform(lon[::50], lat[::50], np.zeros(len(lat[::50])))[2]
    meta = dict(format=FORMAT, anchor_lat=ANCHOR[0], anchor_lon=ANCHOR[1], cell_m=CELL_M, pad_m=PAD_M,
                grid=dict(e0=float(x0), n0=float(y0), cols=cols, rows=rows), segments=len(rec), cell_items=len(items),
                bed_codes=BED_CODE, reaches=reaches, mouths=mouths, checkpoints=chk,
                sha256={k: hashlib.sha256(v).hexdigest() for k, v in files.items()},
                provenance=dict(network="derived/water-rivers/v1/reaches.gpkg", snapped="derived/water-rivers/v1/v2/centrelines_v2.gpkg",
                                datum="NAVD88 + GEOID18 -> NAD83(2011), Helmert -> ITRF2014 @2020.0 (as WGS84)",
                                geoid18_minus_geoid12b_m=dict(min=float(gd.min()), max=float(gd.max()), mean=float(gd.mean())),
                                simplify_m=SIMPLIFY_M, duplicate_mouths_dropped=dropped_mouths, v1_surface="dem10.tif along the smoothed line, monotone (PAV), tributaries held at or above the receiving surface",
                                junction_lift_m=dict(junctions=len(junction_lifts), lifted_over_5cm=int(sum(0.05 < x <= LIFT_MAX_M for x in junction_lifts)),
                                                     p99=float(np.percentile(junction_lifts, 99)), breaks_over_lift_max=junction_breaks), discharge="21 June mean (UNVERIFIED regression, README)"))
    json.dump(meta, open(os.path.join(OUT, "rivers.json"), "w"), indent=1, sort_keys=True)
    km = float(np.hypot(S[:, 2] - S[:, 0], S[:, 3] - S[:, 1]).sum() / 1000)
    area = float((np.hypot(S[:, 2] - S[:, 0], S[:, 3] - S[:, 1]) * 2 * S[:, 6]).sum() / 1e6)
    tot = sum(len(v) for v in files.values())
    print(json.dumps(dict(reaches=len(reaches), segments=len(rec), km=round(km, 1), wetted_km2=round(area, 3), grid=[rows, cols],
                          cell_items=len(items), mouths=[(m["reach"], m["body"], m["q_m3s"]) for m in mouths],
                          bytes=tot, geoid_diff=meta["provenance"]["geoid18_minus_geoid12b_m"], sha=meta["sha256"])))


if __name__ == "__main__":
    main()
