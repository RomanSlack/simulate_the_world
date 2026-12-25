"""Relief and colour at wavelengths of 3 to 10 m, together: 1 m lidar beside NAIP air photos (0.6 m).

    python band_10_3.py scan LIDAR_DIR OUT.jsonl          512 m windows of the 1 m tiles, their numbers
    python band_10_3.py fetch WINDOWS.json DIR YEAR       the NAIP picture of each window (public domain, needs rasterio)
    python band_10_3.py measure WINDOWS.json LIDAR_DIR DIR OUT.jsonl [K/N]   (part K of N, to run side by side)

WINDOWS.json: [[name, file, east, north], ...] window centres, UTM 12 N. A window is 512 m wide. Split as
in landform_stats.py: (E_km + N_km) % 3 == 0 is "test".

The photo holds light as well as colour. `measure` finds the hour of the flight, moves each 128 m tile of the
photo onto the relief by its light alone, leaves out shadow and tiles it cannot place (correlation under
0.25), and divides sun and sky out. What stays is colour. `light` is the control: how well the photo follows
the relief's own shading at 3 to 10 m before that division. Where it is low, a missing link says nothing.
`null` is the same link with the relief turned by 180 degrees: what chance gives.
"""
import json
import os
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor

import numpy as np
import tifffile
from scipy import ndimage

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from landform_stats import load, numbers, window

SIZE = 512
PC = "https://planetarycomputer.microsoft.com/api"


def fetch(name, e, n, out, year):
    """The window with 16 m around it, 1 m cells (area means), from the year's 0.6 m orthophoto."""
    import rasterio
    from rasterio.enums import Resampling
    from rasterio.vrt import WarpedVRT
    from rasterio.warp import transform_bounds
    path, r = f"{out}/{name}.tif", SIZE / 2 + 16
    if os.path.exists(path):
        return True
    x0, y0, x1, y1 = transform_bounds("EPSG:26912", "EPSG:4326", e - r, n - r, e + r, n + r)
    q = dict(collections=["naip"], bbox=[x0, y0, x1, y1], limit=20, query={"naip:year": {"eq": year}})
    ask = urllib.request.Request(f"{PC}/stac/v1/search", json.dumps(q).encode(), {"Content-Type": "application/json"})
    token = json.load(urllib.request.urlopen(f"{PC}/sas/v1/token/naip", timeout=60))["token"]
    for f in json.load(urllib.request.urlopen(ask, timeout=60))["features"]:
        b = f["bbox"]
        if b[0] < x0 and b[1] < y0 and b[2] > x1 and b[3] > y1:
            with rasterio.open(f["assets"]["image"]["href"] + "?" + token) as d, WarpedVRT(d, crs="EPSG:26912", resampling=Resampling.average) as v:
                w = rasterio.windows.from_bounds(e - r, n - r, e + r, n + r, v.transform)
                a = v.read(window=w, out_shape=(4, SIZE + 32, SIZE + 32), resampling=Resampling.average)
            if (a == 0).all(0).mean() < 0.001:
                tifffile.imwrite(path, np.moveaxis(a, 0, -1))
                return True
    return False


def band(x, a, b, m=None):
    """Wavelengths a to b metres: difference of Gaussians (sigma = wavelength / 5), masked."""
    m = np.ones_like(x) if m is None else m.astype(float)
    g = lambda s: ndimage.gaussian_filter(x * m, s) / np.maximum(ndimage.gaussian_filter(m, s), 1e-3)
    return g(a / 5) - g(b / 5)


def normals(h):
    gy, gx = np.gradient(h)
    n = np.stack([-gx, gy, np.ones_like(h)])          # east, north, up; rows run south
    return n / np.linalg.norm(n, axis=0), gx, -gy


def sun(hour):
    """Direction (east, north, up) at 40.6 N, hours from noon. DECLINATION: 8 degrees fits the flights of
    August and September 2018, -21 those of November 2021."""
    d, f, t = np.radians(float(os.environ.get("DECLINATION", 8))), np.radians(40.6), np.radians(15.0 * hour)
    return np.array([-np.cos(d) * np.sin(t), np.sin(d) * np.cos(f) - np.cos(d) * np.sin(f) * np.cos(t),
                     np.sin(d) * np.sin(f) + np.cos(d) * np.cos(f) * np.cos(t)])


def lit_by(h, s, dx):
    """1 where nothing in the window stands between the ground and the sun."""
    flat = np.hypot(s[0], s[1])
    ok, top = np.ones(h.shape, bool), h.max()
    yy, xx = np.indices(h.shape)
    for k in range(1, 48):
        t = dx * k * (1 + k / 24)
        y, x = np.rint(yy - s[1] / flat * t / dx).astype(int), np.rint(xx + s[0] / flat * t / dx).astype(int)
        inside = (y >= 0) & (x >= 0) & (y < h.shape[0]) & (x < h.shape[1])
        ok &= ~inside | (h[y.clip(0, h.shape[0] - 1), x.clip(0, h.shape[1] - 1)] < h + t * s[2] / flat + 0.5)
    return ok


