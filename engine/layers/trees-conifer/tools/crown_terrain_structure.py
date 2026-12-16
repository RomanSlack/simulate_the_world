"""trees-conifer (forest1): where the 2013 lidar's crowns stand relative to the terrain's structure, per 1 km tile.
Crowns and DTM from crown_shape_chm.chm_tile (margin 60 m). Terrain descriptors on the 1 m DTM, each a box mean:
  tpi7, tpi30, tpi100: DTM minus its mean over a (2k + 1) m box (positive on convex ledge lips and ribs, negative
                       in gullies and at ledge feet);
  curv7, curv30, curv100: Laplacian of the DTM box-smoothed over (2k + 1) m, with step k (1/m; negative convex);
  slope2: slope of the DTM smoothed over 5 m (degrees); brk: slope2 minus the slope smoothed over 31 m (negative on
          ledges and benches flatter than the face around them).
Writes struct/<tile>.npz over the tile's own 1000 x 1000 m (float16): the descriptors, the class 1 window mask (cell
+-19 m), the cell's crown density per m^2 (crowns over 3 m in its window / its window area) and the crown tops (row, column in
m from the tile's corner), the ground-return density (class 2 returns per m^2 over 7 x 7 m: the DTM is interpolated
where it is low, so a bias test) and control points (the tops shifted 10 to 20 m in a hashed direction, kept inside
the window). Usage: crown_terrain_structure.py TX_TY [...] (pod: PYTHONPATH=/workspace/pylib)"""
import sys, os, math
import numpy as np
sys.argv, ARGS = sys.argv[:1], sys.argv[1:]
import crown_shape_chm as C
OUT = '/workspace/stw/derived/geology/lidar_canopy/v2/struct'; os.makedirs(OUT, exist_ok=True)
def box(a, k):
    """Mean over a (2k + 1)^2 box, NaN-aware, edges by available samples (integral images)."""
    v = np.isfinite(a); z = np.where(v, a, 0.0)
    def s(x):
        p = np.pad(x, ((k + 1, k), (k + 1, k))).cumsum(0).cumsum(1)
        return p[2 * k + 1:, 2 * k + 1:] - p[:-2 * k - 1, 2 * k + 1:] - p[2 * k + 1:, :-2 * k - 1] + p[:-2 * k - 1, :-2 * k - 1]
    n = s(v.astype(np.float64))
    return np.where(n > 0, s(z) / np.maximum(n, 1), np.nan)
def slope(d):
    gy, gx = np.gradient(d)
    return np.degrees(np.arctan(np.hypot(gx, gy)))
for arg in ARGS:
    tx, ty = map(int, arg.split('_')); M = 120
    T = C.chm_tile(arg, float(M))
    dtm, can, have, lab, top = T['dtm'], T['can'], T['have'], T['lab'], T['top']
    D = {f'tpi{k}': dtm - box(dtm, k) for k in (7, 30, 100)}
    for k in (7, 30, 100):
        sm = box(dtm, k); lap = np.full(sm.shape, np.nan)
        lap[k:-k, k:-k] = (sm[2 * k:, k:-k] + sm[:-2 * k, k:-k] + sm[k:-k, 2 * k:] + sm[k:-k, :-2 * k] - 4 * sm[k:-k, k:-k]) / (k * k)
        D[f'curv{k}'] = lap
    D['gdens'] = box(T['gcount'].astype(np.float64), 3)
    s2 = slope(box(dtm, 2)); D['slope2'] = s2; D['brk'] = s2 - slope(box(dtm, 15))
    seeds = np.array([(j, i) for j, i in np.argwhere(lab > 0) if can[j, i] == top[lab[j, i]] and can[j, i] > 3])
    sl = (slice(M, M + 1000), slice(M, M + 1000))
    win = np.zeros(dtm.shape, bool); dens = np.zeros(dtm.shape, np.float32)
    cx, cy = C.utm.transform(C.lon[C.c1], C.lat[C.c1])
    inside = (cx > tx * 1000) & (cx < tx * 1000 + 1000) & (cy > ty * 1000) & (cy < ty * 1000 + 1000)
    seedgrid = np.zeros(dtm.shape, bool)
    if len(seeds): seedgrid[seeds[:, 0], seeds[:, 1]] = True
    for xx, yy in zip(cx[inside], cy[inside]):
        a, b = int(xx - T['ux0']), int(yy - T['uy0']); s = (slice(b - 19, b + 19), slice(a - 19, a + 19))
        if have[s].mean() < 0.5: continue
        win[s] = True; dens[s] = seedgrid[s].sum() / seedgrid[s].size
    tops = seeds - M; tops = tops[(tops >= 0).all(1) & (tops < 1000).all(1)]
    rng = np.random.default_rng(tx * 7919 + ty); ang = rng.random(len(tops)) * 2 * np.pi; dist = 10 + 10 * rng.random(len(tops))
    ctl = np.round(tops + np.stack([np.sin(ang), np.cos(ang)], 1) * dist[:, None]).astype(int)
    okc = (ctl >= 0).all(1) & (ctl < 1000).all(1); ctl = ctl[okc]; ctl = ctl[win[sl][ctl[:, 0], ctl[:, 1]]]
    np.savez_compressed(f'{OUT}/{arg}.npz', **{k: v[sl].astype(np.float16) for k, v in D.items()}, win=win[sl], dens=dens[sl],
                        tops=tops.astype(np.int16), ctl=ctl.astype(np.int16), have=have[sl])
    w = win[sl]; t = seedgrid[sl] & w
    c_ = np.zeros(w.shape, bool); c_[ctl[:, 0], ctl[:, 1]] = True
    print(f'tile {arg}: class 1 window {w.mean():.3f} of tile, {t.sum()} crown tops, {c_.sum()} controls; ' + '; '.join(f'{k} tops {np.nanmean(D[k][sl][t]):+.3f} ctl {np.nanmean(D[k][sl][c_]):+.3f} win {np.nanmean(D[k][sl][w]):+.3f}' for k in ['tpi7', 'tpi30', 'tpi100', 'curv30', 'brk', 'gdens']), flush=True)
