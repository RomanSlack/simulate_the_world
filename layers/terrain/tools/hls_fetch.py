"""terrain-0017: June 30 m surface reflectance over the AOI from HLS v2.0 (runs on the pod).

Source: NASA Harmonized Landsat Sentinel-2 v2.0 (HLSS30 from Sentinel-2 MSI, HLSL30 from Landsat
8/9 OLI), anonymous cloud-optimized GeoTIFFs on the Microsoft Planetary Computer (collections
`hls2-s30`, `hls2-l30`), MGRS tiles 12TUK, 12TUL, 12TVK, 12TVL. HLS is atmospherically corrected
surface reflectance, band-pass adjusted to OLI and BRDF-normalised with the c-factor method
(Roy et al. 2016, fixed global MODIS BRDF shapes) to nadir view (HLS v2.0 User Guide, Masek
et al. 2021). The remaining difference to MODIS NBAR (solar geometry, band pass, adjacency) is
measured at 500 m in build_albedo.py and removed there with a per-band gain.

Bands: blue (S30 B02 / L30 B02), green (B03), red (B04), NIR (S30 B8A / L30 B05; only for NDVI
diagnostics), Fmask. A pixel counts if Fmask has no cirrus, cloud, adjacent-cloud, shadow or
snow/ice bit and aerosol is not high, and every band is valid.

Dates: 10 June to 3 July (day 161 to 184, the terrain-0016 June windows) of 2019 to 2023; 2023
is held out by build_albedo.py. Granules with more than MAX_CLOUD % cloud are skipped.

Grid: level 18 cells of ecology's community field (v2) bounding box, face 4. Each 30 m pixel
goes to the cell holding its centre; a granule's cell value is the mean of its clear pixels.

Outputs ($STW_DATA/derived/terrain/albedo/hls-june/):
  grid.json                 level, face, ci0, cj0, ni, nj (cells)
  g/<granule id>.npz        idx (u32 cell index j * ni + i), v (u16 x 4: b, g, r, nir x 1e4),
                            written as each granule completes (a rerun skips it)
  composite.npz             per split (train = 2019-2022, y2023): median of the dates (u16 x 4,
                            0 = none) and the clear-date count
Usage (pod): /workspace/venv-pipe/bin/python -I hls_fetch.py [fetch|composite|all] [--quick]
"""
import argparse
import json
import os
import struct
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import rasterio
import requests
from pyproj import Transformer

sys.path.insert(0, str(Path(__file__).resolve().parent))
from albedo_fetch import latlon_to_face_cell  # noqa: E402

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
# terrain-0034: STW_HLS_SEASON=july fetches 4 to 20 July into hls-july (vv001 and vv009 are 5 and 6 July)
HLS_SEASON = os.environ.get("STW_HLS_SEASON", "june")
OUT = STW / "derived/terrain/albedo" / f"hls-{HLS_SEASON}"
FIELD = STW / "derived/ecology/field/v2/S18.pages"
STAC = "https://planetarycomputer.microsoft.com/api/stac/v1/search"
TOKEN_URL = "https://planetarycomputer.microsoft.com/api/sas/v1/token/hls2-s30"  # one blob container for both collections
YEARS = (2019, 2020, 2021, 2022, 2023)
WINDOW = {"june": ("06-10", "07-03"), "july": ("07-04", "07-20")}[HLS_SEASON]
LEVEL, FACE, PAGE = 18, 4, 64
MAX_CLOUD = 60
BANDS = {"hls2-s30": ("B02", "B03", "B04", "B8A"), "hls2-l30": ("B02", "B03", "B04", "B05")}
FILL = -9999
# Fmask bits: 0 cirrus, 1 cloud, 2 adjacent to cloud/shadow, 3 cloud shadow, 4 snow/ice,
# 5 water, 6-7 aerosol level (3 = high)
BAD_BITS = 0b0001_1111

os.environ.setdefault("GDAL_DISABLE_READDIR_ON_OPEN", "EMPTY_DIR")
os.environ.setdefault("GDAL_HTTP_MAX_RETRY", "6")
os.environ.setdefault("GDAL_HTTP_RETRY_DELAY", "2")
os.environ.setdefault("GDAL_HTTP_TIMEOUT", "60")  # a stalled read hung all workers once
os.environ.setdefault("CPL_VSIL_CURL_ALLOWED_EXTENSIONS", ".tif")


