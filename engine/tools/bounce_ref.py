#!/usr/bin/env python3
"""CPU truth for landscape bounce light (ADR 0171): how much light does shaded land get from
the land around it, against the sky, and how much of it does the resolve's estimate give?
Uniform sky, Lambert ground, USGS 1 m lidar at CELL m, two bounces (the second as sky and sun
times a local gain). Prints one JSON line per case. usage: bounce_ref.py"""
import json, sys
import numpy as np, rasterio
from rasterio.windows import from_bounds
from rasterio.warp import reproject, Resampling
from scipy.ndimage import map_coordinates
D = '/data/stw/raw/usgs_3dep_1m/USGS_1M_12_%s_UT_2023SaltLakeCo_C24.tif'
CELL = 20.0; E0, E1, N0, N1 = 430000, 440000, 4494000, 4508000
W, H = int((E1-E0)/CELL), int((N1-N0)/CELL)
rng = np.random.default_rng(1)
def dem():
    z = np.full((H, W), np.nan, 'f4')
    dst = rasterio.transform.from_origin(E0, N1, CELL, CELL)
    for t in ('x43y450', 'x43y451'):
        with rasterio.open(D % t) as s:
            a = np.full((H, W), np.nan, 'f4')
            reproject(rasterio.band(s, 1), a, dst_transform=dst, dst_crs=s.crs, dst_nodata=np.nan, resampling=Resampling.average)
            z = np.where(np.isnan(z), a, z)
    wc = np.zeros((H, W), 'u1')
    with rasterio.open(D % 'x43y450') as s: crs = s.crs
    with rasterio.open('/data/stw/raw/esa_worldcover/worldcover2021_aoi_x43y450.tif') as s:
        reproject(rasterio.band(s, 1), wc, dst_transform=dst, dst_crs=crs, resampling=Resampling.mode)
    return z, wc
z, wc = dem(); ok = np.isfinite(z); z = np.where(ok, z, np.nanmin(z))
gy, gx = np.gradient(z, CELL); n = np.dstack([-gx, gy, np.ones_like(z)]); n /= np.linalg.norm(n, axis=2, keepdims=True)  # x east, y north, row down
yy, xx = np.mgrid[0:H, 0:W].astype('f4')
def zat(x, y): return map_coordinates(z, [y.ravel(), x.ravel()], order=1, mode='nearest').reshape(x.shape)
STEPS = []; t = 0.8
while t < 12000/CELL: STEPS.append(t); t = max(t*1.07, t+0.8) if t < 12 else t*1.07
def sunvis(l):
    v = np.ones((H, W), bool); h = np.hypot(l[0], l[1])
    for s in np.arange(1.0, 6000/CELL, 1.0):
        x = xx + l[0]/h*s; y = yy - l[1]/h*s
        zr = z + s*CELL*l[2]/h
        if (zr > z.max()).all(): break
        v &= ~((zat(x, y) > zr + 1.0) & (x >= 0) & (x < W) & (y >= 0) & (y < H))
    return v
def skyvis():
    V = np.zeros((H, W), 'f4')
    for k in range(16):
        a = 2*np.pi*k/16; d = (np.sin(a), np.cos(a)); h = np.zeros((H, W), 'f4')
        for s in STEPS[::2]: h = np.maximum(h, (zat(xx+d[0]*s, yy-d[1]*s) - z)/(s*CELL))
        ang = np.arctan(h); nd = n[..., 0]*d[0]+n[..., 1]*d[1]; nu = n[..., 2]
        aa = np.maximum(ang, np.arctan2(-nd, nu))
        V += np.maximum(nd*(np.pi/4-.5*aa-.25*np.sin(2*aa)) + nu*.5*np.cos(aa)**2, 0)
    return V/8
V = skyvis()
def gather(idx, l, vis, rho, S, K, m=256):
    """per receiver: sky share, bounce rgb split by hit distance, engine estimate"""
    r, c = idx; N = n[r, c]; M = len(r)
    u1, u2 = rng.random((M, m)), rng.random((M, m)); ph = 2*np.pi*u2; rr = np.sqrt(u1)
    a = np.where(np.abs(N[:, 2:]) < .99, [[0, 0, 1.]], [[1., 0, 0]]); T = np.cross(N, a); T /= np.linalg.norm(T, axis=1, keepdims=True); B = np.cross(N, T)
    d = (rr*np.cos(ph))[..., None]*T[:, None] + (rr*np.sin(ph))[..., None]*B[:, None] + np.sqrt(1-u1)[..., None]*N[:, None]
    x = np.repeat(c[:, None], m, 1).astype('f4'); y = np.repeat(r[:, None], m, 1).astype('f4'); z0 = z[r, c][:, None] + 2.0
    hit = np.zeros((M, m), 'f4'); hx = np.zeros((M, m), int); hy = hx.copy(); live = np.ones((M, m), bool)
    hl = np.hypot(d[..., 0], d[..., 1]) + 1e-6
    for s in STEPS:
        q = s/np.maximum(1, 0*hl+1)     # step along the ray in cells
        X = x+d[..., 0]*q; Y = y-d[..., 1]*q; Z = z0+d[..., 2]*q*CELL
        inside = (X >= 0) & (X < W-1) & (Y >= 0) & (Y < H-1)
        h = live & inside & (zat(X, Y) > Z)
        hit[h] = s*CELL; hx[h] = np.rint(X[h]); hy[h] = np.rint(Y[h]); live &= ~h
    E = (n[hy, hx] @ l).clip(0)[..., None]*vis[hy, hx][..., None]*S + V[hy, hx][..., None]*K
    # second bounce: the surroundings of the hit send back rho x (1 - V) of a like irradiance
    g = 1/(1-rho[hy, hx]*(1-V[hy, hx][..., None])); L = rho[hy, hx]*E*g*(hit > 0)[..., None]
    sky = live.mean(1); out = [((hit > lo) & (hit <= hi))[..., None]*L for lo, hi in ((0, 100), (100, 1000), (1000, 1e9))]
    return sky, [o.mean(1) for o in out]
