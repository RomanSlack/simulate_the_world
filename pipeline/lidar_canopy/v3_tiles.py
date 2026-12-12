"""data-pipeline-0015 (rock1): v2_tiles.py (data-pipeline-0012, forest1) on every level-18 land cell of the front box
between 1,450 and 2,700 m (not only geology rock cells), for terrain-0033's lidar-cover albedo un-mix. Same method and
columns as v2; cells chosen once by `select` (3DEP 1/3 arc-second elevation at the cell centre) into cells_sel.npz.
Usage: v3_tiles.py select | v3_tiles.py nodes COLL | v3_tiles.py work COLL K N DEADLINE_EPOCH [tilelist.json]
COLL: w13 = USGS_LPC_UT_Wasatch_L4_2013_LAS_2016, d23 = NV_USFSR4_2_D23. Per 1 km UTM tile, saved as done (resumable)."""
import sys, os, glob, json, time, urllib.request
from concurrent.futures import ThreadPoolExecutor
import numpy as np, laspy, rasterio
from pyproj import Transformer
COLLS = {'w13': 'USGS_LPC_UT_Wasatch_L4_2013_LAS_2016', 'd23': 'NV_USFSR4_2_D23'}
mode, coll = sys.argv[1], (sys.argv[2] if len(sys.argv) > 2 else 'w13')
EPT = f'https://s3-us-west-2.amazonaws.com/usgs-lidar-public/{COLLS[coll]}/'
OUT = '/workspace/stw/derived/terrain/lidar_cover/v1'; TD = f'{OUT}/tiles_{coll}'; os.makedirs(TD, exist_ok=True)
T0 = time.time()
z = np.load('/workspace/stw/derived/geology/rock/v2/diag.npz')
lat, lon, alb, f, cl, li = (z[k] for k in ['lat', 'lon', 'alb', 'f', 'cliff', 'lith'])
ok = np.isfinite(alb[..., 0]) & (alb[..., 3] > 0.99)
BOX = (40.555, 40.735, -111.845, -111.700)
box = (lat > BOX[0]) & (lat < BOX[1]) & (lon > BOX[2]) & (lon < BOX[3])
c1 = (li >= 2) & (cl > 0.2) & ok & (f > 0) & box
ZBAND = (1450.0, 2700.0)
if mode == 'select':
    J0, I0 = np.nonzero(ok & box)
    with rasterio.open('/workspace/stw/raw/ecology/3dep13/USGS_13_n41w112.tif') as r:
        X, Y = Transformer.from_crs(4326, r.crs, always_xy=True).transform(lon[J0, I0].astype(float), lat[J0, I0].astype(float))
        el = np.array([v[0] for v in r.sample(zip(X, Y))], float)
    m = (el >= ZBAND[0]) & (el <= ZBAND[1])
    np.savez(f'{OUT}/cells_sel.npz', j=J0[m], i=I0[m], elev=el[m])
    print(f'select: {len(J0)} land cells in the box, {int(m.sum())} between {ZBAND[0]:.0f} and {ZBAND[1]:.0f} m', flush=True)
    sys.exit()
sel_ = np.load(f'{OUT}/cells_sel.npz')
rock = np.zeros(lat.shape, bool); rock[sel_['j'], sel_['i']] = True
J0, I0 = np.nonzero(rock)
utm = Transformer.from_crs(4326, 26912, always_xy=True)
cx, cy = utm.transform(lon[J0, I0], lat[J0, I0])
tile = (np.floor(cx / 1000).astype(int), np.floor(cy / 1000).astype(int))
keys = sorted(set(zip(*tile)))
to3857 = Transformer.from_crs(26912, 3857, always_xy=True)
ept = json.load(urllib.request.urlopen(EPT + 'ept.json')); B = ept['bounds']
def nbox(k):
    D, X, Y, Z = map(int, k.split('-')); s = (B[3] - B[0]) / 2 ** D
    return B[0] + X * s, B[1] + Y * s, B[0] + (X + 1) * s, B[1] + (Y + 1) * s
HC = f'{OUT}/ept_nodes_{coll}.json'
if mode == 'nodes':
    xs, ys = [], []
    for (tx, ty) in keys:
        for dx in (0, 1):
            for dy in (0, 1):
                a, b = to3857.transform(tx * 1000 + dx * 1000, ty * 1000 + dy * 1000); xs.append(a); ys.append(b)
    X0, X1, Y0, Y1 = min(xs) - 100, max(xs) + 100, min(ys) - 100, max(ys) + 100
    nodes = []
    def walk(h):
        for k, v in json.load(urllib.request.urlopen(EPT + f'ept-hierarchy/{h}.json')).items():
            a, b, c, d = nbox(k)
            if not (a < X1 and c > X0 and b < Y1 and d > Y0): continue
            if v == -1:
                if k != h: walk(k)
            elif v > 0: nodes.append(k)
    walk('0-0-0-0'); json.dump(nodes, open(HC, 'w'))
    print(f'{coll}: cells {len(J0)} (class 1 {int(c1.sum())}); tiles {len(keys)}; {len(nodes)} EPT nodes ({time.time() - T0:.0f} s)', flush=True)
    sys.exit()