class Token:
    def __init__(self):
        self.lock = threading.Lock()
        self.tok, self.t = None, 0.0

    def get(self):
        with self.lock:
            if self.tok is None or time.time() - self.t > 1800:
                self.tok = requests.get(TOKEN_URL, timeout=60).json()["token"]
                self.t = time.time()
            return self.tok


TOKEN = Token()


def grid():
    with open(FIELD, "rb") as fh:
        assert fh.read(8) == b"STWEPG01"
        level, n, page, _words = struct.unpack("<IIII", fh.read(16))
        keys = [struct.unpack("<III", fh.read(12)) for _ in range(n)]
    assert level == LEVEL and page == PAGE and {k[0] for k in keys} == {FACE}
    pis, pjs = [k[1] for k in keys], [k[2] for k in keys]
    return {"level": LEVEL, "face": FACE, "ci0": min(pis) * PAGE, "cj0": min(pjs) * PAGE,
            "ni": (max(pis) - min(pis) + 1) * PAGE, "nj": (max(pjs) - min(pjs) + 1) * PAGE}


def bbox(g):
    from build_pages import cell_latlon
    t = np.linspace(0, 1, 50)
    i = np.concatenate([g["ci0"] + t * g["ni"], g["ci0"] + t * g["ni"], g["ci0"] + 0 * t, g["ci0"] + g["ni"] + 0 * t])
    j = np.concatenate([g["cj0"] + 0 * t, g["cj0"] + g["nj"] + 0 * t, g["cj0"] + t * g["nj"], g["cj0"] + t * g["nj"]])
    lat, lon = cell_latlon(FACE, LEVEL, i - 0.5, j - 0.5)
    return [float(lon.min()), float(lat.min()), float(lon.max()), float(lat.max())]


def search(bb, year):
    body = {"collections": list(BANDS), "bbox": bb, "limit": 500,
            "datetime": f"{year}-{WINDOW[0]}T00:00:00Z/{year}-{WINDOW[1]}T23:59:59Z"}
    out, url = [], STAC
    while url:
        for attempt in range(6):
            try:
                r = requests.post(url, json=body, timeout=120)
                r.raise_for_status()
                break
            except requests.RequestException:
                if attempt == 5:
                    raise
                time.sleep(5 + 10 * attempt)
        j = r.json()
        out += j["features"]
        nxt = [lk for lk in j.get("links", []) if lk.get("rel") == "next"]
        url, body = (nxt[0]["href"], nxt[0].get("body", body)) if nxt else (None, None)
    return out


def read(href):
    for attempt in range(5):
        try:
            with rasterio.open(href + "?" + TOKEN.get()) as d:
                return d.read(1), d.transform, d.crs
        except Exception as e:  # noqa: BLE001 (network: retry, then give up loudly)
            if attempt == 4:
                raise RuntimeError(f"{href}: {e}") from e
            time.sleep(2 + 3 * attempt)


CELLS = {}
CELLS_LOCK = threading.Lock()


def tile_cells(tile, transform, crs, shape, g):
    """Cell index of every pixel centre of an MGRS tile grid (-1 outside the AOI box)."""
    key = (tile, tuple(transform)[:6], shape)
    with CELLS_LOCK:
        if key in CELLS:
            return CELLS[key]
    rows, cols = np.mgrid[0:shape[0], 0:shape[1]]
    x = transform.c + (cols + 0.5) * transform.a
    y = transform.f + (rows + 0.5) * transform.e
    lon, lat = Transformer.from_crs(crs, "EPSG:4326", always_xy=True).transform(x.ravel(), y.ravel())
    f, i, j = latlon_to_face_cell(np.asarray(lat), np.asarray(lon), LEVEL)
    ii, jj = i - g["ci0"], j - g["cj0"]
    ok = (f == FACE) & (ii >= 0) & (ii < g["ni"]) & (jj >= 0) & (jj < g["nj"])
    idx = np.where(ok, jj * g["ni"] + ii, -1).astype(np.int64)
    with CELLS_LOCK:
        CELLS[key] = idx
    return idx


