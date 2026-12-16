"""Canopy reflectance of Gambel oak, bigtooth maple and curl-leaf mountain mahogany from NEON
AOP over Red Butte Canyon (data-pipeline-0013, for shrubs-0005).

Source: NEON DP3.30006.002, spectrometer orthorectified surface bidirectional reflectance,
1 km mosaic tiles, 1 m, 426 bands, CC0 (provisional), flight 2026-07 (REDB visit 6), with
DP3.30015.001 canopy height (CHM) tiles. The NEON data API (`/api/v0/data/...`) answers 403
without a token, so tiles are read from NEON's public bucket by their documented path
(listing is not public; each path is checked with HEAD first).

Communities come from LANDFIRE LF2016 BpS ($STW_DATA/derived/ecology/aoi/bps.tif): potential
vegetation, so a "Gambel oak" pixel is a pixel of that community, not a verified oak crown.
Canopy pixels are further selected by CHM height and NDVI. Per tile and community, the
Sentinel-2 band means (B2 458-523, B3 543-578, B4 650-680, B8 785-899 nm) over canopy pixels
are written: all canopy pixels (canopy level, with the crowns' own shadows, as a satellite
sees a closed thicket) and sunlit ones (NIR above the community's canopy median).

  plan:     rank the 1 km tiles around REDB by community share, HEAD-check, print sizes.
  extract:  for the chosen tiles: download to $NEON_TMP (default /dev/shm/neon), reduce,
            append one json line per tile to $STW_DATA/studies/neon_redb/canopy.jsonl
            (skips tiles already there), delete the tile.
  summary:  pixel-weighted means per community over all tiles.
"""
import json
import os
import sys
import urllib.request
from pathlib import Path

import numpy as np

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
OUT = STW / "studies/neon_redb"
TMP = Path(os.environ.get("NEON_TMP", "/dev/shm/neon"))
BPS = STW / "derived/ecology/aoi/bps.tif"
BUCKET = "https://storage.googleapis.com/neon-aop-provisional-products/2026/FullSite/D15/2026_REDB_6/L3"
REFL = BUCKET + "/Spectrometer/Reflectance/NEON_D15_REDB_DP3_{e}_{n}_bidirectional_reflectance.h5"
CHM = BUCKET + "/DiscreteLidar/CanopyHeightModelGtif/NEON_D15_REDB_DP3_{e}_{n}_CHM.tif"
# LANDFIRE BPS_CODE (LF16_BPS.csv): community -> codes; CHM range (m) of its canopy
COMMUNITIES = {
    "gambel_oak": ({11070, 11071, 11072}, (1.5, 6.0)),
    "bigtooth_maple": ({10120}, (3.0, 15.0)),
    "curlleaf_mahogany": ({10620}, (1.5, 8.0)),
    # BpS is potential vegetation and maps much of Red Butte's oak as maple ravine woodland
    # (NEON: oak dominates the canyon), so the foothill thicket is also taken as one class
    "oak_maple_thicket": ({11070, 11071, 11072, 10120}, (1.5, 6.0)),
}
S2 = {"B2": (458, 523), "B3": (543, 578), "B4": (650, 680), "B8": (785, 899)}
NDVI_MIN = 0.6
REDB_EN = (432668, 4515085)  # UTM 12N of the REDB site (40.784 N, -111.798 W)


def head(url):
    req = urllib.request.Request(url, method="HEAD")
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            return int(r.headers.get("Content-Length", 0))
    except Exception:
        return None


def bps_codes_utm(e0, n0, size=1000, step=30):
    """BPS_CODE sampled on a step-m grid over the UTM 12N tile (e0, n0)."""
    import rasterio
    from rasterio.warp import transform
    xs, ys = np.meshgrid(np.arange(e0 + step / 2, e0 + size, step), np.arange(n0 + step / 2, n0 + size, step))
    with rasterio.open(BPS) as src:
        x, y = transform("EPSG:32612", src.crs, xs.ravel().tolist(), ys.ravel().tolist())
        vals = np.array([v[0] for v in src.sample(zip(x, y))])
    return value_to_code(vals).reshape(xs.shape)


