"""ecology-0009: distrust LANDFIRE BpS under the city where it lies outside its natural envelope.

LANDFIRE BpS Remap is a potential map, but under developed land it partly reads present
vegetation: Gambel oak (BpS 1098) covers 28.9 km^2 below 1,400 m, 80% of it under NLCD
developed classes, where research 03 puts grass and sagebrush. README rule 2 (Un-humaning):
where BpS does not carry a believable natural class under developed or cultivated land, the
community comes from the environment.

Hypothesis tested: BpS reads present woody cover (street trees, yards, Russian olive in the
Jordan wetlands) as a woody natural community. So the test is applied to woody communities
(trees and tall shrubs: groupveg Hardwood, Conifer, Hardwood-Conifer, Riparian, plus the Gambel
oak, mountain mahogany and foothill shrubland models). Non-woody communities (sagebrush,
greasewood, grassland) are kept: present canopy cannot create them, and their natural lower
range was removed by development (truncation, measured: sagebrush is 47 to 70% of the natural
land in every 20 m band from 1,360 to 1,540 m, but only 196 of its 802 km^2 are still natural),
so an envelope fitted on surviving natural pixels would wrongly reject them. The two-sided
all-feature envelope is still computed for every community and reported as a diagnostic.

Method (BpS 30 m grid, EPSG:5070):
1. Environment from USGS 3DEP 1/3" bare earth (aoi/elev.tif): elevation, heat load index
   (McCune and Keon 2002 eq. 3, aspect corrected for Albers grid convergence), topographic
   wetness ln(a / tan b) (Beven and Kirkby 1979, D8 on the priority-flood filled DEM), relative
   elevation at about 300 m (TPI) and distance to a channel (D8 catchment >= 2 km^2).
2. Natural evidence: NLCD 2021 not developed (21-24), cultivated (81-82) or water (11), with
   under 10% developed or cultivated within 255 m (17 x 17 px), so park and cemetery trees do
   not count. Upland woody communities also exclude NLCD wetlands (90, 95) from evidence: oak,
   maple, conifers and mahogany are upland plants, and BpS puts 5.4 km^2 of oak on lake-margin
   wetland at 1,283 m, which is the same misreading (invasive Russian olive and tamarisk).
3. Envelope (lower tails only, the direction the hypothesis predicts):
     upland woody: elevation >= L_c = quantile q of its natural evidence
     riparian:     distance to channel <= D_c = quantile 1 - q of its natural evidence
   q = 1% (0.5% and 2.5% reported). Communities with fewer than MIN_NAT evidence pixels get no
   envelope and are not tested. False-alarm baseline = q (share of evidence pixels outside).
4. Tested pixels: developed or cultivated land, plus NLCD wetland for upland woody communities.
5. Refill: a flagged pixel gets the community the surrounding map gives it, from donor pixels
   (every valid pixel not flagged, developed or not) within R_PX: weight = Gaussian distance
   (sigma SIG_PX) x exp(-d_env^2 / 2) in feature units SCALE, over communities allowed at the
   pixel (woody ones only if the pixel lies inside their envelope). No donor within R_PX:
   nearest natural pixels in feature space (k = 25). Validated by hiding natural 1 km discs and
   refilling them the same way (accuracy against the hidden BpS).

Pure function of the input rasters; the validation's disc choice uses a fixed seed.

Usage (pod): STW_DATA=/workspace/stw /workspace/venv-pipe/bin/python -I bps_envelope.py [--figures]
Outputs under $STW_DATA/derived/ecology/envelope/: cls30_unhumaned.npy (community ids, int16,
aoi/bps.tif grid), cls30_bps.npy, flags.npy, report.json, figures/.
"""
import argparse
import csv
import glob
import json
import sys
import time
from pathlib import Path

import numpy as np
import rasterio
from pyproj import Transformer
from scipy import ndimage

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import DERIVED, ECO_RAW, TABLES  # noqa: E402

