"""water-rivers-0003: snap wet centrelines to the 1 m lidar channel (network v2) for the creeks seen
from the owner's Valley View and from Olympus: Big and Little Cottonwood, Bells Canyon, Ferguson
Canyon, Mill B North and South Fork, Broads Fork and their wet tributaries (box BOX below).

Method, per chain (reaches between confluences):
1. Base line: the v1 D8 centreline smoothed by a 30 m moving average and resampled every 2 m
   (stable normals through bends).
2. Cross-sections every 2 m, offsets -R..R m at 1 m along the normal, on the fit DTM (3DEP 1 m:
   2020 QL1, 2023 USFS R4, 2023 Salt Lake County, first valid wins; Gaussian 1.5 m).
3. Viterbi over the sections: cost = height above the section minimum (m) + LAMBDA x (offset
   change between sections)^2 + a weak 0.002 m/m pull toward the base line. The best path is the
   thalweg as a smooth line, robust to single low cells.
4. Line = base + offset x normal, 10 m moving average; tributary ends are moved onto the snapped
   main stem.
5. Water surface: DTM minimum along the line, then the least-squares non-increasing fit
   (pool-adjacent-violators), so the surface never rises downstream (rivers.surface_monotone).

Scoring (`rivers.centerline_err_m`): per-section lowest point on an independent survey (2013
Wasatch L4, 2014 Wasatch L5, 2018 Central QL1; 1 m), never a fit survey, within +-40 m; distance from the
line. Reported for v1 and v2 lines on the same sections.

Run: nice -n 19 /data/stw/tools/venv-rivers/bin/python -I snap_lidar.py [--lam 0.05] [--R 30]
"""
import argparse
import json
import os
import sys
import time

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import build_network as bn  # noqa: E402

DATA = bn.DATA
OUT = bn.OUT
BOX = (430000.0, 4485000.0, 447500.0, 4500000.0)   # UTM 12N: BCC to Mill D, LCC to Alta, Bells, Ferguson
L1M = os.path.join(DATA, "raw/usgs_3dep_1m")
REMOTE = "/vsicurl/https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/1m/Projects/{p}/TIFF/USGS_1M_12_{t}_{p}.tif"
R1 = "/vsicurl/https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/1m/Projects/{p}/TIFF/USGS_one_meter_{t}_{p}.tif"
FIT = [  # in priority order; remote tiles are read by window over HTTP (nothing stored)
    os.path.join(L1M, "USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20.tif"),
    os.path.join(L1M, "USGS_1M_12_x44y450_UT_StatewideNCentral_2020_A20.tif"),
    REMOTE.format(p="UT_StatewideNCentral_2020_A20", t="x43y449"),
    REMOTE.format(p="UT_StatewideNCentral_2020_A20", t="x44y449"),
    REMOTE.format(p="UT_StatewideNCentral_2020_A20", t="x44y451"),
    REMOTE.format(p="NV_USFSR4_D23", t="x43y450"),
    REMOTE.format(p="NV_USFSR4_D23", t="x44y450"),
    REMOTE.format(p="NV_USFSR4_D23", t="x44y451"),
    REMOTE.format(p="NV_USFSR4_D23", t="x43y449"),
    REMOTE.format(p="NV_USFSR4_D23", t="x44y449"),
    os.path.join(L1M, "USGS_1M_12_x43y450_UT_2023SaltLakeCo_C24.tif"),
    REMOTE.format(p="UT_2023SaltLakeCo_C24", t="x43y449"),
    os.path.join(L1M, "USGS_1M_12_x43y451_UT_2023SaltLakeCo_C24.tif"),
]
CHECK = [  # independent surveys (2013 to 2018), never in FIT
    os.path.join(L1M, "USGS_one_meter_x43y450_UT_Wasatch_L4_2013.tif"),
    R1.format(p="UT_Central_QL1_B1_2018", t="x43y449"),
    R1.format(p="UT_Central_QL1_B1_2018", t="x44y449"),
    R1.format(p="UT_Central_QL1_B1_2018", t="x44y450"),
    R1.format(p="UT_Wasatch_L5_2014", t="x43y449"),
]
STEP = 2.0
FLAT_M = 0.15
JOIN_M = 40.0


def log(*a):
    print(time.strftime("%H:%M:%S"), *a, flush=True)


