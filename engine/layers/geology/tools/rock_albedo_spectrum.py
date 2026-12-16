"""Within-rock albedo spectrum of quartzite from NAIP 2018 (0.6 m) with the lidar shading divided out
(trees-conifer-0032, lead's order; terrain5's method: NAIP Y / 1 m lidar hillshade at the NAIP sun).

Pixels: 2.4 m blocks that are lit rock in all 16 NAIP pixels in both the 2018 and the 2016 grid
(terrain5's naip_rock.py grids, $STW_DATA/derived/geology/naip{2018,2016}), on lithology 2
(quartzite-sandstone, the rock field's diag.npz), inside the 1 m lidar DTM tiles
($STW_DATA/tmp/g6_dtm, 1080 px, 40 m margin). Working grid 1.2 m (NAIP 2 x 2 means, DTM bilinear).
Shading is removed by selection, not division: a band is measured only where the 1 m normals are
planar over its window (mean resultant within 6 deg), where any sun lights the rock evenly. Dividing
by a lidar hillshade at a fitted sun made log A noisier than log Y on every tile (NAIP's ortho
registration on steep ground is off by metres), so it was dropped. NAIP DNs are taken as linear.

Spectrum: std of the difference of Gaussian-smoothed log A (masked, normalized convolution), band
(s, 2s) with sigma s in m, on pixels whose 2s neighbourhood is at least 80% rock; over all rock and over
the planar windows only.

  python rock_albedo_spectrum.py OUT.json [NTILES]
"""
import json
import os
import sys
import urllib.request

import numpy as np
from scipy import ndimage
from scipy.spatial import cKDTree

D = os.environ.get("STW_DATA", "/data/stw")
G = f"{D}/derived/geology"
BOX = (40.48, 40.74, -111.86, -111.66)
STAC = "https://planetarycomputer.microsoft.com/api/stac/v1/search"
TOKEN = "https://planetarycomputer.microsoft.com/api/sas/v1/token/naip"
BANDS = [1.2, 2.4, 4.8, 9.6, 19.2]  # sigma (m): band (s, 2s)
W = 1.2


def items(year):  # from geology tools/naip_rock.py (geology/0010-granite-talus-fraction)
    q = {"collections": ["naip"], "bbox": [BOX[2], BOX[0], BOX[3], BOX[1]], "limit": 200,
         "query": {"naip:year": {"eq": str(year)}}}
    req = urllib.request.Request(STAC, json.dumps(q).encode(), {"Content-Type": "application/json"})
    feats = json.load(urllib.request.urlopen(req, timeout=60))["features"]
    tok = json.load(urllib.request.urlopen(TOKEN, timeout=60))["token"]
    return {f["id"]: f["assets"]["image"]["href"] + "?" + tok for f in feats}


def grids(year):
    out = []
    for f in sorted(os.listdir(f"{G}/naip{year}")):
        g = np.load(f"{G}/naip{year}/{f}")
        out.append((f[:-4], float(g["x0"]), float(g["y1"]), float(g["res"]), g["rock"], g["lit"]))
    return out


def lookup(gs, E, N):
    """rock and lit counts at points (E, N) from whichever grid holds them (-1 outside)."""
    rock = np.full(E.shape, -1, np.int16)
    lit = np.full(E.shape, -1, np.int16)
    for _, x0, y1, res, rk, lt in gs:
        j = np.floor((E - x0) / res).astype(int)
        i = np.floor((y1 - N) / res).astype(int)
        ok = (i >= 0) & (j >= 0) & (i < rk.shape[0]) & (j < rk.shape[1]) & (rock < 0)
        rock[ok] = rk[i[ok], j[ok]]
        lit[ok] = lt[i[ok], j[ok]]
    return rock, lit


def lith_lookup():
    from pyproj import Transformer
    d = np.load(f"{G}/rock/v21q/diag.npz")
    tr = Transformer.from_crs("EPSG:4326", "EPSG:26912", always_xy=True)
    e, n = tr.transform(d["lon"].ravel().astype(np.float64), d["lat"].ravel().astype(np.float64))
    ok = np.isfinite(e) & np.isfinite(n)
    t = cKDTree(np.c_[e[ok], n[ok]])
    lith = d["lith"].ravel()[ok]
    return lambda E, N: lith[t.query(np.c_[E.ravel(), N.ravel()])[1]].reshape(E.shape)


def band_std(x, m, s):
    a, b = s / W, 2 * s / W
    ga = ndimage.gaussian_filter(x * m, a) / np.maximum(ndimage.gaussian_filter(m, a), 1e-6)
    gbm = ndimage.gaussian_filter(m, b)
    gb = ndimage.gaussian_filter(x * m, b) / np.maximum(gbm, 1e-6)
    v = (m > 0.5) & (gbm > 0.8)
    return float(np.std((ga - gb)[v])) if v.sum() > 500 else None, int(v.sum())