def do_granule(it, g):
    path = OUT / "g" / f"{it['id']}.npz"
    if path.exists():
        return "cached"
    a = it["assets"]
    fm, tr, crs = read(a["Fmask"]["href"])
    bands = [read(a[b]["href"])[0] for b in BANDS[it["collection"]]]
    st = np.stack(bands).astype(np.int32)
    ok = ((fm.astype(np.int32) & BAD_BITS) == 0) & (((fm.astype(np.int32) >> 6) & 3) < 3)
    ok &= (st != FILL).all(axis=0) & (st > 0).all(axis=0) & (st < 16000).all(axis=0) & (fm != 255)
    tile = it["id"].split(".")[2]
    idx = tile_cells(tile, tr, crs, fm.shape, g).reshape(fm.shape)
    m = ok & (idx >= 0)
    if not m.any():
        np.savez_compressed(path, idx=np.zeros(0, np.uint32), v=np.zeros((4, 0), np.uint16))
        return "empty"
    u, inv = np.unique(idx[m], return_inverse=True)
    cnt = np.bincount(inv)
    v = np.stack([np.bincount(inv, st[k][m]) / cnt for k in range(4)])
    tmp = path.with_suffix(".tmp.npz")
    np.savez_compressed(tmp, idx=u.astype(np.uint32), v=np.round(v).astype(np.uint16))
    os.replace(tmp, path)
    return f"{len(u)} cells"


def do_fetch(g, quick):
    (OUT / "g").mkdir(parents=True, exist_ok=True)
    bb = bbox(g)
    items = []
    for y in (YEARS[2:3] if quick else YEARS):
        its = search(bb, y)
        items += [it for it in its if it["properties"].get("eo:cloud_cover", 100) <= MAX_CLOUD]
        print(f"{y}: {len(its)} granules, {sum(1 for it in its if it['properties'].get('eo:cloud_cover', 100) <= MAX_CLOUD)} with cloud <= {MAX_CLOUD}%", flush=True)
    if quick:
        items = items[:3]
    (OUT / "items.json").write_text(json.dumps([{"id": it["id"], "collection": it["collection"], "datetime": it["properties"]["datetime"],
                                                 "cloud": it["properties"].get("eo:cloud_cover")} for it in items]))
    t0 = time.time()
    done = [0]
    lock = threading.Lock()

    def work(it):
        try:
            r = do_granule(it, g)
        except RuntimeError as e:  # one unreadable granule (bad COG, network): skip it, a rerun retries
            r = f"FAILED {str(e)[:160]}"
        with lock:
            done[0] += 1
            print(f"[{done[0]}/{len(items)}] {it['id']}: {r} ({time.time() - t0:.0f} s)", flush=True)

    with ThreadPoolExecutor(int(os.environ.get("STW_FETCH_WORKERS", "12"))) as ex:
        list(ex.map(work, items))


def do_composite(g):
    items = json.loads((OUT / "items.json").read_text())
    n = g["ni"] * g["nj"]
    res = {}
    for split, sel in (("train", lambda y: y != 2023), ("y2023", lambda y: y == 2023)):
        ids = [it["id"] for it in items if sel(int(it["datetime"][:4])) and (OUT / "g" / f"{it['id']}.npz").exists()]
        stack = np.zeros((len(ids), 4, n), np.uint16)
        for q, gid in enumerate(ids):
            z = np.load(OUT / "g" / f"{gid}.npz")
            stack[q][:, z["idx"]] = z["v"]
        have = stack[:, 0] > 0
        med = np.zeros((4, n), np.uint16)
        step = 1 << 18
        for s in range(0, n, step):
            x = stack[:, :, s:s + step].astype(np.float32)
            x[np.broadcast_to(~have[:, None, s:s + step], x.shape)] = np.nan
            with np.errstate(all="ignore"):
                import warnings
                warnings.simplefilter("ignore")
                mm = np.nanmedian(x, axis=0)
            med[:, s:s + step] = np.where(np.isfinite(mm), np.round(mm), 0).astype(np.uint16)
        res[f"{split}_bgrn"] = med.reshape(4, g["nj"], g["ni"])
        res[f"{split}_nobs"] = have.sum(axis=0).astype(np.uint16).reshape(g["nj"], g["ni"])
        print(f"composite {split}: {len(ids)} granules, cells with data {(med[0] > 0).mean():.3f}, median obs {np.median(have.sum(axis=0)):.0f}", flush=True)
    np.savez_compressed(OUT / "composite.npz", **res, **{k: np.array(v) for k, v in g.items()})


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("what", nargs="?", default="all")
    ap.add_argument("--quick", action="store_true")
    a = ap.parse_args()
    OUT.mkdir(parents=True, exist_ok=True)
    g = grid()
    (OUT / "grid.json").write_text(json.dumps(g))
    print("grid", g, "bbox", bbox(g), flush=True)
    if a.what in ("fetch", "all"):
        do_fetch(g, a.quick)
    if a.what in ("composite", "all"):
        do_composite(g)


if __name__ == "__main__":
    main()
