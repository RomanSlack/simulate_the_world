"""Class 1 f against forest1 lidar bare share (pod: /workspace/chm_rows.npy west face, chm_rows2.npy east face; built by hag.py / hag2.py).
Prints the field f and the window-1 NDVI fit (veg = -0.226 + 1.394 NDVI) on both windows."""
import numpy as np
z = np.load('/workspace/stw/derived/geology/rock/v2/diag.npz')
lat, lon, alb, f, cl, li, mu, ndv, ci = (z[n] for n in ['lat', 'lon', 'alb', 'f', 'cliff', 'lith', 'mu', 'ndvi', 'cos_i'])
okc = np.isfinite(alb[..., 0]) & (alb[..., 3] > 0.99)
def cells(a0, a1, b0, b1, R):
    cs = (li >= 2) & (cl > 0.2) & okc & (f > 0) & (lat > a0) & (lat < a1) & (lon > b0) & (lon < b1)
    key = {(round(float(a), 5), round(float(b), 5), round(float(c), 4)): float(n) for a, b, c, n in zip(f[cs], cl[cs], mu[cs], ndv[cs])}
    n = np.array([key.get((round(float(r[0]), 5), round(float(r[1]), 5), round(float(r[2]), 4)), np.nan) for r in R])
    return n
for name, w, fn in (("w1 west", (40.6590, 40.6644, -111.7830, -111.7759), "chm_rows"), ("w2 east", (40.6487, 40.6541, -111.7502, -111.7431), "chm_rows2")):
    R = np.load(f'/workspace/{fn}.npy'); n = cells(*w, R); ok = np.isfinite(n)
    fn_ = np.clip(1 - (-0.226 + 1.394 * n[ok]), 0, 0.97); bare = R[ok, 7]
    print(f"{name}: matched {ok.sum()}/{len(R)} ndvi {n[ok].mean():.3f} cos_i {R[ok,3].mean():.2f} | lidar bare {bare.mean():.3f} | field f {R[ok,0].mean():.3f} rms {np.sqrt(((R[ok,0]-bare)**2).mean()):.3f} | ndvi rule f {fn_.mean():.3f} rms {np.sqrt(((fn_-bare)**2).mean()):.3f} r {np.corrcoef(fn_, bare)[0,1]:.2f}")
    if name.startswith("w2"):
        p = np.polyfit(n[ok], 1 - bare, 1); print(f"  w2 own fit veg = {p[1]:.3f} + {p[0]:.3f} ndvi")