def main():
    out = sys.argv[1]
    ntiles = int(sys.argv[2]) if len(sys.argv) > 2 else 10
    import rasterio
    from rasterio.windows import from_bounds
    g18, g16 = grids(2018), grids(2016)
    lith_at = lith_lookup()
    tiles = sorted(os.listdir(f"{D}/tmp/g6_dtm"))
    # rank tiles by lit-rock blocks on lith 2 (2018 grid, block centres)
    score = []
    for t in tiles:
        e0, n0 = int(t.split("_")[0]) * 1000, int(t.split("_")[1][:4]) * 1000
        E, N = np.meshgrid(e0 + np.arange(1.2, 1000, 2.4), n0 + np.arange(1.2, 1000, 2.4))
        r18, l18 = lookup(g18, E, N)
        r16, _ = lookup(g16, E, N)
        m = (r18 == 16) & (r16 == 16) & (lith_at(E[::8, ::8], N[::8, ::8]).repeat(8, 0).repeat(8, 1)[:E.shape[0], :E.shape[1]] == 2)
        score.append((int(m.sum()), t))
    score.sort(reverse=True)
    print("top tiles", score[:ntiles], flush=True)
    hrefs = items(2018)
    res = {"method": __doc__.split("\n\n")[1], "bands_sigma_m": BANDS, "tiles": []}
    if os.path.exists(out):
        res = json.load(open(out))
    done = {t["tile"] for t in res["tiles"]}
    for nblk, t in score[:ntiles]:
        if t in done or nblk < 2000:
            continue
        e0, n0 = int(t.split("_")[0]) * 1000, int(t.split("_")[1][:4]) * 1000
        dtm = np.load(f"{D}/tmp/g6_dtm/{t}").astype(np.float64)  # 1 m, 40 m margin, row 0 north
        qid = next((q for q, x0, y1, rs, rk, _ in g18 if x0 <= e0 and e0 + 1000 <= x0 + rk.shape[1] * rs and y1 >= n0 + 1000 and n0 >= y1 - rk.shape[0] * rs), None)
        if qid is None or qid not in hrefs:
            print(t, "no single 2018 quad", flush=True)
            continue
        with rasterio.open("/vsicurl/" + hrefs[qid]) as r:
            a = r.read([1, 2, 3], window=from_bounds(e0, n0, e0 + 999.6, n0 + 1000.2, r.transform), boundless=True).astype(np.float64)
        h = a.shape[1] // 2 * 2
        w = a.shape[2] // 2 * 2
        a = a[:, :h, :w].reshape(3, h // 2, 2, w // 2, 2).mean((2, 4))
        Y = 0.2126 * a[0] + 0.7152 * a[1] + 0.0722 * a[2]
        ny, nx = Y.shape
        E, N = np.meshgrid(e0 + (np.arange(nx) + 0.5) * W, n0 + 1000 - (np.arange(ny) + 0.5) * W)
        # DTM at the working grid, normals
        ci = 40 + (n0 + 1000 - N)  # row, 1 m
        cj = 40 + (E - e0)
        z = ndimage.map_coordinates(dtm, [ci - 0.5, cj - 0.5], order=1)
        gy, gx = np.gradient(z, W)  # gy along rows (south), gx east
        nrm = np.stack([-gx, gy, np.ones_like(z)], -1)
        nrm /= np.linalg.norm(nrm, axis=-1, keepdims=True)
        r18, l18 = lookup(g18, E, N)
        r16, _ = lookup(g16, E, N)
        lt = lith_at(E[::16, ::16], N[::16, ::16]).repeat(16, 0).repeat(16, 1)[:ny, :nx]
        m = ((r18 == 16) & (r16 == 16) & (lt == 2) & (Y > 1)).astype(np.float64)
        logY = np.log(np.maximum(Y, 1))
        row = {"tile": t, "quad": qid, "rock_px": int(m.sum())}
        # planar windows: the normals' mean resultant over the band's 2s window; 1 - |mean n|
        # under 1 - cos(6 deg) means shading is uniform there whatever the sun, so the residual
        # log Y is albedo (terrain5's option 1 without a sun fit; the hillshade division failed:
        # NAIP's ortho registration on steep ground is off by metres, log A came out noisier than log Y)
        row["logY_all_rock"], row["logY_planar"], row["n_planar"] = [], [], []
        for b in BANDS:
            nb = np.stack([ndimage.gaussian_filter(nrm[..., k], 2 * b / W) for k in range(3)], -1)
            planar = (1 - np.linalg.norm(nb, axis=-1)) < 1 - np.cos(np.radians(6))
            row["logY_all_rock"].append(band_std(logY, m, b)[0])
            sd, n = band_std(logY, m * planar, b)
            row["logY_planar"].append(sd)
            row["n_planar"].append(n)
        # the bench's rock class is cells over 60% rock with trees and shrubs inside: all pixels of
        # lith-2 regions whose 2.4 m-block lit-rock share, smoothed at 19 m, is over 0.6 (every
        # pixel, dark and vegetated ones included), over all and over planar windows (no shading)
        share = ndimage.gaussian_filter(np.clip(r18, 0, 16) / 16.0, 19.2 / W)
        mc = ((share > 0.6) & (lt == 2) & (r18 >= 0)).astype(np.float64)
        row["class_px"] = int(mc.sum())
        row["logY_class_all"], row["logY_class_planar"] = [], []
        for b in BANDS:
            nb = np.stack([ndimage.gaussian_filter(nrm[..., k], 2 * b / W) for k in range(3)], -1)
            planar = (1 - np.linalg.norm(nb, axis=-1)) < 1 - np.cos(np.radians(6))
            row["logY_class_all"].append(band_std(logY, mc, b)[0])
            row["logY_class_planar"].append(band_std(logY, mc * planar, b)[0])
        print(json.dumps(row), flush=True)
        res["tiles"].append(row)
        json.dump(res, open(out, "w"), indent=1)  # per tile, so a crash keeps what is done


if __name__ == "__main__":
    main()
