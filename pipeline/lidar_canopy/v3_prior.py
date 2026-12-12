"""data-pipeline-0015 (rock1): v2_prior.py on terrain/lidar_cover/v1 (all selected cells; class1 kept as a grouping key). From data-pipeline-0012 fallback (forest1): a lidar-derived prior for rock cells the 2013 lidar does not cover.
Group means of tree / shrub / bare (and the height bins) by rock class (class 1 or not), LANDFIRE BpS community,
aspect quadrant and slope class, with fallbacks (BpS + class, then class) where a group has under MIN cells.
Slope and aspect from 3DEP 1/3 arc-second (USGS_13_n41w112) at +-20 m. Held out by 1 km UTM tile (5 folds by
tile hash). Writes prior.npz (every front rock cell: predicted values) and cells_filled.npz (2013 where valid,
else the prior; source 2013 or 1 = prior; never blended inside a cell)."""
import hashlib, json, numpy as np, rasterio
from pyproj import Transformer
OUT = '/workspace/stw/derived/terrain/lidar_cover/v1'; MIN = 20
z = np.load('/workspace/stw/derived/geology/rock/v2/diag.npz')
lat, lon, alb, f, cl, li = (z[k] for k in ['lat', 'lon', 'alb', 'f', 'cliff', 'lith'])
ok = np.isfinite(alb[..., 0]) & (alb[..., 3] > 0.99)
B = (40.555, 40.735, -111.845, -111.700)
box = (lat > B[0]) & (lat < B[1]) & (lon > B[2]) & (lon < B[3])
sel_ = np.load(f'{OUT}/cells_sel.npz'); rock = np.zeros(lat.shape, bool); rock[sel_['j'], sel_['i']] = True
c1m = rock & (li >= 2) & (f > 0) & (cl > 0.2)
J, I = np.nonzero(rock); la, lo = lat[J, I].astype(float), lon[J, I].astype(float); c1 = c1m[J, I]
utm = Transformer.from_crs(4326, 26912, always_xy=True); ux, uy = utm.transform(lo, la)
tile = (np.floor(ux / 1000).astype(int) * 10000 + np.floor(uy / 1000).astype(int))
# BpS at the cell centre
with rasterio.open('/workspace/stw/derived/ecology/aoi/bps.tif') as r:
    tr = Transformer.from_crs(4326, r.crs, always_xy=True); bx, by = tr.transform(lo, la)
    bps = np.array([v[0] for v in r.sample(zip(bx, by))])
# slope, aspect from 3DEP 1/3"
with rasterio.open('/workspace/stw/raw/ecology/3dep13/USGS_13_n41w112.tif') as r:
    def h(x, y):
        X, Y = Transformer.from_crs(26912, r.crs, always_xy=True).transform(x, y)
        return np.array([v[0] for v in r.sample(zip(X, Y))], float)
    d = 20.0
    ge = (h(ux + d, uy) - h(ux - d, uy)) / (2 * d); gn = (h(ux, uy + d) - h(ux, uy - d)) / (2 * d)
