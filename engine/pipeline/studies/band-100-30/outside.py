"""The fill on real level-19 pages outside the lidar area, against the 0.5 m lidar tiles there.
    python outside.py PAGES_DIR libffi.so TILE.tif ...     (tiles without holes, 1 km)"""
import ctypes, sys
import numpy as np
from band import Pages, windows, octaves, UTM, TO_ITRF, cells, cr
from residual import grad, M

P, F = Pages(sys.argv[1], 19), ctypes.CDLL(sys.argv[2]).fill_c
F.argtypes = [ctypes.c_size_t, ctypes.c_uint32, ctypes.c_uint32] + [ctypes.c_void_p] * 3 + [ctypes.c_uint32]
metric = np.array([M[0, 0], M[1, 0], M[0, 1], M[1, 1]], np.float32)
Q = 136


def at(grid, x, y):
    x0, y0 = np.floor(x).astype(int), np.floor(y).astype(int)
    wx, wy = cr(x - x0), cr(y - y0)
    return sum(wy[b] * sum(wx[a] * grid[y0 - 1 + b, x0 - 1 + a] for a in range(4)) for b in range(4))


tot = {}
for path in sys.argv[3:]:
    for w, dx, e0, n0 in windows(path, 1024):
        b = int(round(8 / dx)); m = w.shape[0] // b
        lid = w[:m * b, :m * b].reshape(m, b, m, b).mean((1, 3)).astype(float)
        g = (np.arange(m * 2) + .5) * 4
        E, N = np.meshgrid(e0 + g, n0 - g)
        lon, lat = UTM.transform(E, N)
        lon, lat, _, _ = TO_ITRF.transform(lon, lat, np.full(lon.shape, 1500.), np.full(lon.shape, 2020.))
        fi, fj = cells(lat, lon, 19)
        i0, j0 = int(fi.min()) - Q - 4, int(fj.min()) - Q - 4
        n = int(max(fi.max() - i0, fj.max() - j0)) + Q + 6
        H = np.empty((n, n), np.float32)
        for y in range(n):  # page by page would be quicker, but a window is only 300 cells
            for k in range(i0 // 64, (i0 + n - 1) // 64 + 1):
                a, z = max(k * 64, i0), min(k * 64 + 64, i0 + n)
                p = P.at[(k, (j0 + y) // 64)]
                H[y, a - i0:z - i0] = P.dir["o"][p] + P.dir["s"][p] * P.q[p][(j0 + y) % 64 + 2, a - k * 64 + 2:z - k * 64 + 2].astype(np.float64)
        A = np.empty_like(H)
        F(n, i0, j0, metric.ctypes.data, H.ctypes.data, A.ctypes.data, 1)
        x, y = fi - i0 - .5, fj - j0 - .5
        mean = lambda v: v.reshape(m, 2, m, 2).mean((1, 3))
        glo, fil = mean(at(H.astype(float), x, y)), mean(at((H + A).astype(float), x, y))
        o1, o2 = (octaves(lid, h, 8., (152, 76, 38, 19)) for h in (glo, fil))
        gy, gx = np.gradient(lid, 8.); s = np.degrees(np.arctan(np.median(np.hypot(gx, gy))))
        sl = lambda h: " ".join("%5.1f" % v for v in np.degrees(np.arctan(np.quantile(np.hypot(*np.gradient(h, 8.)), [.5, .9, .99]))))
        print(path.split("/")[-1][:-4], "%.0f deg |" % s, " | ".join("%s m: lidar %.2f GLO %.2f fill %.2f" % (k, o1[k][0], o1[k][1], o2[k][1]) for k in o1), "| slope p50 p90 p99", sl(lid), "/", sl(glo), "/", sl(fil), flush=True)