_V2C = None


def value_to_code(vals):
    """bps.tif holds LANDFIRE VALUEs or BPS_CODEs; map VALUE -> BPS_CODE via LF16_BPS.csv."""
    global _V2C
    if _V2C is None:
        import csv
        _V2C = {}
        p = STW / "raw/landfire/models/LF16_BPS.csv"
        if p.exists():
            with open(p) as fh:
                for r in csv.DictReader(fh):
                    _V2C[int(r["VALUE"])] = int(r["BPS_CODE"])
    if vals.size and np.isin(vals, list({c for cs, _ in COMMUNITIES.values() for c in cs})).any():
        return vals  # already codes
    return np.vectorize(lambda v: _V2C.get(int(v), 0))(vals)


def plan(radius_km=6, top=8):
    e0, n0 = (REDB_EN[0] // 1000) * 1000, (REDB_EN[1] // 1000) * 1000
    rows = []
    for de in range(-radius_km, radius_km + 1):
        for dn in range(-radius_km, radius_km + 1):
            e, n = e0 + 1000 * de, n0 + 1000 * dn
            codes = bps_codes_utm(e, n)
            shares = {k: float(np.isin(codes, list(cs)).mean()) for k, (cs, _) in COMMUNITIES.items()}
            if sum(shares.values()) < 0.2:
                continue
            rows.append((e, n, shares))
    rows.sort(key=lambda r: -sum(r[2].values()))
    chosen, total = [], 0
    # take tiles in order, but make sure every community is in at least two tiles
    need = {k: 2 for k in COMMUNITIES}
    for e, n, sh in rows:
        useful = len(chosen) < top or any(need[k] > 0 and sh[k] > 0.1 for k in COMMUNITIES)
        if not useful:
            continue
        size = head(REFL.format(e=e, n=n))
        if size is None:
            continue
        chosen.append({"e": e, "n": n, "shares": {k: round(v, 3) for k, v in sh.items()}, "bytes": size})
        total += size
        for k in COMMUNITIES:
            if sh[k] > 0.1:
                need[k] -= 1
        if len(chosen) >= top and all(v <= 0 for v in need.values()):
            break
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "plan.json").write_text(json.dumps(chosen, indent=1))
    for c in chosen:
        print(c["e"], c["n"], c["shares"], f"{c['bytes'] / 1e9:.2f} GB")
    print(f"{len(chosen)} tiles, {total / 1e9:.1f} GB of reflectance (+ CHM, about 4 MB each)")


def fetch(url, path):
    if not path.exists():
        tmp = path.with_suffix(path.suffix + ".part")
        urllib.request.urlretrieve(url, tmp)
        tmp.rename(path)
    return path


def band_means(refl, wl, mask):
    out = {}
    for b, (lo, hi) in S2.items():
        idx = np.where((wl >= lo) & (wl <= hi))[0]
        out[b] = refl[..., idx].mean(-1)[mask]
    return out