slope = np.degrees(np.arctan(np.hypot(ge, gn))); aspect = (np.degrees(np.arctan2(-ge, -gn)) + 360) % 360
aq = ((aspect + 45) % 360 // 90).astype(int)  # 0 N, 1 E, 2 S, 3 W (downhill direction)
sc = np.digitize(slope, [25, 40])
# lidar 2013 values per cell
L = np.load(f'{OUT}/cells.npz'); key = lambda j, i: j.astype(np.int64) * 100000 + i.astype(np.int64)
kL = key(L['j'], L['i']); valid = L['valid'] & (L['source'] == 2013)
idx = {k: n for n, k in enumerate(kL)}
n_of = np.array([idx.get(k, -1) for k in key(J, I)])
meas = np.zeros(len(J), bool); meas[n_of >= 0] = valid[n_of[n_of >= 0]]
VARS = ['tree', 'shrub', 'bare', 'h_2_3', 'h_3_6', 'h_gt6']  # h_2_3 added: cover >= 2 m for terrain-0033
Y = np.full((len(J), len(VARS)), np.nan)
for v, name in enumerate(VARS): Y[meas, v] = L[name][n_of[meas]]
g3 = np.stack([c1, bps, aq, sc], 1); g2 = np.stack([c1, bps], 1); g1 = c1[:, None]
def fit(train):
    tabs = []
    for g in (g3, g2, g1):
        t = {}
        for row, y in zip(map(tuple, g[train]), Y[train]): t.setdefault(row, []).append(y)
        tabs.append({k: (np.mean(v, 0), len(v)) for k, v in t.items()})
    return tabs
def predict(tabs, sel):
    P = np.full((sel.sum(), len(VARS)), np.nan); lev = np.zeros(sel.sum(), int)
    for n, (a, b, c) in enumerate(zip(map(tuple, g3[sel]), map(tuple, g2[sel]), map(tuple, g1[sel]))):
        for L_, kk in enumerate((a, b, c)):
            m = tabs[L_].get(kk)
            if m is not None and m[1] >= MIN: P[n] = m[0]; lev[n] = L_; break
    return P, lev
fold = np.array([int(hashlib.sha256(str(t).encode()).hexdigest(), 16) % 5 for t in tile])
res = {}
for name, cls in [('class1', c1), ('other_rock', ~c1)]:
    errs, tb = [], []
    for k in range(5):
        tr_ = meas & (fold != k); te = meas & (fold == k) & cls
        P, lev = predict(fit(tr_), te); e = P - Y[te]; errs.append(e)
        # per held-out tile mean bias
        for t in np.unique(tile[te]):
            m = tile[te] == t
            if m.sum() >= 20: tb.append(e[m].mean(0))
    E = np.concatenate(errs); TB = np.array(tb)
    res[name] = {'cells': int(len(E)), 'tiles_ge20_cells': int(len(TB)),
                 **{v: {'mean_bias': round(float(np.nanmean(E[:, n])), 3), 'cell_rmse': round(float(np.sqrt(np.nanmean(E[:, n] ** 2))), 3),
                        'tile_bias_p10_p90': [round(float(x), 3) for x in np.nanpercentile(TB[:, n], [10, 90])], 'tile_bias_abs_mean': round(float(np.nanmean(np.abs(TB[:, n]))), 3)} for n, v in enumerate(VARS[:3])}}
# baseline: the class mean only (how much the groups add)
for name, cls in [('class1', c1)]:
    errs = []
    for k in range(5):
        tr_ = meas & (fold != k) & cls; te = meas & (fold == k) & cls
        errs.append(Y[tr_].mean(0) - Y[te])
    E = np.concatenate(errs); res[name + '_class_mean_only'] = {v: round(float(np.sqrt(np.nanmean(E[:, n] ** 2))), 3) for n, v in enumerate(VARS[:3])}
tabs = fit(meas); P, lev = predict(tabs, np.ones(len(J), bool))
np.savez_compressed(f'{OUT}/prior.npz', j=J, i=I, lat=la, lon=lo, class1=c1, bps=bps, slope=slope, aspect=aspect, fold=fold, level=lev,
                    **{f'prior_{v}': P[:, n] for n, v in enumerate(VARS)}, measured=meas)
src = np.where(meas, 2013, 1)
Fv = {v: np.where(meas, Y[:, n], P[:, n]) for n, v in enumerate(VARS)}
np.savez_compressed(f'{OUT}/cells_filled.npz', j=J, i=I, lat=la, lon=lo, class1=c1, source=src, **Fv)
summ = {'cells': int(len(J)), 'measured_2013': int(meas.sum()), 'prior': int((~meas).sum()), 'class1_prior': int((~meas & c1).sum()),
        'prior_level_counts': {int(k): int((lev[~meas] == k).sum()) for k in range(3)},
        'gap_class1_prior_mean': {v: round(float(P[~meas & c1, n].mean()), 3) for n, v in enumerate(VARS)},
        'measured_class1_mean': {v: round(float(Y[meas & c1, n].mean()), 3) for n, v in enumerate(VARS)}}
out = {'heldout_by_tile_5fold': res, 'fill': summ}
json.dump(out, open(f'{OUT}/prior_report.json', 'w'), indent=1); print(json.dumps(out, indent=1))
