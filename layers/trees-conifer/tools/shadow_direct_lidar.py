"""trees-conifer (forest1): direct shadowed-ground fraction on class 1 cells from the lidar surface itself.
Per 1 km UTM tile: 1 m DSM = DTM + canopy height (highest multi-return, as lidar_canopy v2), sun at 2008-06-12T00:52Z.
For each 1 m ground column (canopy <= 0.5 m) march toward the sun: shadowed by canopy if the DSM rises above the ray
(within 80 m), by terrain if the bare DTM does; also with the canopy cut to trees over 3 m (column 10). Per class 1 cell (+-19 m): canopy-shadow share of terrain-lit ground.
Usage: shadow_direct.py TX_TY [TX_TY ...]"""
import sys, os, json, math, urllib.request, glob
from concurrent.futures import ThreadPoolExecutor
import numpy as np, laspy, rasterio
from pyproj import Transformer
OUT = '/workspace/stw/derived/geology/lidar_canopy/v2/shadow'; os.makedirs(OUT, exist_ok=True)
EPT = 'https://s3-us-west-2.amazonaws.com/usgs-lidar-public/USGS_LPC_UT_Wasatch_L4_2013_LAS_2016/'
def sun(lat, lon, utc_h, doy):  # NOAA low-precision: returns (elevation, azimuth from north) in degrees
    g = 2 * math.pi / 365 * (doy - 1 + (utc_h - 12) / 24)
    eqt = 229.18 * (0.000075 + 0.001868 * math.cos(g) - 0.032077 * math.sin(g) - 0.014615 * math.cos(2 * g) - 0.040849 * math.sin(2 * g))
    dec = 0.006918 - 0.399912 * math.cos(g) + 0.070257 * math.sin(g) - 0.006758 * math.cos(2 * g) + 0.000907 * math.sin(2 * g) - 0.002697 * math.cos(3 * g) + 0.00148 * math.sin(3 * g)
    tst = utc_h * 60 + eqt + 4 * lon; ha = math.radians(tst / 4 - 180)
    la = math.radians(lat)
    cz = math.sin(la) * math.sin(dec) + math.cos(la) * math.cos(dec) * math.cos(ha); z = math.acos(cz)
    az = math.degrees(math.atan2(math.sin(ha), math.cos(ha) * math.sin(la) - math.tan(dec) * math.cos(la))) + 180
    return 90 - math.degrees(z), az % 360
# 2008-06-12 00:52 UTC = day 163 at 0.867 h UTC (local evening of 06-11)
EL, AZ = sun(40.66, -111.78, 0.8667, 164)
print(f'sun elevation {EL:.2f} deg, azimuth {AZ:.1f} deg', flush=True)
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
res = {}
for arg in sys.argv[1:]:
    tx, ty = map(int, arg.split('_')); M = 100.0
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
    gr = (c == 2) & np.isfinite(hag); off = np.nanmedian(hag[gr]); hag = hag - off  # datum (single tile offset)
    nx, ny = int(ux1 - ux0), int(uy1 - uy0)
    I = np.clip((ux - ux0).astype(int), 0, nx - 1); J = np.clip((uy - uy0).astype(int), 0, ny - 1)
    v = np.isfinite(hag) & (nr > 1)
    can = np.zeros((ny, nx), np.float32); np.maximum.at(can, (J[v], I[v]), np.clip(hag[v], 0, 60))
    have = np.zeros((ny, nx), bool); have[J, I] = True
    gx, gy = np.meshgrid(ux0 + 0.5 + np.arange(nx), uy0 + 0.5 + np.arange(ny))
    dtm = ground(gx.ravel(), gy.ravel()).reshape(ny, nx)
    dsm = dtm + can
    dsm3 = dtm + np.where(can > 3, can, 0)  # trees only (over 3 m): the stand's crowns; shrubs 0.5 to 3 m cast the rest
    # march toward the sun (azimuth from north, clockwise): +x east, +y north (row index grows with y)
    sx, sy = math.sin(math.radians(AZ)), math.cos(math.radians(AZ)); tz = math.tan(math.radians(EL))
    sh_c = np.zeros((ny, nx), bool); sh_3 = np.zeros((ny, nx), bool); sh_t = np.zeros((ny, nx), bool)
    jj, ii = np.mgrid[0:ny, 0:nx]
    for d in np.arange(0.7, 80.0, 0.7):
        si = np.clip(np.round(ii + d * sx).astype(int), 0, nx - 1); sj = np.clip(np.round(jj + d * sy).astype(int), 0, ny - 1)
        ray = dtm + d * tz
        sh_t |= dtm[sj, si] > ray + 0.3
        sh_c |= dsm[sj, si] > ray + 0.3
        sh_3 |= dsm3[sj, si] > ray + 0.3
    groundcol = have & (can <= 0.5) & np.isfinite(dtm)
    rows = []
    sel_c = np.argwhere(c1 & (lat > 0))
    cx, cy = utm.transform(lon[c1], lat[c1]); jc, ic = np.nonzero(c1)
    inside = (cx > tx * 1000) & (cx < tx * 1000 + 1000) & (cy > ty * 1000) & (cy < ty * 1000 + 1000)
    for xx, yy, j, i in zip(cx[inside], cy[inside], jc[inside], ic[inside]):
        a, b = int(xx - ux0), int(yy - uy0); s = (slice(b - 19, b + 19), slice(a - 19, a + 19))
        gcol = groundcol[s]; lit_t = gcol & ~sh_t[s]
        if lit_t.sum() < 200: continue
        tree = (can[s][have[s]] > 3).mean(); h36 = ((can[s] > 3) & (can[s] <= 6))[have[s]].mean(); hgt6 = (can[s] > 6)[have[s]].mean()
        rows.append((j, i, lat[j, i], lon[j, i], tree, h36, hgt6, (sh_c[s] & lit_t).sum() / lit_t.sum(), sh_t[s][gcol].mean(), gcol.mean(), (sh_3[s] & lit_t).sum() / lit_t.sum()))
    R = np.array(rows); res[arg] = R; np.save(f'{OUT}/{arg}.npy', R)
    print(f'tile {arg}: {len(R)} class 1 cells; tree {R[:, 4].mean():.3f} (3-6 m {R[:, 5].mean():.3f}, >6 m {R[:, 6].mean():.3f}); canopy-shadowed share of terrain-lit ground {R[:, 7].mean():.3f} (trees over 3 m only {R[:, 10].mean():.3f}); terrain-shadowed ground {R[:, 8].mean():.3f}', flush=True)
