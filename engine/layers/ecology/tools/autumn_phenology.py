"""Autumn phenology of the Wasatch from HLS v2.0 (proposed ADR 0130): when each community
turns and drops, by elevation and aspect, and the canopy colour it passes through.

Source: NASA HLSS30 and HLSL30 v2.0 30 m surface reflectance on the Microsoft Planetary Computer
(anonymous), MGRS tiles 12TVL and 12TVK, 20 July to 25 November of 2019 to 2024; Copernicus
GLO-30 elevation (cop-dem-glo-30). A fixed random sample of pixels per community of ecology's
field (v2, level 18, one community over 80% of the cell) is read from every clear granule.

Outputs ($STW_DATA/derived/ecology/autumn/, or $OUT):
  sample.npz     tile, row, col, community id, elevation (m), slope cosine, southness, eastness
  g/<id>.npz     per granule: v (u16 x 5: blue, green, red, nir, swir1 x 1e4), 0 where not clear
Usage: python -I autumn_phenology.py fetch   (a rerun skips granules already saved)
"""
import json, os, struct, sys, threading, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import rasterio
import requests
from pyproj import Transformer
from rasterio.warp import Resampling, reproject

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / "terrain/tools"))
from albedo_fetch import latlon_to_face_cell  # noqa: E402

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
OUT = Path(os.environ.get("OUT", STW / "derived/ecology/autumn"))
FIELD = STW / "derived/ecology/field/v2/S18.pages"
API = "https://planetarycomputer.microsoft.com/api"
TILES = ("T12TVL", "T12TVK")
YEARS = range(2019, 2025)
BANDS = {"hls2-s30": ("B02", "B03", "B04", "B8A", "B11"), "hls2-l30": ("B02", "B03", "B04", "B05", "B06")}
PER_COMMUNITY = 6000
os.environ.setdefault("GDAL_DISABLE_READDIR_ON_OPEN", "EMPTY_DIR")
os.environ.setdefault("GDAL_HTTP_MAX_RETRY", "6")
os.environ.setdefault("GDAL_HTTP_RETRY_DELAY", "2")
os.environ.setdefault("GDAL_HTTP_TIMEOUT", "60")
_tok, _lock = {}, threading.Lock()


def token(coll):
    with _lock:
        t = _tok.get(coll)
        if t is None or time.time() - t[1] > 1500:
            t = _tok[coll] = (requests.get(f"{API}/sas/v1/token/{coll}", timeout=60).json()["token"], time.time())
        return t[0]


def search(coll, bbox, when, query=None):
    body = {"collections": coll, "bbox": bbox, "limit": 500}
    if when:
        body["datetime"] = when
    out, url = [], f"{API}/stac/v1/search"
    while url:
        r = requests.post(url, json=body, timeout=120)
        r.raise_for_status()
        j = r.json()
        out += j["features"]
        nxt = [k for k in j.get("links", []) if k.get("rel") == "next"]
        url, body = (nxt[0]["href"], nxt[0].get("body", body)) if nxt else (None, None)
    return out


def read(href, coll):
    for k in range(5):
        try:
            with rasterio.open(href + "?" + token(coll)) as d:
                return d.read(1), d.transform, d.crs
        except Exception as e:  # noqa: BLE001 (network: retry, then give up loudly)
            if k == 4:
                raise RuntimeError(f"{href}: {e}") from e
            time.sleep(2 + 3 * k)


def field():
    with open(FIELD, "rb") as fh:
        assert fh.read(8) == b"STWEPG01"
        level, n, page, words = struct.unpack("<IIII", fh.read(16))
        keys = np.frombuffer(fh.read(12 * n), "<u4").reshape(n, 3)
        data = np.frombuffer(fh.read(), "<u4").reshape(n, page * page * words)
    return level, {tuple(k): data[q] for q, k in enumerate(keys.tolist())}