OUT = DERIVED / "envelope"
WATER, NODATA = 1022, 1023
DEV = (21, 22, 23, 24)
CULT = (81, 82)
WET = (90, 95)
FEATS = ["elev_m", "heat_load", "twi", "tpi300_m", "dist_channel_m"]
SCALE = np.array([40.0, 0.1, 2.0, 15.0, 150.0])  # feature units of the refill similarity
Q = 0.01
MIN_NAT = 200          # evidence pixels (0.18 km^2) needed to trust an envelope
CHANNEL_KM2 = 2.0
R_PX = 50              # 1.5 km search radius for the refill vote
SIG_PX = 17.0          # 500 m Gaussian
STANDPOINT = (40.701214, -111.858794)
WOODY_SHRUB_NAMES = ("Gambel Oak", "Mountain Mahogany", "Foothill Shrubland")


def log(*a):
    print(time.strftime("%H:%M:%S"), *a, flush=True)


def communities():
    """id -> (name, kind) with kind 'upland_woody', 'riparian' or 'other'."""
    out = {}
    for i, r in enumerate(csv.DictReader(open(TABLES / "communities.csv", newline=""))):
        g, n = r["groupveg"], r["name"]
        if g == "Riparian":
            k = "riparian"
        elif g in ("Hardwood", "Conifer", "Hardwood-Conifer") or any(s in n for s in WOODY_SHRUB_NAMES):
            k = "upland_woody"
        else:
            k = "other"
        out[i] = (n, k)
    return out


def bps_lut():
    lut = {11: WATER}
    for r in csv.DictReader(open(TABLES / "community_ids.csv", newline="")):
        for v in r["raster_values"].split(";"):
            lut[int(v)] = int(r["id"])
    return lut


def load():
    with rasterio.open(DERIVED / "aoi" / "bps.tif") as s:
        raw = s.read(1)
        tr, crs = s.transform, s.crs
    with rasterio.open(DERIVED / "aoi" / "nlcd.tif") as s:
        nlcd = s.read(1)
    with rasterio.open(DERIVED / "aoi" / "elev.tif") as s:
        elev = s.read(1).astype(np.float64)
        assert s.transform == tr
    mukey = None
    if (DERIVED / "aoi" / "mukey.tif").exists():
        with rasterio.open(DERIVED / "aoi" / "mukey.tif") as s:
            mukey = s.read(1)
    cls = np.full(raw.shape, NODATA, np.int32)
    for v, c in bps_lut().items():
        cls[raw == v] = c
    elev[elev < -1000] = np.nan
    return cls, nlcd, elev, mukey, tr, crs


def latlon(tr, crs, shape):
    H, W = shape
    rr, cc = np.mgrid[0:H, 0:W]
    x = tr.c + (cc + 0.5) * tr.a
    y = tr.f + (rr + 0.5) * tr.e
    t = Transformer.from_crs(crs, "EPSG:4326", always_xy=True)
    lon, lat = t.transform(x, y)
    return lat, lon, x, y


def flow_acc(h):
    """D8 flow accumulation (cells) on the priority-flood filled DEM."""
    import heapq

    import numba

    @numba.njit(cache=False)
    def run(h):
        ny, nx = h.shape
        f = h.copy()
        closed = np.zeros((ny, nx), np.bool_)
        heap = [(np.float64(0.0), np.int64(0))]
        heap.pop()
        for y in range(ny):
            for x in range(nx):
                if y == 0 or x == 0 or y == ny - 1 or x == nx - 1:
                    closed[y, x] = True
                    heapq.heappush(heap, (f[y, x], np.int64(y * nx + x)))
        while len(heap) > 0:
            hc, c = heapq.heappop(heap)
            cy, cx = c // nx, c % nx
            for dy in (-1, 0, 1):
                for dx in (-1, 0, 1):
                    if dy == 0 and dx == 0:
                        continue
                    yy, xx = cy + dy, cx + dx
                    if yy < 0 or xx < 0 or yy >= ny or xx >= nx or closed[yy, xx]:
                        continue
                    closed[yy, xx] = True
                    if f[yy, xx] <= hc:
                        f[yy, xx] = hc + 1e-6
                    heapq.heappush(heap, (f[yy, xx], np.int64(yy * nx + xx)))
        rec = np.full(ny * nx, -1, np.int64)
        for y in range(1, ny - 1):
            for x in range(1, nx - 1):
                best, bi = 0.0, -1
                for dy in (-1, 0, 1):
                    for dx in (-1, 0, 1):
                        if dy == 0 and dx == 0:
                            continue
                        dist = 1.4142135623730951 if dy != 0 and dx != 0 else 1.0
                        g = (f[y, x] - f[y + dy, x + dx]) / dist
                        if g > best:
                            best, bi = g, (y + dy) * nx + x + dx
                rec[y * nx + x] = bi
        order = np.argsort(-f.ravel(), kind="mergesort")
        acc = np.ones(ny * nx, np.float64)
        for c in order:
            r = rec[c]
            if r >= 0:
                acc[r] += acc[c]
        return acc

    return run(h).reshape(h.shape)