def corr2(a, b):
    a, b = a - a.mean(), b - b.mean()
    return float((a * b).sum() / np.sqrt((a * a).sum() * (b * b).sum() + 1e-20))


def measure(name, h, rgbn):
    """h: 512 x 512 m at 1 m. rgbn: 544 x 544 x 4, the same window with 16 m around it."""
    lin = np.where(rgbn <= 10, rgbn / 3294.6, ((rgbn / 255.0 + 0.055) / 1.055) ** 2.4)
    Y0 = lin[..., :3] @ [0.2126, 0.7152, 0.0722]
    n, gx, gn = normals(h)
    # the sun of the flight: the hour of the day whose light the photo follows best
    n4, soft = n[:, ::4, ::4], ndimage.gaussian_filter(Y0, 1.5)
    best = None
    for hour in np.arange(-3.0, 3.1, 0.5):
        s = sun(hour)
        d = np.maximum(np.tensordot(s, n4, 1), 0) * lit_by(h[::4, ::4], s, 4.0)
        d = (d - d.mean()) / d.std()
        for dy in range(-8, 9, 4):
            for dx in range(-8, 9, 4):
                r = corr2(d, soft[16 + dy:528 + dy:4, 16 + dx:528 + dx:4])
                if best is None or r > best[0]:
                    best = (r, hour, (dy, dx))
    s = sun(best[1])
    direct = np.maximum(np.tensordot(s, n, 1), 0) * lit_by(h, s, 1.0)
    # then the shift of every 128 m tile, by the light of wavelengths from 5 to 40 m only
    wide, tiles = band(np.log(0.3 + direct), 5, 40), []
    lnY = np.log(np.maximum(ndimage.gaussian_filter(Y0, 0.6), 1e-3))
    lnY = ndimage.gaussian_filter(lnY, 1) - ndimage.gaussian_filter(lnY, 8)
    p = np.zeros((512, 512, 4))
    for ty in range(0, 512, 128):
        for tx in range(0, 512, 128):
            w, t = wide[ty:ty + 128, tx:tx + 128], None
            for dy in range(max(best[2][0] - 5, -14), min(best[2][0] + 5, 14) + 1):
                for dx in range(max(best[2][1] - 5, -14), min(best[2][1] + 5, 14) + 1):
                    r = corr2(w, lnY[16 + ty + dy:144 + ty + dy, 16 + tx + dx:144 + tx + dx])
                    if t is None or r > t[0]:
                        t = (r, dy, dx)
            tiles.append(t)
            p[ty:ty + 128, tx:tx + 128] = lin[16 + ty + t[1]:144 + ty + t[1], 16 + tx + t[2]:144 + tx + t[2]]
    good = np.array([t[0] for t in tiles]).reshape(4, 4).repeat(128, 0).repeat(128, 1) > 0.25
    Y = p[..., :3] @ [0.2126, 0.7152, 0.0722]
    ndvi = (p[..., 3] - p[..., 0]) / np.maximum(p[..., 3] + p[..., 0], 1e-4)
    slope = np.degrees(np.arctan(np.hypot(gx, gn)))
    lit = direct > 0.25
    a2 = np.stack([direct, 0.5 + 0.5 * n[2]], -1)          # sun and sky; the sky at least 12% of the sun
    k = np.linalg.lstsq(a2[lit & good], Y[lit & good], rcond=None)[0] if (lit & good).sum() > 500 else [1, 0.15]
    shade = np.maximum(a2 @ [max(k[0], 1e-3), max(k[1], 0.12 * max(k[0], 1e-3))], 1e-3)
    la = np.log(np.maximum(Y, 1e-3) / shade)
    red = np.log(np.maximum(p[..., 0], 1e-3) / np.maximum(p[..., 2], 1e-3))
    z = band(h, 3.2, 9.6)
    lap = -ndimage.laplace(ndimage.gaussian_filter(h, 1.2))   # + on ribs, - in hollows
    s_loc = np.hypot(*np.gradient(ndimage.gaussian_filter(h, 0.8)))
    st = s_loc - ndimage.gaussian_filter(s_loc, 3.0)      # steeper (+) or flatter (-) than its 10 m around
    out = []
    kinds = dict(rock=(slope > 42) & (ndimage.gaussian_filter(ndvi, 4) < 0.18),
                 mixed=(slope > 35) & (ndimage.gaussian_filter(ndvi, 4) >= 0.18),
                 stones=(slope <= 40) & (slope > 22) & (ndimage.gaussian_filter(ndvi, 4) < 0.10),
                 slope=(slope <= 35) & (slope > 12) & (ndimage.gaussian_filter(ndvi, 4) >= 0.10),
                 flat=slope < 8)
    e = slice(12, -12)
    for kind, m in kinds.items():
        m = m & lit & good
        core = m[e, e]
        if core.sum() < 6000:
            continue
        q = lambda f: np.asarray(f)[e, e][core]
        ca = band(la, 3.2, 9.6, m)
        cg = band(ndvi, 3.2, 9.6, m)
        cr = band(red, 3.2, 9.6, m)
        corr = lambda a, b: round(float(np.corrcoef(q(a), q(b))[0, 1]), 3)
        flip = lambda f: f[::-1, ::-1]
        green = ndvi > 0.20
        qs = np.quantile(q(z), [.2, .4, .6, .8])
        qi = np.digitize(q(z), qs)
        zq = np.digitize(q(st), np.quantile(q(st), [.2, .4, .6, .8]))
        row = dict(name=name, kind=kind, share=round(float(core.mean()), 3), hour=float(best[1]), sky=round(float(k[1] / max(k[0], 1e-3)), 2), tiles_r=round(float(np.median([t[0] for t in tiles])), 2),
                   light=corr(band(np.log(np.maximum(Y, 1e-3)), 3.2, 9.6, m), band(np.log(shade), 3.2, 9.6, m)), light_sd=round(float(np.std(q(band(np.log(shade), 3.2, 9.6, m)))), 4), photo_sd=round(float(np.std(q(band(np.log(np.maximum(Y, 1e-3)), 3.2, 9.6, m)))), 4),
                   slope=round(float(np.median(q(slope))), 1),
                   relief=[round(float(np.std(q(band(h, a, 2 * a)))), 4) for a in (2, 3.2, 4.8, 6.4, 12.8, 25.6)],
                   tone=[round(float(np.std(q(band(la, a, 2 * a, m)))), 4) for a in (2, 3.2, 4.8, 6.4, 12.8, 25.6)],
                   relief_band=round(float(np.std(q(z))), 4), tone_band=round(float(np.std(q(ca))), 4),
                   ndvi_band=round(float(np.std(q(cg))), 4), warm_band=round(float(np.std(q(cr))), 4),
                   green=round(float(q(green).mean()), 3),
                   tone_height=corr(ca, z), tone_height_null=corr(ca, flip(z)), tone_rib=corr(ca, band(lap, 3.2, 9.6)),
                   tone_steep=corr(ca, st), tone_steep_null=corr(ca, flip(st)),
                   green_height=corr(cg, z), green_height_null=corr(cg, flip(z)), green_steep=corr(cg, st), warm_height=corr(cr, z),
                   green_by_height=[round(float(q(green)[qi == i].mean()), 3) for i in range(5)],
                   tone_by_height=[round(float(q(ca)[qi == i].mean()), 4) for i in range(5)],
                   green_by_steep=[round(float(q(green)[zq == i].mean()), 3) for i in range(5)],
                   tone_by_steep=[round(float(q(ca)[zq == i].mean()), 4) for i in range(5)])
        out.append(row)
    return out