def reduce_tile(h5path, chmpath, e, n):
    import h5py
    import rasterio
    with h5py.File(h5path, "r") as f:
        g = f["REDB"]["Reflectance"]
        data = g["Reflectance_Data"]
        scale = float(data.attrs.get("Scale_Factor", 10000.0))
        nodata = float(data.attrs.get("Data_Ignore_Value", -9999.0))
        wl = g["Metadata"]["Spectral_Data"]["Wavelength"][:]
        want = np.unique(np.concatenate([np.where((wl >= lo) & (wl <= hi))[0] for lo, hi in S2.values()]))
        sub = data[:, :, want.min():want.max() + 1].astype(np.float32)  # rows, cols, bands in range
        wl = wl[want.min():want.max() + 1]
        meta = {}
        for k in ("Solar_Zenith_Angle", "Solar_Azimuth_Angle"):
            try:
                meta[k] = float(np.ravel(g["Metadata"]["Logs"][list(g["Metadata"]["Logs"].keys())[0]][k][()])[0])
            except Exception:
                pass
    valid = sub[..., 0] != nodata
    refl = sub / scale
    with rasterio.open(chmpath) as src:
        chm = src.read(1).astype(np.float32)
    if chm.shape != refl.shape[:2]:
        raise RuntimeError(f"CHM {chm.shape} vs reflectance {refl.shape[:2]}")
    codes = np.kron(bps_codes_utm(e, n, step=20), np.ones((20, 20), int))  # 50 x 50 samples of the 30 m BpS
    codes = codes[::-1]  # rows run north to south in the tile, the BpS grid south to north
    bm = band_means(refl, wl, np.ones(valid.shape, bool))
    b4, b8 = bm["B4"].reshape(valid.shape), bm["B8"].reshape(valid.shape)
    ndvi = (b8 - b4) / np.maximum(b8 + b4, 1e-6)
    res = {"e": e, "n": n, "meta": meta, "communities": {}}
    for k, (cs, (h0, h1)) in COMMUNITIES.items():
        m = valid & np.isin(codes, list(cs)) & (chm >= h0) & (chm <= h1) & (ndvi >= NDVI_MIN)
        if m.sum() < 200:
            continue
        lit = m & (b8 >= np.median(b8[m]))
        r = {"pixels": int(m.sum()), "chm_median": float(np.median(chm[m]))}
        for name, mm in (("all", m), ("sunlit", lit)):
            means = band_means(refl, wl, mm)
            r[name] = {b: [round(float(v.mean()), 4), round(float(np.percentile(v, 10)), 4), round(float(np.percentile(v, 90)), 4)] for b, v in means.items()}
        res["communities"][k] = r
    return res


def extract():
    TMP.mkdir(parents=True, exist_ok=True)
    out = OUT / "canopy.jsonl"
    done = set()
    if out.exists():
        done = {(r["e"], r["n"]) for r in map(json.loads, out.read_text().splitlines())}
    for c in json.loads((OUT / "plan.json").read_text()):
        e, n = c["e"], c["n"]
        if (e, n) in done:
            print("skip", e, n)
            continue
        h5 = fetch(REFL.format(e=e, n=n), TMP / f"{e}_{n}.h5")
        chm = fetch(CHM.format(e=e, n=n), TMP / f"{e}_{n}_chm.tif")
        try:
            res = reduce_tile(h5, chm, e, n)
        finally:
            h5.unlink(missing_ok=True)
            chm.unlink(missing_ok=True)
        res["shares"] = c["shares"]
        with open(out, "a") as fh:
            fh.write(json.dumps(res) + "\n")
        print(e, n, {k: (v["pixels"], v["all"]["B4"][0], v["all"]["B3"][0], v["all"]["B2"][0], v["all"]["B8"][0]) for k, v in res["communities"].items()}, flush=True)


def summary():
    rows = [json.loads(s) for s in (OUT / "canopy.jsonl").read_text().splitlines()]
    for k in COMMUNITIES:
        for name in ("all", "sunlit"):
            items = [(r["communities"][k]["pixels"], r["communities"][k][name]) for r in rows if k in r["communities"]]
            if not items:
                print(k, "no pixels")
                break
            w = np.array([p for p, _ in items], float)
            vals = {b: float(np.average([v[b][0] for _, v in items], weights=w)) for b in S2}
            print(f"{k:18s} {name:6s} tiles {len(items)} pixels {int(w.sum()):8d}  B4 {vals['B4']:.4f} B3 {vals['B3']:.4f} B2 {vals['B2']:.4f} B8 {vals['B8']:.4f}")


if __name__ == "__main__":
    {"plan": plan, "extract": extract, "summary": summary}[sys.argv[1]]()