def features(elev, lat, lon, x, y):
    h = np.where(np.isnan(elev), np.nanmean(elev), elev)
    hs = ndimage.gaussian_filter(h, 1.0)
    gx = np.gradient(hs, axis=1) / 30.0    # towards grid east
    gy = -np.gradient(hs, axis=0) / 30.0   # towards grid north (rows run south)
    t = Transformer.from_crs("EPSG:4326", "EPSG:5070", always_xy=True)
    xn, yn = t.transform(lon, lat + 0.01)
    conv = np.arctan2(xn - x, yn - y)      # true north, clockwise from grid north
    ca, sa = np.cos(conv), np.sin(conv)
    ge, gn = gx * ca - gy * sa, gx * sa + gy * ca
    slope = np.arctan(np.hypot(ge, gn))
    aspect = np.degrees(np.arctan2(-ge, -gn)) % 360.0
    L, S = np.radians(lat), slope
    A = np.radians(np.abs(180.0 - np.abs(aspect - 225.0)))
    hli = np.exp(-1.467 + 1.582 * np.cos(L) * np.cos(S) - 1.5 * np.cos(A) * np.sin(S) * np.sin(L)
                 - 0.262 * np.sin(L) * np.sin(S) + 0.607 * np.sin(A) * np.sin(S))
    acc = flow_acc(hs)
    twi = np.log(acc * 30.0 / np.maximum(np.tan(slope), 1e-3))
    tpi = h - ndimage.gaussian_filter(h, 10.0)
    chan = acc * 9e-4 >= CHANNEL_KM2
    dist = ndimage.distance_transform_edt(~chan) * 30.0
    return np.stack([h, hli, twi, tpi, dist]).astype(np.float32)


def masks(cls, nlcd):
    human = np.isin(nlcd, DEV + CULT)
    share = ndimage.uniform_filter(human.astype(np.float32), 17, mode="nearest")
    valid = (cls != NODATA) & (cls != WATER) & (nlcd != 0)
    natural = valid & ~human & (nlcd != 11) & (share < 0.10)
    return human & valid, natural, np.isin(nlcd, WET) & valid


def fit(cls, z, natural, wet, kinds, q):
    """Envelopes: {id: (kind, feature index, 'min'|'max', limit, n evidence)}."""
    env = {}
    for c, (_, k) in kinds.items():
        if k == "upland_woody":
            m = natural & ~wet & (cls == c)
            if m.sum() >= MIN_NAT:
                env[c] = (k, 0, "min", float(np.quantile(z[0][m], q)), int(m.sum()))
        elif k == "riparian":
            m = natural & (cls == c)
            if m.sum() >= MIN_NAT:
                env[c] = (k, 4, "max", float(np.quantile(z[4][m], 1 - q)), int(m.sum()))
    return env


def allowed(c, zcol, env):
    if c not in env:
        return np.ones(zcol.shape[1], bool)
    _, f, side, lim, _ = env[c]
    return zcol[f] >= lim if side == "min" else zcol[f] <= lim


def flag(cls, z, env, human, wet):
    fl = np.zeros(cls.shape, bool)
    for c, (k, f, side, lim, _) in env.items():
        m = (human | (wet if k == "upland_woody" else False)) & (cls == c)
        v = z[f][m]
        fl[m] = v < lim if side == "min" else v > lim
    return fl