def sample(items):
    path = OUT / "sample.npz"
    if path.exists():
        return dict(np.load(path))
    level, pages = field()
    rng = np.random.default_rng(130)
    dem = search(["cop-dem-glo-30"], [-112.3, 40.3, -111.2, 41.2], None)
    cols = {k: [] for k in ("tile", "row", "col", "id", "z", "nz", "south", "east")}
    for t, tile in enumerate(TILES):
        it = next(i for i in items if i["id"].split(".")[2] == tile)
        fm, tr, crs = read(it["assets"]["Fmask"]["href"], it["collection"])
        z = np.full(fm.shape, np.nan, np.float32)
        for d in dem:
            with rasterio.open(d["assets"]["data"]["href"] + "?" + token("cop-dem-glo-30")) as src:
                part = np.full(fm.shape, np.nan, np.float32)
                reproject(rasterio.band(src, 1), part, dst_transform=tr, dst_crs=crs, dst_nodata=np.nan, resampling=Resampling.bilinear)
                z = np.where(np.isfinite(part), part, z)
        gy, gx = np.gradient(z, 30.0)
        nz = 1 / np.sqrt(1 + gx**2 + gy**2)
        east, south = -gx * nz, -gy * nz  # rows run south, so a drop along them faces south
        rows, cs = np.mgrid[0:fm.shape[0], 0:fm.shape[1]]
        lon, lat = Transformer.from_crs(crs, "EPSG:4326", always_xy=True).transform((tr.c + (cs + .5) * tr.a).ravel(), (tr.f + (rows + .5) * tr.e).ravel())
        f, i, j = latlon_to_face_cell(np.asarray(lat), np.asarray(lon), level)
        word = np.full(f.shape, 1023, np.uint32)
        pk = (i >> 6) * 1_000_000 + (j >> 6)
        order = np.argsort(pk)
        u, first = np.unique(pk[order], return_index=True)
        for k, sel in zip(u, np.split(order, first[1:])):
            pg = pages.get((int(f[sel[0]]), int(k // 1_000_000), int(k % 1_000_000)))
            if pg is not None:
                word[sel] = pg[(j[sel] & 63) * 64 + (i[sel] & 63)]
        cid = np.where(((word >> 20) & 255) >= 204, word & 1023, 1023)
        cid[~np.isfinite(z).ravel()] = 1023
        for c in np.unique(cid[cid < 1022]):
            w = np.flatnonzero(cid == c)
            w = rng.choice(w, min(len(w), PER_COMMUNITY), replace=False)
            for k, v in (("tile", np.full(len(w), t, np.uint8)), ("row", rows.ravel()[w].astype(np.uint16)), ("col", cs.ravel()[w].astype(np.uint16)), ("id", np.full(len(w), c, np.uint16)),
                         ("z", z.ravel()[w]), ("nz", nz.ravel()[w]), ("south", south.ravel()[w]), ("east", east.ravel()[w])):
                cols[k].append(v)
    s = {k: np.concatenate(v) for k, v in cols.items()}
    np.savez_compressed(path, **s)
    return s


def main():
    (OUT / "g").mkdir(parents=True, exist_ok=True)
    items = []
    for y in YEARS:
        its = search(list(BANDS), [-112.0, 40.4, -111.4, 40.9], f"{y}-07-20T00:00:00Z/{y}-11-25T23:59:59Z")
        items += [i for i in its if i["id"].split(".")[2] in TILES and i["properties"].get("eo:cloud_cover", 100) <= 50]
    items.sort(key=lambda i: i["id"])
    print(len(items), "granules", flush=True)
    s = sample(items)
    print(len(s["id"]), "pixels", {int(c): int((s["id"] == c).sum()) for c in np.unique(s["id"])}, flush=True)
    t0 = time.time()

    def work(it):
        path = OUT / "g" / f"{it['id']}.npz"
        if path.exists():
            return
        try:
            m = s["tile"] == TILES.index(it["id"].split(".")[2])
            rc = (s["row"][m], s["col"][m])
            fm = read(it["assets"]["Fmask"]["href"], it["collection"])[0][rc].astype(np.int32)
            b = np.stack([read(it["assets"][k]["href"], it["collection"])[0][rc] for k in BANDS[it["collection"]]]).astype(np.int32)
        except RuntimeError as e:
            print("FAILED", str(e)[:160], flush=True)
            return
        ok = ((fm & 0b1111) == 0) & (fm != 255) & ((fm >> 6) < 3) & (b > 0).all(0) & (b < 16000).all(0)
        v = np.zeros((5, len(m)), np.uint16)
        v[:, np.flatnonzero(m)[ok]] = b[:, ok]
        snow = np.zeros(len(m), bool)
        snow[np.flatnonzero(m)] = (fm & 16) > 0
        tmp = path.with_suffix(".tmp.npz")
        np.savez_compressed(tmp, v=v, snow=snow)
        os.replace(tmp, path)
        print(f"{it['id']} clear {ok.mean():.2f} ({time.time() - t0:.0f} s)", flush=True)

    with ThreadPoolExecutor(8) as ex:
        list(ex.map(work, items))


if __name__ == "__main__":
    main()