K, N, DEADLINE = int(sys.argv[3]), int(sys.argv[4]), float(sys.argv[5])
if len(sys.argv) > 6: keys = [tuple(t) for t in json.load(open(sys.argv[6]))]
nodes = json.load(open(HC)); nb = {k: nbox(k) for k in nodes}
pri = {'2013': 0, '2020': 1, '2023': 2} if coll == 'w13' else {'2023': 0, '2020': 1, '2013': 2}
dtms = []
for t in glob.glob('/workspace/stw/raw/usgs_3dep_1m/*.tif'):
    ep = '2013' if '2013' in t else ('2020' if '2020' in t else '2023')
    dtms.append((pri[ep], ep, t))
dtms.sort()
dem_cache = {}
def dem(t):
    if t not in dem_cache:
        r = rasterio.open(t); a = r.read(1).astype(np.float32); a[a <= -9e5] = np.nan; a[a < -1e30] = np.nan
        dem_cache[t] = (r.transform, r.bounds, a)
    return dem_cache[t]
def ground_at(ux, uy):
    g = np.full(len(ux), np.nan, np.float64); ep = np.zeros(len(ux), np.int16)
    for _, e, t in dtms:
        tr, b, a = dem(t)
        m = np.isnan(g) & (ux > b.left + 2) & (ux < b.right - 2) & (uy > b.bottom + 2) & (uy < b.top - 2)
        if not m.any(): continue
        col, row = ~tr * (ux[m], uy[m]); col -= 0.5; row -= 0.5
        c0, r0 = np.floor(col).astype(int), np.floor(row).astype(int); fa, fb = col - c0, row - r0
        v = a[r0, c0] * (1 - fa) * (1 - fb) + a[r0, c0 + 1] * fa * (1 - fb) + a[r0 + 1, c0] * (1 - fa) * fb + a[r0 + 1, c0 + 1] * fa * fb
        idx = np.flatnonzero(m); good = np.isfinite(v); g[idx[good]] = v[good]; ep[idx[good]] = int(e)
    return g, ep