if __name__ == "__main__":
    cmd = sys.argv[1]
    if cmd == "scan":
        with open(sys.argv[3], "a") as f:
            for t in sorted(os.listdir(sys.argv[2])):
                if not t.endswith(".tif"):
                    continue
                h, dx, e0, n0 = load(f"{sys.argv[2]}/{t}")
                for n in np.arange(n0 - 256, n0 - h.shape[0] * dx, -SIZE):
                    for e in np.arange(e0 + 256, e0 + h.shape[1] * dx, SIZE):
                        w = window(h, dx, e0, n0, e, n, SIZE)
                        if w is not None:
                            gy, gx = np.gradient(w[::2, ::2], 2.0)
                            s = np.degrees(np.arctan(np.hypot(gx, gy)))
                            f.write(json.dumps(dict(file=t, e=float(e), n=float(n), elev=float(w.mean()), slope=float(np.median(s)),
                                                    steep=float((s > 45).mean()))) + "\n")
                f.flush()
    else:
        wins = json.load(open(sys.argv[2]))
        if cmd == "fetch":
            with ThreadPoolExecutor(4) as pool:
                print(sum(p for p in pool.map(lambda w: fetch(w[0], w[2], w[3], sys.argv[3], sys.argv[4]), wins)), "of", len(wins))
        else:
            tiles = {}
            if len(sys.argv) > 6:
                k, m = map(int, sys.argv[6].split("/"))
                wins = wins[k * len(wins) // m:(k + 1) * len(wins) // m]
            with open(sys.argv[5], "a") as f:
                for name, t, e, n in wins:
                    if not os.path.exists(f"{sys.argv[4]}/{name}.tif"):
                        continue
                    cut = f"{sys.argv[4]}/{name}.npy"      # the lidar window, kept: a tile takes 10 s to open
                    if not os.path.exists(cut):
                        h, dx, e0, n0 = tiles.get(t) or load(f"{sys.argv[3]}/{t}")
                        tiles = {t: (h, dx, e0, n0)}
                        np.save(cut, window(h, dx, e0, n0, e, n, SIZE))
                    w = np.load(cut)
                    split = "test" if (int(e // 1000) + int(n // 1000)) % 3 == 0 else "fit"
                    for r in measure(name, w.astype(float), tifffile.imread(f"{sys.argv[4]}/{name}.tif").astype(float)):
                        f.write(json.dumps(dict(split=split, e=e, n=n, **r)) + "\n")
                        f.flush()
