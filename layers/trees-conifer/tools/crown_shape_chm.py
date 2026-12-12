"""trees-conifer (forest1): measured crown shape on class 1 cells from the 2013 lidar (1 m CHM), per tile.
CHM as shadow_direct_lidar.py (highest multi-return height above the 1 m DTM). Crowns: local maxima over 3 m
(5 x 5 m window) seed a watershed of the CHM by descending height (a pixel joins its highest labelled neighbour,
and only while it is above half its crown's top). Per crown: top H, map-view radius r = sqrt(area / pi), and
crown base = 10th percentile of the crown's returns above 1 m (understory under the crown biases this low).
Crowns are assigned to the class 1 cell whose +-19 m window holds their top; the cell's tree cover as v2.
Writes crowns/<tile>.npy: j, i, cell tree, H, r, base, returns.
Usage: crown_shape_chm.py TX_TY [TX_TY ...] (pod: PYTHONPATH=/workspace/pylib)"""
import sys, os, json, math, urllib.request, glob
from concurrent.futures import ThreadPoolExecutor
import numpy as np, laspy, rasterio
from pyproj import Transformer
OUT = '/workspace/stw/derived/geology/lidar_canopy/v2/crowns'; os.makedirs(OUT, exist_ok=True)
EPT = 'https://s3-us-west-2.amazonaws.com/usgs-lidar-public/USGS_LPC_UT_Wasatch_L4_2013_LAS_2016/'
z = np.load('/workspace/stw/derived/geology/rock/v2/diag.npz')
lat, lon, alb, f, cl, li = (z[k] for k in ['lat', 'lon', 'alb', 'f', 'cliff', 'lith'])
ok = np.isfinite(alb[..., 0]) & (alb[..., 3] > 0.99)
c1 = (li >= 2) & (cl > 0.2) & ok & (f > 0)
utm = Transformer.from_crs(4326, 26912, always_xy=True); to3857 = Transformer.from_crs(26912, 3857, always_xy=True); fromw = Transformer.from_crs(3857, 26912, always_xy=True)
nodes = json.load(open('/workspace/stw/derived/geology/lidar_canopy/v2/ept_nodes_w13.json'))
B = json.load(urllib.request.urlopen(EPT + 'ept.json'))['bounds']
def nbox(k):
    D, X, Y, Z = map(int, k.split('-')); s = (B[3] - B[0]) / 2 ** D
    return B[0] + X * s, B[1] + Y * s, B[0] + (X + 1) * s, B[1] + (Y + 1) * s
nb = {k: nbox(k) for k in nodes}
dt = [t for t in glob.glob('/workspace/stw/raw/usgs_3dep_1m/*.tif') if '2013' in t] + [t for t in glob.glob('/workspace/stw/raw/usgs_3dep_1m/*.tif') if '2023' in t]
dems = [(rasterio.open(t).transform, rasterio.open(t).bounds, rasterio.open(t).read(1).astype(np.float32)) for t in dt]
def ground(ux, uy):
    g = np.full(ux.shape, np.nan)
    for tr, b, a in dems:
        m = np.isnan(g) & (ux > b.left + 2) & (ux < b.right - 2) & (uy > b.bottom + 2) & (uy < b.top - 2)
        if not m.any(): continue
        col, row = ~tr * (ux[m], uy[m]); c0, r0 = np.floor(col - 0.5).astype(int), np.floor(row - 0.5).astype(int); fa, fb = col - 0.5 - c0, row - 0.5 - r0
        v = a[r0, c0] * (1 - fa) * (1 - fb) + a[r0, c0 + 1] * fa * (1 - fb) + a[r0 + 1, c0] * (1 - fa) * fb + a[r0 + 1, c0 + 1] * fa * fb
        v[v < -1e4] = np.nan; g[m] = v
    return g