# canopy height histogram (rock1, shrubs layer): shares of 1 m columns by highest multi-return height
HBINS = [(0.5, 1.0), (1.0, 2.0), (2.0, 3.0), (3.0, 6.0), (6.0, 1e9)]
cell_ix = {}
for n, (tx, ty) in enumerate(zip(*tile)): cell_ix.setdefault((tx, ty), []).append(n)
fromutm = Transformer.from_crs(3857, 26912, always_xy=True)
mine = [t for n, t in enumerate(keys) if n % N == K]
print(f'{coll} worker {K}/{N}: {len(mine)} tiles', flush=True)
for (tx, ty) in mine:
    out = f'{TD}/{tx}_{ty}.npz'
    if os.path.exists(out): continue
    if time.time() > DEADLINE: print('deadline reached, stopping (resumable)', flush=True); break
    t1 = time.time(); M = 25.0
    ux0, ux1, uy0, uy1 = tx * 1000 - M, tx * 1000 + 1000 + M, ty * 1000 - M, ty * 1000 + 1000 + M
    cs = [to3857.transform(a, b) for a in (ux0, ux1) for b in (uy0, uy1)]
    bx0, bx1 = min(c[0] for c in cs) - 5, max(c[0] for c in cs) + 5; by0, by1 = min(c[1] for c in cs) - 5, max(c[1] for c in cs) + 5
    sel = [k for k in nodes if nb[k][0] < bx1 and nb[k][2] > bx0 and nb[k][1] < by1 and nb[k][3] > by0]
    def fetch(k):
        err = None
        for attempt in range(3):
            try:
                las = laspy.read(urllib.request.urlopen(EPT + f'ept-data/{k}.laz', timeout=60))
                x, y = np.asarray(las.x), np.asarray(las.y); m = (x > bx0) & (x < bx1) & (y > by0) & (y < by1)
                return x[m], y[m], np.asarray(las.z)[m], np.asarray(las.classification)[m], np.asarray(las.number_of_returns)[m]
            except Exception as e:
                err = e
        print(f'node {k} failed: {err}', flush=True); return None
    with ThreadPoolExecutor(24) as ex: parts = [p for p in ex.map(fetch, sel) if p is not None]
    if not parts or sum(len(p[0]) for p in parts) == 0: np.savez(out, empty=1); print(f'tile {tx}_{ty}: no points', flush=True); continue
    x, y, zz, c, nr = (np.concatenate([p[i] for p in parts]) for i in range(5))
    k = (c != 7) & (c != 18); x, y, zz, c, nr = x[k], y[k], zz[k], c[k], nr[k]
    ux, uy = fromutm.transform(x, y)
    m = (ux > ux0) & (ux < ux1) & (uy > uy0) & (uy < uy1); ux, uy, zz, c, nr = ux[m], uy[m], zz[m], c[m], nr[m]
    t_fetch = time.time() - t1
    g, ep = ground_at(ux, uy)
    hag = zz - g; gr = (c == 2) & np.isfinite(hag)
    BS = 5.0
    bkey = np.floor((ux - ux0) / BS).astype(np.int64) * 100000 + np.floor((uy - uy0) / BS).astype(np.int64)
    uk, inv = np.unique(bkey, return_inverse=True); med = np.full(len(uk), np.nan)
    o = np.argsort(inv[gr]); gi = inv[gr][o]; gv = hag[gr][o]
    if len(gi):
        st = np.r_[0, np.flatnonzero(np.diff(gi)) + 1]
        for s, e in zip(st, np.r_[st[1:], len(gi)]): med[gi[s]] = np.median(gv[s:e])
    off = np.nanmedian(med) if np.isfinite(med).any() else np.nan
    dev = med - off
    hag2 = hag - np.where(np.isfinite(med[inv]), med[inv], off)
    nx, ny = int(ux1 - ux0) + 1, int(uy1 - uy0) + 1
    I = np.clip((ux - ux0).astype(int), 0, nx - 1); Jg = np.clip((uy - uy0).astype(int), 0, ny - 1)
    v = np.isfinite(hag2)
    top = np.full((ny, nx), -np.inf, np.float32); np.maximum.at(top, (Jg[v], I[v]), hag2[v]); have = np.isfinite(top)
    tv = np.full((ny, nx), -np.inf, np.float32); vm = v & (nr > 1); np.maximum.at(tv, (Jg[vm], I[vm]), hag2[vm])
    tv[~np.isfinite(tv)] = 0.0; tv[~have] = np.nan; top[~have] = np.nan
    devg = np.full((ny // 5 + 1, nx // 5 + 1), np.nan, np.float32)
    bi, bj = (uk // 100000).astype(int), (uk % 100000).astype(int)
    okb = (bi < devg.shape[1]) & (bj < devg.shape[0]); devg[bj[okb], bi[okb]] = dev[okb]
    epg = np.zeros((ny, nx), np.int16); epg[Jg, I] = ep
    rows = []
    for n in cell_ix[(tx, ty)]:
        j, i = J0[n], I0[n]
        a, b = int(cx[n] - ux0), int(cy[n] - uy0)
        s = (slice(max(b - 19, 0), b + 19), slice(max(a - 19, 0), a + 19))
        t, tu = tv[s], top[s]; fin = np.isfinite(t); nfin = int(fin.sum())
        dv = devg[max(b - 19, 0) // 5:(b + 19) // 5 + 1, max(a - 19, 0) // 5:(a + 19) // 5 + 1]
        dvf = dv[np.isfinite(dv)]
        e = epg[s][fin]; epm = int(np.bincount(e[e > 0]).argmax()) if (e > 0).any() else 0
        tt = t[fin]; tuu = tu[fin]
        rows.append((j, i, lat[j, i], lon[j, i], float(c1[j, i]), f[j, i], cl[j, i],
                     (tt > 3).mean() if nfin else np.nan, ((tt > 0.5) & (tt <= 3)).mean() if nfin else np.nan, (tt <= 0.5).mean() if nfin else np.nan,
                     (tuu > 3).mean() if nfin else np.nan, nfin / 1444.0, float(np.abs(dvf).max()) if dvf.size else np.nan,
                     float((np.abs(dvf) > 1.0).mean()) if dvf.size else np.nan, epm, off)
                    + tuple(((tt > lo) & (tt <= hi)).mean() if nfin else np.nan for lo, hi in HBINS))
    np.savez(out, rows=np.array(rows, np.float64))
    print(f'tile {tx}_{ty}: {len(sel)} nodes, {len(ux)} pts, {len(rows)} cells, offset {off:.2f}, fetch {t_fetch:.0f}s total {time.time() - t1:.0f}s, elapsed {(time.time() - T0) / 60:.1f} min', flush=True)
print('done', flush=True)