class Lidar:
    """Mosaic reader: window [x0, x1) x [y0, y1) at 1 m on the integer-metre grid, first source wins."""

    def __init__(self, paths):
        import rasterio
        self.src = []
        env = rasterio.Env(GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR", GDAL_HTTP_MAX_RETRY=4, VSI_CACHE=True)
        env.__enter__()
        for p in paths:
            try:
                s = rasterio.open(p)
                self.src.append(s)
            except Exception as e:
                log("skip source", p, e)

    def read(self, x0, y0, x1, y1):
        from rasterio.windows import from_bounds
        x0, y0, x1, y1 = np.floor(x0), np.floor(y0), np.ceil(x1), np.ceil(y1)
        W, H = int(x1 - x0), int(y1 - y0)
        out = np.full((H, W), np.nan, np.float32)
        for s in self.src:
            b = s.bounds
            if b.left >= x1 or b.right <= x0 or b.bottom >= y1 or b.top <= y0:
                continue
            if np.isfinite(out).all():
                break
            win = from_bounds(x0, y0, x1, y1, s.transform)
            a = s.read(1, window=win, boundless=True, fill_value=s.nodata if s.nodata is not None else -9999,
                       out_shape=(H, W)).astype(np.float32)
            a[(a == s.nodata) | (a < -1000)] = np.nan
            m = np.isnan(out) & np.isfinite(a)
            out[m] = a[m]
        return out, x0, y1


def smooth_dtm(z):
    from scipy import ndimage
    v = np.isfinite(z)
    zf = np.where(v, z, 0.0)
    num = ndimage.gaussian_filter(zf, 1.5)
    den = ndimage.gaussian_filter(v.astype(np.float32), 1.5)
    out = np.where(den > 0.3, num / np.maximum(den, 1e-6), np.nan)
    return out.astype(np.float32)


def resample(P, step):
    seg = np.hypot(*np.diff(P, axis=0).T)
    cum = np.concatenate([[0.0], np.cumsum(seg)])
    if cum[-1] < step:
        return P[[0, -1]], cum[[0, -1]]
    t = np.arange(0.0, cum[-1], step)
    t = np.append(t, cum[-1])
    return np.c_[np.interp(t, cum, P[:, 0]), np.interp(t, cum, P[:, 1])], t


def moving_average(P, n):
    if len(P) < 3 or n < 2:
        return P
    k = np.ones(n) / n
    pad = n // 2
    Q = np.vstack([np.repeat(P[:1], pad, 0), P, np.repeat(P[-1:], pad, 0)])
    out = np.c_[np.convolve(Q[:, 0], k, "valid"), np.convolve(Q[:, 1], k, "valid")][: len(P)]
    out[0], out[-1] = P[0], P[-1]        # keep the junctions
    return out


def normals(P):
    T = np.gradient(P, axis=0)
    T /= np.maximum(np.hypot(T[:, 0], T[:, 1]), 1e-9)[:, None]
    return np.c_[-T[:, 1], T[:, 0]]


def sample(z, x0, y1, X, Y):
    c = np.floor(X - x0).astype(int)
    r = np.floor(y1 - Y).astype(int)
    ok = (c >= 0) & (r >= 0) & (c < z.shape[1]) & (r < z.shape[0])
    out = np.full(X.shape, np.nan, np.float32)
    out[ok] = z[r[ok], c[ok]]
    return out


def kink_count(P, deg=30.0):
    """Turns sharper than `deg` between successive STEP segments (visible kinks close up)."""
    d = np.diff(P, axis=0)
    h = np.arctan2(d[:, 1], d[:, 0])
    t = np.abs((np.diff(h) + np.pi) % (2 * np.pi) - np.pi)
    return int((t > np.radians(deg)).sum())


def tube_smooth(S, tube_m, sigma_m, iters=30):
    """Smooth the snapped path while keeping every point within `tube_m` of it (half the wetted
    width times a factor): Gaussian smoothing then projection back into the tube, repeated. The
    snapped path is in the lidar trough, so the result stays in the trough; ends move freely
    (junction ends are re-attached afterwards)."""
    from scipy import ndimage
    tube = max(float(tube_m), 0.5)
    T = S.copy()
    for _ in range(iters):
        T = np.c_[ndimage.gaussian_filter1d(T[:, 0], sigma_m / STEP, mode="nearest"),
                  ndimage.gaussian_filter1d(T[:, 1], sigma_m / STEP, mode="nearest")]
        D = T - S
        r = np.hypot(D[:, 0], D[:, 1])
        k = r > tube
        T[k] = S[k] + D[k] * (tube / r[k])[:, None]
    return T


def viterbi(U, lam):
    """U: (N stations, K offsets) unary cost; quadratic pairwise lam (dk)^2. Returns best offset index."""
    N, K = U.shape
    k = np.arange(K)
    pair = lam * (k[:, None] - k[None, :]) ** 2
    acc = U[0].copy()
    back = np.zeros((N, K), np.int32)
    for i in range(1, N):
        tot = acc[:, None] + pair          # from (rows) to (cols)
        back[i] = np.argmin(tot, axis=0)
        acc = tot[back[i], k] + U[i]
    path = np.empty(N, np.int32)
    path[-1] = int(np.argmin(acc))
    for i in range(N - 1, 0, -1):
        path[i - 1] = back[i, path[i]]
    return path


def pav_decreasing(y):
    """Least-squares non-increasing fit (pool adjacent violators)."""
    vals, wts, lens = [], [], []
    for v in y:
        vals.append(float(v)); wts.append(1.0); lens.append(1)
        while len(vals) > 1 and vals[-2] < vals[-1]:
            w = wts[-2] + wts[-1]
            v2 = (vals[-2] * wts[-2] + vals[-1] * wts[-1]) / w
            l2 = lens[-2] + lens[-1]
            vals.pop(); wts.pop(); lens.pop()
            vals[-1], wts[-1], lens[-1] = v2, w, l2
    return np.repeat(vals, lens)


def detrend(Z, offs):
    """Remove each section's least-squares line: a section that crosses a steep channel at an angle
    tilts linearly, and its raw minimum slides to the downstream end (seen in cascades, 2026-12-12)."""
    o = offs - offs.mean()
    m = np.nanmean(Z, axis=1, keepdims=True)
    b = np.nansum((Z - m) * o[None, :], axis=1, keepdims=True) / (o ** 2).sum()
    return Z - m - b * o[None, :]


def section_argmin(zs, x0, y1, P, N, R=40.0, dt=False):
    """Offset (m) of the lowest point within +-R across each station (after removing the section's
    linear trend when dt); NaN where the survey has no data or the minimum sits on the search edge."""
    offs = np.arange(-R, R + 0.5, 1.0)
    X = P[:, 0:1] + offs[None, :] * N[:, 0:1]
    Y = P[:, 1:2] + offs[None, :] * N[:, 1:2]
    Z = sample(zs, x0, y1, X, Y)
    if dt:
        Z = detrend(Z, offs)
    out = np.full(len(P), np.nan)
    ok = np.isfinite(Z).all(axis=1)
    k = np.argmin(np.where(np.isfinite(Z), Z, np.inf), axis=1)
    ok &= (k > 0) & (k < len(offs) - 1)
    out[ok] = offs[k[ok]]
    return X[np.arange(len(P)), np.clip(k, 0, len(offs) - 1)], Y[np.arange(len(P)), np.clip(k, 0, len(offs) - 1)], ok


def dist_to_line(px, py, line_xy):
    from shapely.geometry import LineString, Point
    L = LineString(line_xy)
    return np.array([L.distance(Point(x, y)) for x, y in zip(px, py)])


def main():
    import geopandas as gpd
    from shapely.geometry import LineString
    ap = argparse.ArgumentParser()
    ap.add_argument("--lam", type=float, default=0.01)
    ap.add_argument("--R", type=float, default=30.0)
    ap.add_argument("--detrend", type=int, default=0)
    ap.add_argument("--tube", type=float, default=0.0, help="max offset from the snapped path, x wetted width (0: 10 m moving average)")
    ap.add_argument("--sigma", type=float, default=6.0, help="tube smoothing Gaussian sigma (m)")
    ap.add_argument("--ma", type=int, default=11, help="final moving average (points of STEP m)")
    ap.add_argument("--out", default=os.path.join(OUT, "v2"))
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    g = gpd.read_file(os.path.join(OUT, "reaches.gpkg"), layer="reaches")
    x0b, y0b, x1b, y1b = BOX
    sel = g[g.wet_june & ~g.external].cx[x0b:x1b, y0b:y1b].copy()
    chains = {}
    for r in sel.sort_values(["src", "part"]).itertuples():
        chains.setdefault(r.src, []).append(r)
    log("chains", len(chains), "reaches", len(sel), "km", round(sel.length_m.sum() / 1000, 1))
    fit, chk = Lidar(FIT), Lidar(CHECK)
    res_lines, scores = {}, {"v1": [], "v2": [], "v2_fit_survey": [], "width_ratio": [], "v1_dt": [], "v2_dt": []}
    per_chain = []
    kinks = [0, 0, 0.0, 0, 0]
    for src, parts in chains.items():
        P = np.vstack([np.asarray(p.geometry.coords)[:, :2] if k == 0 else np.asarray(p.geometry.coords)[1:, :2]
                       for k, p in enumerate(parts)])
        if len(P) < 3:
            continue
        v1_line = P.copy()
        B, _ = resample(P, STEP)
        B = moving_average(B, int(30 / STEP))
        B, _ = resample(B, STEP)
        if len(B) < 5:
            continue
        N = normals(B)
        pad = a.R + 45
        zr, wx0, wy1 = fit.read(B[:, 0].min() - pad, B[:, 1].min() - pad, B[:, 0].max() + pad, B[:, 1].max() + pad)
        zs = smooth_dtm(zr)
        offs = np.arange(-a.R, a.R + 0.5, 1.0)
        X = B[:, 0:1] + offs[None, :] * N[:, 0:1]
        Y = B[:, 1:2] + offs[None, :] * N[:, 1:2]
        Z = sample(zs, wx0, wy1, X, Y)
        have = np.isfinite(Z).mean(axis=1) > 0.9
        if have.mean() < 0.8:
            log("chain", src, "lidar coverage", round(float(have.mean()), 2), "skipped")
            continue
        Zf = np.where(np.isfinite(Z), Z, np.nanmax(Z[np.isfinite(Z)]))
        if a.detrend:
            Zf = detrend(Zf, offs)
        U = Zf - Zf.min(axis=1, keepdims=True) + 0.002 * np.abs(offs)[None, :]
        path = viterbi(U, a.lam)
        S = B + offs[path][:, None] * N
        raw = S.copy()
        if a.tube > 0:
            S = tube_smooth(S, a.tube * parts[-1].width_m, a.sigma)
        S = moving_average(S, a.ma)
        kinks[0] += kink_count(raw); kinks[1] += kink_count(S); kinks[2] += len(S) * STEP / 1000
        kinks[3] += kink_count(resample(raw, 10.0)[0], 45.0); kinks[4] += kink_count(resample(S, 10.0)[0], 45.0)
        zline = sample(zs, wx0, wy1, S[:, 0], S[:, 1])
        okz = np.isfinite(zline)
        zline = np.interp(np.arange(len(S)), np.nonzero(okz)[0], zline[okz])
        rises = int((np.diff(zline) > 0.5).sum())
        zsurf = pav_decreasing(zline)
        res_lines[src] = (S, zsurf, parts)
        # scoring against the independent survey
        cr, cx0, cy1 = chk.read(B[:, 0].min() - 50, B[:, 1].min() - 50, B[:, 0].max() + 50, B[:, 1].max() + 50)
        if np.isfinite(cr).mean() > 0.05:
            cz = smooth_dtm(cr)
            Nn = normals(S)
            for dt, sfx in ((True, "_dt"), (False, "")):
                px, py, okd = section_argmin(cz, cx0, cy1, S, Nn, dt=dt)
                if okd.sum() > 20:
                    scores["v2" + sfx] += dist_to_line(px[okd], py[okd], S).tolist()
                    scores["v1" + sfx] += dist_to_line(px[okd], py[okd], v1_line).tolist()
            px, py, ok = section_argmin(cz, cx0, cy1, S, Nn)
            if ok.sum() > 20:
                d2 = dist_to_line(px[ok], py[ok], S)
                d1 = dist_to_line(px[ok], py[ok], v1_line)
                per_chain.append(dict(src=int(src), points=int(ok.sum()), rises=rises, v1_median=float(np.median(d1)), v2_median=float(np.median(d2)),
                                      v2_p90=float(np.percentile(d2, 90)), bed=parts[-1].bed, slope=float(parts[-1].slope),
                                      q=float(parts[-1].q21_m3s)))
        # lidar trough width: the near-flat water surface (bare-earth DTMs carry the water surface at survey
        # time, mostly autumn low flow) around the line, |z - zline| <= FLAT_M, walking out from the line
        ow = np.arange(-25.0, 25.5, 0.5)
        Ns = normals(S)
        Zw = sample(zr, wx0, wy1, S[:, 0:1] + ow[None, :] * Ns[:, 0:1], S[:, 1:2] + ow[None, :] * Ns[:, 1:2])
        c = len(ow) // 2
        with np.errstate(all="ignore"):
            zc = np.nanmin(Zw[:, c - 2:c + 3], axis=1, keepdims=True)
        flat = np.abs(Zw - zc) <= FLAT_M
        left = np.argmin(flat[:, c::-1], axis=1)
        right = np.argmin(flat[:, c:], axis=1)
        wl = (left + right) * 0.5
        okw = np.isfinite(Zw).all(axis=1) & (left > 0) & (right > 0) & flat[:, ::-1][:, c:].any(axis=1)
        if okw.sum() > 20:
            scores["width_ratio"].append(float(np.median(wl[okw]) / parts[-1].width_m))
        fx, fy, fok = section_argmin(zs, wx0, wy1, S, normals(S))
        if fok.sum() > 20:
            scores["v2_fit_survey"] += dist_to_line(fx[fok], fy[fok], S).tolist()
    # junctions: move each chain's downstream end onto its receiving chain
    rid2src = {r.rid: r.src for r in g.itertuples()}
    from shapely.geometry import Point
    for src, (S, zs_, parts) in res_lines.items():
        dn = parts[-1].dn
        t = rid2src.get(dn)
        if t in res_lines:
            L = LineString(res_lines[t][0])
            p = L.interpolate(L.project(Point(*S[-1])))
            # spread the move over the last JOIN_M so the tributary bends into the junction
            # instead of ending in a straight jump (seen in the 0002 close-ups)
            dist_end = np.concatenate([np.cumsum(np.hypot(*np.diff(S[::-1], axis=0).T))[::-1], [0.0]])
            w = np.clip(1.0 - dist_end / JOIN_M, 0.0, 1.0)[:, None]
            S += w * (np.array([p.x, p.y]) - S[-1])
    # write v2: snapped chains replace their reaches (one feature per chain, 3D: z = water surface)
    rows = []
    for src, (S, zsurf, parts) in res_lines.items():
        base = parts[-1]
        rows.append(dict(src=int(src), rids=",".join(p.rid for p in parts), dn=base.dn, area_km2=base.area_km2,
                         q21_m3s=base.q21_m3s, width_m=base.width_m, depth_m=base.depth_m, velocity_ms=base.velocity_ms,
                         froude=base.froude, bed=base.bed, slope=base.slope,
                         geometry=LineString(np.c_[S, zsurf])))
    out = gpd.GeoDataFrame(rows, crs=bn.CRS)
    out.to_file(os.path.join(a.out, "centrelines_v2.gpkg"), layer="centrelines", driver="GPKG")

    def stats(v):
        v = np.asarray(v)
        return dict(points=int(len(v)), median_m=float(np.median(v)), p90_m=float(np.percentile(v, 90)),
                    within_2m=float((v <= 2).mean())) if len(v) else None
    m = dict(lam=a.lam, R=a.R, detrend=a.detrend, tube=a.tube, sigma=a.sigma,
             kinks_per_km=dict(viterbi=kinks[0] / kinks[2], smoothed=kinks[1] / kinks[2],
                               viterbi_10m45=kinks[3] / kinks[2], smoothed_10m45=kinks[4] / kinks[2]), ma=a.ma, chains=len(res_lines), km=float(sum(LineString(S).length for S, _, _ in res_lines.values()) / 1000),
             check_survey={k: stats(v) for k, v in scores.items() if k != "width_ratio"},
             width_lidar_over_hg=dict(chains=len(scores["width_ratio"]), median=float(np.median(scores["width_ratio"])),
                                      p10=float(np.percentile(scores["width_ratio"], 10)),
                                      p90=float(np.percentile(scores["width_ratio"], 90))),
             per_chain=per_chain)
    json.dump(m, open(os.path.join(a.out, f"snap_metrics_lam{a.lam}_R{int(a.R)}_dt{a.detrend}_tube{a.tube}_s{a.sigma}_ma{a.ma}.json"), "w"), indent=1)
    log(json.dumps(m["check_survey"]), json.dumps(m["width_lidar_over_hg"]))


if __name__ == "__main__":
    main()
