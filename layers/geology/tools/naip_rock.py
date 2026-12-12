"""geology-0010: measured rock share from NAIP 0.6 m imagery (4 band, RGB + NIR).

A 0.6 m pixel is rock where it is not vegetated and not in shadow: NDVI < T_NDVI and brightness
>= T_SHADOW. Shadow pixels say nothing (rock in shadow and trees look alike), so the rock share
of an area is rock / (not shadow). NAIP is read from the public Planetary Computer COGs.

Modes
  tiles OUT_DIR [year]          for each NAIP quarter quad over the Valley View box: 2.4 m grids
                                (4 x 4 NAIP pixels) of rock, lit and vegetated counts (uint8, of
                                16) and mean NDVI, written per quad as OUT_DIR/<id>.npz
  calib CHM_DIR OUT_DIR TILE..  per chm1m tile: NDVI and brightness histograms of lidar canopy
                                (> 3 m) and bare (<= 0.5 m) 1 m columns, from the quads
  cells OUT_DIR FIELD OUT.npz   every level-18 cell of the box: rock share of its 16 x 16 sub-cells
                                (rock / lit per 2.4 m sub-cell) and the cell's lit share
"""
import json
import os
import sys
import urllib.request

import numpy as np

BOX = (40.48, 40.74, -111.86, -111.66)
STAC = "https://planetarycomputer.microsoft.com/api/stac/v1/search"
TOKEN = "https://planetarycomputer.microsoft.com/api/sas/v1/token/naip"
T_NDVI = float(os.environ.get("STW_NAIP_T_NDVI", "0.12"))
T_SHADOW = float(os.environ.get("STW_NAIP_T_SHADOW", "70"))
T_VEG = float(os.environ.get("STW_NAIP_T_VEG", "0.25"))
T_SAT = float(os.environ.get("STW_NAIP_T_SAT", "0.2"))  # granite and talus grey; dry grass and soil 0.22 to 0.4 (quartzite overlaps)


def items(year):
    q = {"collections": ["naip"], "bbox": [BOX[2], BOX[0], BOX[3], BOX[1]], "limit": 200,
         "query": {"naip:year": {"eq": str(year)}}}
    req = urllib.request.Request(STAC, json.dumps(q).encode(), {"Content-Type": "application/json"})
    feats = json.load(urllib.request.urlopen(req, timeout=60))["features"]
    tok = json.load(urllib.request.urlopen(TOKEN, timeout=60))["token"]
    return [(f["id"], f["assets"]["image"]["href"] + "?" + tok) for f in feats]