def refill(cls, z, env, target, donor, natural, ids, scale=None):
    """Community for each target pixel from donors around it (module doc, step 5)."""
    scale = SCALE if scale is None else scale
    H, W = cls.shape
    col = {c: k for k, c in enumerate(ids)}
    tr_, tc_ = np.nonzero(target)
    zt = z[:, tr_, tc_]
    ok = np.stack([allowed(c, zt, env) for c in ids])
    zs = z / scale[:, None, None]
    out = np.full(len(tr_), NODATA, np.int32)
    how = np.zeros(len(tr_), np.int8)
    dk_full = np.full(cls.shape, -1, np.int32)
    for c, k in col.items():
        dk_full[(cls == c) & donor] = k
    B = 64
    blk = (tr_ // B) * 100000 + tc_ // B
    order = np.argsort(blk, kind="stable")
    starts = np.r_[0, np.flatnonzero(np.diff(blk[order])) + 1, len(order)]
    for s0, s1 in zip(starts[:-1], starts[1:]):
        idx = order[s0:s1]
        br, bc = tr_[idx[0]] // B * B, tc_[idx[0]] // B * B
        r0, r1 = max(br - R_PX, 0), min(br + B + R_PX, H)
        c0, c1 = max(bc - R_PX, 0), min(bc + B + R_PX, W)
        dr, dc = np.nonzero(dk_full[r0:r1, c0:c1] >= 0)
        if len(dr) == 0:
            continue
        dr, dc = dr + r0, dc + c0
        if len(dr) > 8000:  # deterministic thinning keeps the vote cheap
            st = int(np.ceil(len(dr) / 8000))
            dr, dc = dr[::st], dc[::st]
        dk = dk_full[dr, dc]
        dz = zs[:, dr, dc]
        onehot = np.zeros((len(dr), len(ids)))
        onehot[np.arange(len(dr)), dk] = 1.0
        for t in np.array_split(idx, max(1, len(idx) // 256)):
            d2 = (tr_[t][:, None] - dr[None]) ** 2 + (tc_[t][:, None] - dc[None]) ** 2
            e2 = ((zs[:, tr_[t], tc_[t]][:, :, None] - dz[:, None, :]) ** 2).sum(axis=0)
            w = np.exp(-d2 / (2 * SIG_PX ** 2) - 0.5 * e2) * (d2 <= R_PX ** 2)
            votes = (w @ onehot) * ok[:, t].T
            has = votes.max(axis=1) > 1e-12
            out[t[has]] = np.array(ids)[votes[has].argmax(axis=1)]
            how[t[has]] = 1
    miss = np.flatnonzero(out == NODATA)
    if len(miss):
        from sklearn.neighbors import NearestNeighbors
        nr, nc = np.nonzero(natural & (dk_full >= 0))
        nk = dk_full[nr, nc]
        nn = NearestNeighbors(n_neighbors=25).fit((z[:, nr, nc] / SCALE[:, None]).T)
        _, ind = nn.kneighbors((zt[:, miss] / SCALE[:, None]).T)
        for a, m in enumerate(miss):
            v = np.bincount(nk[ind[a]], minlength=len(ids)) * ok[:, m]
            if v.max() > 0:
                out[m] = ids[int(v.argmax())]
                how[m] = 2
    return out, how, (tr_, tc_)


def validate(cls, z, env, natural, valid, ids, n_discs=300, seed=9):
    """Hide natural 1 km discs (radius 17 px) and refill them; accuracy vs the hidden BpS."""
    rng = np.random.default_rng(seed)
    cand = np.argwhere(natural)
    hide = np.zeros(cls.shape, bool)
    yy, xx = np.mgrid[-17:18, -17:18]
    disc = yy ** 2 + xx ** 2 <= 17 ** 2
    for r, c in cand[rng.choice(len(cand), n_discs, replace=False)]:
        r0, c0 = r - 17, c - 17
        if r0 < 0 or c0 < 0 or r0 + 35 > cls.shape[0] or c0 + 35 > cls.shape[1]:
            continue
        hide[r0:r0 + 35, c0:c0 + 35] |= disc
    target = hide & natural & np.isin(cls, ids)
    donor = valid & ~hide
    pred, _, (tr_, tc_) = refill(cls, z, env, target, donor, natural & ~hide, ids)
    pred0, _, _ = refill(cls, z, env, target, donor, natural & ~hide, ids, scale=np.full(len(SCALE), 1e9))
    truth = cls[tr_, tc_]
    return {"pixels": int(target.sum()), "discs": n_discs, "acc_joint": round(float((pred == truth).mean()), 4),
            "acc_spatial_only": round(float((pred0 == truth).mean()), 4)}


def soils():
    """mukey -> (pct, ecosite id, ecosite name, drainage) of its largest component with an ecosite."""
    rows, cols = [], None
    for f in sorted(glob.glob(str(ECO_RAW / "sda" / "components_*.json"))):
        t = json.loads(Path(f).read_text()).get("Table")
        if t:
            cols = t[0]
            rows += t[1:]
    ci = {c: i for i, c in enumerate(cols)}
    best = {}
    for r in rows:
        if not r[ci["ecoclassid"]]:
            continue
        mk, pct = int(r[ci["mukey"]]), float(r[ci["comppct_r"]] or 0)
        if mk not in best or pct > best[mk][0]:
            best[mk] = (pct, r[ci["ecoclassid"]], r[ci["ecoclassname"]], r[ci["drainagecl"]])
    return best


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--figures", action="store_true")
    ap.add_argument("--no-validate", action="store_true")
    args = ap.parse_args()
    t0 = time.time()
    OUT.mkdir(parents=True, exist_ok=True)
    kinds = communities()
    cls, nlcd, elev, mukey, tr, crs = load()
    lat, lon, x, y = latlon(tr, crs, cls.shape)
    z = features(elev, lat, lon, x, y)
    log("features", {n: np.percentile(z[k], [5, 50, 95]).round(2).tolist() for k, n in enumerate(FEATS)})
    human, natural, wet = masks(cls, nlcd)
    valid = (cls != NODATA) & (cls != WATER)
    km2 = lambda m: round(float(m.sum()) * 9e-4, 2)  # noqa: E731
    rep = {"task": "ecology-0009", "feats": FEATS, "q": Q, "min_nat": MIN_NAT, "channel_km2": CHANNEL_KM2,
           "natural_rule": "NLCD not 11/21-24/81-82, <10% human within 17x17 px; upland woody also not NLCD 90/95",
           "human_km2": km2(human), "natural_km2": km2(natural), "kinds": {str(c): k for c, (_, k) in kinds.items()}}
    log("human", km2(human), "natural", km2(natural))

    # ---- diagnostic: two-sided all-feature box for every community (not applied)
    diag = []
    for c in sorted(set(np.unique(cls[human]).tolist()) - {NODATA, WATER}):
        m = natural & (cls == c)
        if m.sum() < MIN_NAT:
            continue
        lo, hi = np.quantile(z[:, m], 0.005, axis=1), np.quantile(z[:, m], 0.995, axis=1)
        mh = human & (cls == c)
        v = z[:, mh]
        o = ((v < lo[:, None]) | (v > hi[:, None]))
        diag.append({"id": c, "name": kinds[c][0], "kind": kinds[c][1], "human_km2": km2(mh),
                     "out_km2": round(float(o.any(axis=0).sum()) * 9e-4, 2),
                     "elev_below_km2": round(float((v[0] < lo[0]).sum()) * 9e-4, 2)})
    rep["diagnostic_two_sided_box_q0.005"] = sorted(diag, key=lambda r: -r["out_km2"])

    # ---- envelopes at three q, flags
    for q in (0.005, 0.01, 0.025):
        env = fit(cls, z, natural, wet, kinds, q)
        fl = flag(cls, z, env, human, wet)
        per = []
        for c, (k, f, side, lim, n) in sorted(env.items()):
            mt = (human | (wet if k == "upland_woody" else False)) & (cls == c)
            if not mt.any():
                continue
            ev = natural & (cls == c) & (~wet if k == "upland_woody" else True)
            vv = z[f][ev]
            per.append({"id": c, "name": kinds[c][0], "kind": k, "feature": FEATS[f], "side": side, "limit": round(lim, 1),
                        "evidence_km2": round(n * 9e-4, 2), "tested_km2": km2(mt), "flagged_km2": km2(fl & mt),
                        "flagged_share": round(float(fl[mt].mean()), 4),
                        "evidence_outside_share": round(float(((vv < lim) if side == "min" else (vv > lim)).mean()), 4)})
        per.sort(key=lambda r: -r["flagged_km2"])
        rep[f"q{q}"] = {"flagged_km2": km2(fl), "flagged_share_of_human": round(float(fl[human].mean()), 4),
                        "per_community": per}
        log(f"q {q}: flagged {km2(fl)} km2 ({fl[human].mean():.4f} of human land)")
        if q == Q:
            for r in per:
                log("   ", r)
            env_main, fl_main = env, fl

    env, fl = env_main, fl_main
    rep["envelopes"] = {str(c): {"kind": k, "feature": FEATS[f], "side": s, "limit": lim, "evidence_px": n}
                        for c, (k, f, s, lim, n) in env.items()}
    ids = sorted(c for c in np.unique(cls[valid]).tolist())
    if not args.no_validate:
        rep["refill_validation"] = validate(cls, z, env, natural, valid, ids)
        log("refill validation", rep["refill_validation"])
    pred, how, (tr_, tc_) = refill(cls, z, env, fl, valid & ~fl, natural, ids)
    new = cls.copy()
    new[tr_, tc_] = pred
    rep["refill_how_km2"] = {"spatial_vote": round(float((how == 1).sum()) * 9e-4, 2),
                             "env_knn_fallback": round(float((how == 2).sum()) * 9e-4, 2),
                             "unfilled": round(float((how == 0).sum()) * 9e-4, 2)}
    trans = {}
    for a, b in zip(cls[tr_, tc_], pred):
        trans[(int(a), int(b))] = trans.get((int(a), int(b)), 0) + 1
    rep["transitions"] = [{"from": kinds[a][0] + f" ({a})", "to": (kinds[b][0] if b in kinds else str(b)) + f" ({b})",
                           "km2": round(n * 9e-4, 2)} for (a, b), n in sorted(trans.items(), key=lambda t: -t[1]) if n * 9e-4 >= 0.1]
    np.save(OUT / "cls30_bps.npy", cls.astype(np.int16))
    np.save(OUT / "cls30_unhumaned.npy", new.astype(np.int16))
    np.save(OUT / "flags.npy", fl)
    np.save(OUT / "features.npy", z)

    # ---- historical check: valley floor (1,285 to 1,400 m), woody share before / after
    t = Transformer.from_crs("EPSG:4326", crs, always_xy=True)
    sx, sy = t.transform(STANDPOINT[1], STANDPOINT[0])
    sr, sc = int((sy - tr.f) / tr.e), int((sx - tr.c) / tr.a)
    rr, cc = np.mgrid[0:cls.shape[0], 0:cls.shape[1]]
    dist = np.hypot(rr - sr, cc - sc) * 30.0
    woody = np.array([kinds.get(c, ("", "other"))[1] != "other" for c in range(1024)])
    upland = np.array([kinds.get(c, ("", "other"))[1] == "upland_woody" for c in range(1024)])
    floor = valid & (z[0] >= 1285) & (z[0] < 1400)

    def comp(m, a):
        u, n = np.unique(a[m], return_counts=True)
        o = np.argsort(-n)[:8]
        return [{"id": int(u[i]), "name": kinds.get(int(u[i]), (str(u[i]),))[0], "share": round(float(n[i] / m.sum()), 4)} for i in o]

    hist = {}
    for name, m in (("aoi_all_valid", valid), ("aoi_human", human & valid), ("aoi_valley_floor_1285_1400m", floor),
                    ("aoi_valley_floor_developed", floor & human),
                    ("disc_2km", valid & (dist <= 2000)), ("disc_10km", valid & (dist <= 10000))):
        hist[name] = {"km2": km2(m)}
        for tag, a in (("before", cls), ("after", new)):
            hist[name][tag] = {"upland_woody_share": round(float(upland[a[m]].mean()), 4),
                               "woody_incl_riparian_share": round(float(woody[a[m]].mean()), 4),
                               "out_of_envelope_share": round(float((flag(a, z, env, human, wet) & m).sum() / m.sum()), 4),
                               "top": comp(m, a)}
    hist["standpoint_pixel"] = {"before": kinds[int(cls[sr, sc])][0], "after": kinds[int(new[sr, sc])][0],
                                "elev_m": float(z[0][sr, sc]), "nlcd": int(nlcd[sr, sc]), "dist_channel_m": float(z[4][sr, sc])}
    rep["checks"] = hist
    for k, v in hist.items():
        log(k, json.dumps(v)[:700])

    # ---- soils: ecosite under oak (natural vs developed vs flagged)
    if mukey is not None:
        best = soils()
        eco = {}
        for name, m in (("oak_natural", natural & ~wet & np.isin(cls, [2, 8, 17])),
                        ("oak_developed", human & np.isin(cls, [2, 8, 17])),
                        ("oak_flagged", fl & np.isin(cls, [2, 8, 17]))):
            mk, n = np.unique(mukey[m], return_counts=True)
            tally, mlra = {}, {}
            for a, b in zip(mk, n):
                e = best.get(int(a))
                key = f"{e[1]} {e[2]}" if e else "no ecosite (urban land, pits, water)"
                tally[key] = tally.get(key, 0) + int(b)
                ml = e[1][1:5] if e else "none"
                mlra[ml] = mlra.get(ml, 0) + int(b)
            tot = max(sum(tally.values()), 1)
            eco[name] = {"km2": km2(m), "mlra_share": {k: round(v / tot, 3) for k, v in sorted(mlra.items(), key=lambda t: -t[1])},
                         "top_ecosites": [(k, round(v / tot, 3)) for k, v in sorted(tally.items(), key=lambda t: -t[1])[:6]]}
        rep["soils_under_oak"] = eco
        log("soils", json.dumps(eco)[:1500])
    json.dump(rep, open(OUT / "report.json", "w"), indent=1)
    if args.figures:
        figures(cls, new, fl, sr, sc, kinds)
    log("done", round(time.time() - t0), "s")


def figures(cls, new, fl, sr, sc, kinds):
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    from matplotlib.colors import ListedColormap
    fdir = OUT / "figures"
    fdir.mkdir(exist_ok=True)
    # fixed colour per community id: kind sets the hue family, id spreads within it
    base = {"other": plt.cm.YlOrBr, "upland_woody": plt.cm.Greens, "riparian": plt.cm.Blues}
    lut = np.zeros((1024, 3))
    for c, (_, k) in kinds.items():
        lut[c] = base[k](0.3 + 0.6 * ((c * 37) % 11) / 10.0)[:3]
    lut[WATER] = (0.55, 0.75, 0.95)
    lut[NODATA] = (0.2, 0.2, 0.2)
    for rad_km, tag in ((2, "2km"), (10, "10km")):
        rp = int(rad_km * 1000 / 30)
        sl = (slice(sr - rp, sr + rp + 1), slice(sc - rp, sc + rp + 1))
        yy, xx = np.mgrid[-rp:rp + 1, -rp:rp + 1]
        out = (yy ** 2 + xx ** 2) > rp ** 2
        fig, ax = plt.subplots(1, 3, figsize=(15, 5.6), dpi=110)
        for a, arr, title in ((ax[0], cls[sl], "LANDFIRE BpS (field v1 input)"), (ax[1], new[sl], "after ecology-0009 (field v2 input)")):
            img = lut[arr]
            img[out] = 1.0
            a.imshow(img, extent=(-rad_km, rad_km, -rad_km, rad_km))
            a.set_title(title)
        f = fl[sl].astype(float)
        f[out] = np.nan
        ax[2].imshow(f, cmap=ListedColormap(["#dddddd", "#c0392b"]), extent=(-rad_km, rad_km, -rad_km, rad_km))
        ax[2].set_title("flagged: woody community outside its natural envelope")
        for a in ax:
            a.plot(0, 0, "k+", ms=12, mew=2)
            a.set_xlabel("km east of the Valley View standpoint")
        ax[0].set_ylabel("km north")
        present = sorted(set(np.unique(cls[sl][~out]).tolist()) | set(np.unique(new[sl][~out]).tolist()))
        area = {c: int((cls[sl][~out] == c).sum() + (new[sl][~out] == c).sum()) for c in present}
        present = [c for c in sorted(present, key=lambda c: -area[c]) if c in kinds][:12]
        handles = [plt.Rectangle((0, 0), 1, 1, color=lut[c]) for c in present]
        fig.legend(handles, [f"{kinds[c][0][:48]} ({c})" for c in present], loc="lower center", ncol=3, fontsize=7.5, frameon=False)
        fig.suptitle(f"ecology-0009: community map at 30 m, {rad_km} km disc around 40.7012 N 111.8588 W "
                     "(greens: upland woody, blues: riparian, tans: shrub and grass)", fontsize=10)
        fig.subplots_adjust(bottom=0.2, top=0.9, wspace=0.15)
        fig.savefig(fdir / f"disc_{tag}.png")
        plt.close(fig)
    log("figures in", fdir)


if __name__ == "__main__":
    main()