def segment(can):
    ny, nx = can.shape
    pad = np.pad(can, 2, constant_values=0)
    mx = np.max([pad[2 + dj:2 + dj + ny, 2 + di:2 + di + nx] for dj in range(-2, 3) for di in range(-2, 3)], axis=0)
    seeds = np.argwhere((can >= mx) & (can > 3))
    lab = np.zeros((ny, nx), np.int32); top = [0.0]
    for n, (j, i) in enumerate(seeds, 1):
        if lab[max(j - 2, 0):j + 3, max(i - 2, 0):i + 3].any(): top.append(0.0); continue  # plateau: one seed per top
        lab[j, i] = n; top.append(can[j, i])
    top = np.array(top)
    cand = np.argwhere((can > 1.5) & (lab == 0))
    order = np.argsort(-can[cand[:, 0], cand[:, 1]])
    for j, i in cand[order]:
        best, bh = 0, -1.0
        for dj, di in ((-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (-1, 1), (1, -1), (1, 1)):
            jj, ii = j + dj, i + di
            if 0 <= jj < ny and 0 <= ii < nx and lab[jj, ii] and can[jj, ii] > bh: best, bh = lab[jj, ii], can[jj, ii]
        if best and can[j, i] > 0.5 * top[best]: lab[j, i] = best
    return lab, top
def chm_tile(arg, M=30.0):
    """1 m CHM, presence, DTM and crown segmentation of a 1 km UTM tile plus margin M; also the points (column, row, height)."""
    tx, ty = map(int, arg.split('_'))
    ux0, ux1, uy0, uy1 = tx * 1000 - M, tx * 1000 + 1000 + M, ty * 1000 - M, ty * 1000 + 1000 + M
    cs = [to3857.transform(a, b) for a in (ux0, ux1) for b in (uy0, uy1)]
    bx0, bx1 = min(c[0] for c in cs) - 5, max(c[0] for c in cs) + 5; by0, by1 = min(c[1] for c in cs) - 5, max(c[1] for c in cs) + 5
    sel = [k for k in nodes if nb[k][0] < bx1 and nb[k][2] > bx0 and nb[k][1] < by1 and nb[k][3] > by0]
    def fetch(k):
        las = laspy.read(urllib.request.urlopen(EPT + f'ept-data/{k}.laz', timeout=60)); x, y = np.asarray(las.x), np.asarray(las.y)
        m = (x > bx0) & (x < bx1) & (y > by0) & (y < by1)
        return x[m], y[m], np.asarray(las.z)[m], np.asarray(las.classification)[m], np.asarray(las.number_of_returns)[m]
    with ThreadPoolExecutor(24) as ex: parts = list(ex.map(fetch, sel))
    x, y, zz, c, nr = (np.concatenate([p[i] for p in parts]) for i in range(5))
    k = (c != 7) & (c != 18); x, y, zz, c, nr = x[k], y[k], zz[k], c[k], nr[k]
    ux, uy = fromw.transform(x, y)
    m = (ux > ux0) & (ux < ux1) & (uy > uy0) & (uy < uy1); ux, uy, zz, c, nr = ux[m], uy[m], zz[m], c[m], nr[m]
    g = ground(ux, uy); hag = zz - g
    gr = (c == 2) & np.isfinite(hag); off = np.nanmedian(hag[gr]); hag = hag - off
    nx, ny = int(ux1 - ux0), int(uy1 - uy0)
    I = np.clip((ux - ux0).astype(int), 0, nx - 1); J = np.clip((uy - uy0).astype(int), 0, ny - 1)
    v = np.isfinite(hag) & (nr > 1)
    can = np.zeros((ny, nx), np.float32); np.maximum.at(can, (J[v], I[v]), np.clip(hag[v], 0, 60))
    have = np.zeros((ny, nx), bool); have[J, I] = True
    lab, top = segment(can)
    gx, gy = np.meshgrid(ux0 + 0.5 + np.arange(nx), uy0 + 0.5 + np.arange(ny))
    dtm = ground(gx.ravel(), gy.ravel()).reshape(ny, nx)
    gcount = np.zeros((ny, nx), np.float32); g2 = c == 2; np.add.at(gcount, (J[g2], I[g2]), 1.0)
    return dict(can=can, have=have, dtm=dtm, lab=lab, top=top, ux0=ux0, uy0=uy0, I=I, J=J, hag=hag, gcount=gcount)
if __name__ == '__main__':
  for arg in sys.argv[1:]:
    tx, ty = map(int, arg.split('_'))
    T = chm_tile(arg); can, have, lab, top, ux0, uy0, I, J, hag = (T[k] for k in ['can', 'have', 'lab', 'top', 'ux0', 'uy0', 'I', 'J', 'hag'])
    nl = len(top)
    area = np.bincount(lab.ravel(), minlength=nl)
    # crown base: 10th percentile of the crown's returns above 1 m
    pl = lab[J, I]; w = (pl > 0) & np.isfinite(hag) & (hag > 1.0)
    o = np.lexsort((hag[w], pl[w])); pls, hs = pl[w][o], hag[w][o]
    st = np.searchsorted(pls, np.arange(nl)); en = np.searchsorted(pls, np.arange(nl), side='right'); cnt = en - st
    base = np.full(nl, np.nan); q = cnt >= 5
    base[q] = hs[st[q] + (0.1 * (cnt[q] - 1)).astype(int)]
    seeds = {int(lab[j, i]): (j, i) for j, i in np.argwhere(lab > 0) if can[j, i] == top[lab[j, i]]}
    cx, cy = utm.transform(lon[c1], lat[c1]); jc, ic = np.nonzero(c1)
    inside = (cx > tx * 1000) & (cx < tx * 1000 + 1000) & (cy > ty * 1000) & (cy < ty * 1000 + 1000)
    rows = []
    for xx, yy, j, i in zip(cx[inside], cy[inside], jc[inside], ic[inside]):
        a, b = int(xx - ux0), int(yy - uy0); s = (slice(b - 19, b + 19), slice(a - 19, a + 19))
        if have[s].mean() < 0.5: continue
        tree = (can[s][have[s]] > 3).mean()
        for n in np.unique(lab[s]):
            if n == 0 or n not in seeds: continue
            sj, si = seeds[n]
            if b - 19 <= sj < b + 19 and a - 19 <= si < a + 19:
                rows.append((j, i, tree, top[n], math.sqrt(area[n] / math.pi), base[n], cnt[n]))
    R = np.array(rows); np.save(f'{OUT}/{arg}.npy', R)
    if len(R):
        print(f'tile {arg}: {len(R)} crowns in class 1 cells; H {np.median(R[:, 3]):.1f} m, r {np.median(R[:, 4]):.2f} m, base {np.nanmedian(R[:, 5]):.1f} m (medians)', flush=True)
    else:
        print(f'tile {arg}: no class 1 crowns', flush=True)