def engine(idx, l, rho, S, K):
    r, c = idx; N = n[r, c]; nu = N[:, 2]; ik = np.zeros(len(r)); dv = ik.copy(); dc = ik.copy()
    for k in range(16):
        a = 2*np.pi*k/16; d = np.array([np.sin(a), np.cos(a)]); h = np.full(len(r), -9., 'f4')
        for s in STEPS: h = np.maximum(h, (zat(c+d[0]*s, r-d[1]*s) - z[r, c])/(s*CELL))
        nd = N[:, 0]*d[0]+N[:, 1]*d[1]; ht = np.arctan2(-nd, nu)
        f = lambda A: nd*(np.pi/4-.5*A-.25*np.sin(2*A))+nu*.5*np.cos(A)**2
        i, i0 = f(np.maximum(np.arctan(h), ht)).clip(0), f(np.maximum(ht, 0)); q = (i0-i).clip(0)
        ik += i; dv += q; dc += q*max((l[2]-(d@l[:2]))*.7071, 0)
    v = ik/8; w = dc/np.maximum(dv, 1e-6); v0 = np.maximum(.5*(1+nu), .05)
    b = rho[r, c]*(S*w[:, None]+.5*K)/K
    hemi = (.6+.4*nu)[:, None]*K
    return hemi*np.clip((v[:, None]+np.maximum(v0-v, 0)[:, None]*b)/v0[:, None], 0, 1.25)
lut = np.full((256, 3), [.13, .11, .07]); lut[10] = [.045, .055, .025]; lut[20] = [.07, .075, .035]; lut[30] = [.19, .15, .08]; lut[60] = [.24, .21, .153]
rock = np.broadcast_to(np.array([.24, .21, .153]), (H, W, 3))
cover = lut[wc]; steep = n[..., 2] < np.cos(np.radians(38)); cover = np.where((steep & (wc != 10))[..., None], rock, cover)
snow = np.where(((wc == 10) | (n[..., 2] < np.cos(np.radians(50))))[..., None], cover, .85)
# S and K: W/m2 green from stw logs, red and blue by the measured clear-sky ratios of direct and diffuse light
cases = {'vv014-evening': (283, 21, (118, 113, 92), (8.6, 12.8, 19.5)), 'afternoon': (225, 64, (160, 156, 140), (20, 28.8, 40)), 'winter-noon': (180, 27, (130, 125, 105), (9.5, 14, 21))}
for name, (az, el, S, K) in cases.items():
    a, e = np.radians([az, el]); l = np.array([np.sin(a)*np.cos(e), np.cos(a)*np.cos(e), np.sin(e)]); S, K = np.array(S, float), np.array(K, float)
    vis = sunvis(l); lit = vis & (n @ l > 0)
    m = 60; box = np.zeros((H, W), bool); box[m:-m, m:-m] = 1
    shade = np.argwhere(ok & box & ~lit & (n[..., 2] < np.cos(np.radians(25))) & (z > 1700))
    pick = shade[rng.choice(len(shade), min(1500, len(shade)), replace=False)]; idx = (pick[:, 0], pick[:, 1])
    for gname, rho in (('rock', rock), ('cover', cover), ('snow', snow)):
        if (gname == 'snow') != (name == 'winter-noon'): continue
        sky, parts = gather(idx, l, vis, rho, S, K); tot = sum(parts); base = sky[:, None]*K; eng = engine(idx, l, rho, S, K)
        q = lambda a: [round(float(x), 3) for x in np.percentile(a, [10, 50, 90])]
        print(json.dumps(dict(case=name, ground=gname, shade_share=round(float((~lit & ok).sum()/ok.sum()), 3), sky_vis=q(sky),
            bounce_over_sky_g=q(tot[:, 1]/base[:, 1]), bounce_over_sky_mean_rgb=[round(float(x), 3) for x in tot.mean(0)/base.mean(0)],
            by_distance_mean_g=[round(float(p[:, 1].mean()/base[:, 1].mean()), 3) for p in parts],
            engine_over_truth_rgb=[round(float(x), 3) for x in eng.mean(0)/(base+tot).mean(0)], engine_err_p10_p50_p90_g=q(eng[:, 1]/(base+tot)[:, 1]))), flush=True)