def quad(args):
    qid, href, out = args
    import rasterio
    from rasterio.windows import Window
    path = f"{out}/{qid}.npz"
    if os.path.exists(path):
        return qid, "cached"
    with rasterio.open("/vsicurl/" + href) as r:
        H, W = r.height // 4 * 4, r.width // 4 * 4
        rock = np.zeros((H // 4, W // 4), np.uint8)
        rock_ls = np.zeros_like(rock)
        lit = np.zeros_like(rock)
        veg = np.zeros_like(rock)
        ndv = np.zeros(rock.shape, np.float16)
        step = 2048
        for y in range(0, H, step):
            h = min(step, H - y)
            a = r.read(window=Window(0, y, W, h)).astype(np.float32)
            R, G, B, N = a
            nd = (N - R) / np.maximum(N + R, 1.0)
            br = (R + G + B) / 3.0
            l = br >= T_SHADOW
            rk = l & (nd < T_NDVI)
            sat = (np.maximum(np.maximum(R, G), B) - np.minimum(np.minimum(R, G), B)) / np.maximum(np.maximum(np.maximum(R, G), B), 1.0)
            rk_ls = rk & (sat < T_SAT)
            vg = nd >= T_VEG
            def blk(x):
                return x.reshape(h // 4, 4, W // 4, 4).sum((1, 3))
            rock[y // 4:(y + h) // 4] = blk(rk)
            rock_ls[y // 4:(y + h) // 4] = blk(rk_ls)
            lit[y // 4:(y + h) // 4] = blk(l)
            veg[y // 4:(y + h) // 4] = blk(vg)
            ndv[y // 4:(y + h) // 4] = blk(nd) / 16.0
        t = r.transform
        np.savez_compressed(path, rock=rock, rock_ls=rock_ls, lit=lit, veg=veg, ndvi=ndv, x0=t.c, y1=t.f, res=t.a * 4,
                            crs=str(r.crs), t_ndvi=T_NDVI, t_shadow=T_SHADOW, t_veg=T_VEG)
    return qid, "done"


def load_quads(out):
    qs = []
    for f in sorted(os.listdir(out)):
        if f.endswith(".npz") and f.startswith("ut_"):
            z = np.load(f"{out}/{f}")
            qs.append({k: z[k] for k in ("rock", "rock_ls", "lit", "veg", "ndvi")} | {"x0": float(z["x0"]), "y1": float(z["y1"]), "res": float(z["res"])})
    return qs


def sample(qs, E, N, key):
    """Value of `key` at UTM 12N (NAD83) points from the quads (nearest 2.4 m pixel); -1 outside."""
    v = np.full(E.shape, -1.0, np.float32)
    for q in qs:
        c = np.floor((E - q["x0"]) / q["res"]).astype(np.int64)
        r = np.floor((q["y1"] - N) / q["res"]).astype(np.int64)
        h, w = q[key].shape
        m = (v < 0) & (c >= 0) & (c < w) & (r >= 0) & (r < h) & (q["lit"][np.clip(r, 0, h - 1), np.clip(c, 0, w - 1)] < 255)
        # NAIP nodata at quad collars is 0 in all bands: brightness 0 -> lit 0, ndvi 0; such
        # pixels are skipped by requiring any band data via the ndvi grid (exact 0 is rare)
        m &= q["ndvi"][np.clip(r, 0, h - 1), np.clip(c, 0, w - 1)] != 0
        v[m] = q[key][r[m], c[m]]
    return v


def calib(chm, out, tiles):
    qs = load_quads(out)
    res = {}
    for t in tiles:
        z = np.load(f"{chm}/{t}.npz")
        if "empty" in z:
            continue
        can, have = z["can"].astype(np.float32), z["have"]
        n = can.shape[0]
        ux0, uy1 = float(z["ux0"]), float(z["uy1"])
        E = ux0 + 0.5 + np.arange(n)[None, :] + 0 * np.arange(n)[:, None]
        N = uy1 - 0.5 - np.arange(n)[:, None] + 0 * np.arange(n)[None, :]
        nd = sample(qs, E, N, "ndvi")
        rk = sample(qs, E, N, "rock")
        lt = sample(qs, E, N, "lit")
        ok = have & (nd > -1) & (lt >= 0)
        for name, m in (("canopy", ok & (can > 3)), ("bare", ok & (can <= 0.5))):
            res.setdefault(name, {"ndvi": [], "rockfrac": []})
            res[name]["ndvi"].append(nd[m])
            res[name]["rockfrac"].append(np.where(lt[m] > 0, rk[m] / np.maximum(lt[m], 1), np.nan))
    for name, d in res.items():
        a = np.concatenate(d["ndvi"]); rf = np.concatenate(d["rockfrac"])
        print(f"{name}: n {a.size}, NDVI p10/50/90 {np.percentile(a, 10):.3f} {np.percentile(a, 50):.3f} {np.percentile(a, 90):.3f}; "
              f"rock share of lit {np.nanmean(rf):.3f}; NDVI < {T_NDVI}: {(a < T_NDVI).mean():.3f}")


def cells(out, field, dst):
    """out: one quad dir, or several joined by ':' (per sub-cell minimum over the years: a pixel
    is rock only if bare in each, so seasonal dry grass of one year does not count)."""
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../terrain/tools"))
    from build_pages import cell_latlon
    from pyproj import Transformer
    qss = [load_quads(o) for o in out.split(":")]
    d = np.load(f"{field}/diag.npz")
    lat, lon = d["lat"], d["lon"]
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    from build_rock import HLS
    g = json.loads((HLS / "grid.json").read_text())
    face, ci0, cj0 = g["face"], g["ci0"], g["cj0"]
    m = (lat > BOX[0]) & (lat < BOX[1]) & (lon > BOX[2]) & (lon < BOX[3])
    J, I = np.nonzero(m)
    t = Transformer.from_crs(4326, 26912, always_xy=True)
    sub = np.arange(16)
    share = np.full(lat.shape, np.nan, np.float32)
    litc = np.full(lat.shape, np.nan, np.float32)
    share_ls = np.full(lat.shape, np.nan, np.float32)
    subs = np.zeros((len(J), 16, 16), np.float16)
    for k0 in range(0, len(J), 20000):
        j, i = J[k0:k0 + 20000], I[k0:k0 + 20000]
        II = (ci0 + i)[:, None, None] * 16 + sub[None, None, :]
        JJ = (cj0 + j)[:, None, None] * 16 + sub[None, :, None]
        II, JJ = np.broadcast_arrays(II, JJ)
        sla, slo = cell_latlon(face, 22, II.ravel(), JJ.ravel())
        E, N = t.transform(slo, sla)
        frac, fls, good, ltm = None, None, None, None
        for qs in qss:
            rk = sample(qs, E, N, "rock").reshape(-1, 256)
            rl = sample(qs, E, N, "rock_ls").reshape(-1, 256)
            lt = sample(qs, E, N, "lit").reshape(-1, 256)
            g = (lt >= 0).all(1)
            fr = np.where(lt > 0, rk / np.maximum(lt, 1), np.nan)
            fl = np.where(lt > 0, rl / np.maximum(lt, 1), np.nan)
            if frac is None:
                frac, fls, good, ltm = fr, fl, g, lt
            else:
                frac, fls, good, ltm = np.fmin(frac, fr), np.fmin(fls, fl), good & g, np.minimum(ltm, lt)
        lt = ltm
        sh = np.nanmean(np.where(good[:, None], frac, np.nan), 1)
        share[j, i] = sh
        share_ls[j, i] = np.nanmean(np.where(good[:, None], fls, np.nan), 1)
        litc[j, i] = np.where(good, lt.mean(1) / 16.0, np.nan)
        subs[k0:k0 + len(j)] = np.nan_to_num(frac, nan=-1).reshape(-1, 16, 16)
        print(f"cells {k0 + len(j)}/{len(J)}", flush=True)
    np.savez_compressed(dst, share=share, share_ls=share_ls, lit=litc, J=J, I=I, sub=subs, t_ndvi=T_NDVI, t_shadow=T_SHADOW)
    ok = np.isfinite(share)
    print(f"rock share: {ok.sum()} cells, mean {np.nanmean(share):.4f}; field f mean there {d['f'][ok].mean():.4f}")


def main():
    mode = sys.argv[1]
    if mode == "tiles":
        out = sys.argv[2]
        year = int(sys.argv[3]) if len(sys.argv) > 3 else 2018
        os.makedirs(out, exist_ok=True)
        its = items(year)
        print(f"{len(its)} NAIP {year} quads over the box", flush=True)
        from concurrent.futures import ProcessPoolExecutor
        with ProcessPoolExecutor(int(os.environ.get("STW_WORKERS", "4"))) as ex:
            for qid, st in ex.map(quad, [(a, b, out) for a, b in its]):
                print(qid, st, flush=True)
    elif mode == "calib":
        calib(sys.argv[2], sys.argv[3], sys.argv[4:])
    elif mode == "cells":
        cells(sys.argv[2], sys.argv[3], sys.argv[4])


if __name__ == "__main__":
    main()
