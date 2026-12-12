"""terrain-0011: snow-free MODIS reflectance composites for the albedo pages (runs on the pod).

Source: MODIS MCD43A4 v6.1 (Terra + Aqua nadir BRDF-adjusted reflectance at local solar noon,
500 m sinusoidal tiles, NASA LP DAAC), read anonymously as cloud-optimized GeoTIFFs from the
Microsoft Planetary Computer copy (collection `modis-43A4-061`). MCD43A3 (white-sky albedo) is
not on any anonymous mirror (LP DAAC needs an Earthdata login, which we may not create), so the
albedo here is NBAR: see layers/terrain/README.md, "Albedo".

Bands: 1 (645 nm, red), 4 (555 nm, green), 3 (469 nm, blue) are the render channels (ADR 0016:
630 / 550 / 445 nm); 2 (858 nm) and 6 (1640 nm) only for the snow test.

Dates: the 16-day composites centred on day 266 and 282 (14 Sep to 16 Oct) of 2019 to 2023, ten
dates around the app's default day (1 Oct). Per sample, snow is NDSI = (b4 - b6) / (b4 + b6)
> 0.4 with b2 > 0.11 and b4 > 0.1 (the MOD10 test). Composite per cell: median of the snow-free
dates; where every date is snow (ice sheets, glaciers) the median of all dates, flagged.

terrain-0016: `--season june` takes the windows centred on day 169 and 177 (10 Jun to 3 Jul) of
the same years instead (ADR 0020: seasonal pages), into src-june/; `--extra-year 2012` adds that
year's windows to the region as its own composite (`y2012_*`, a diagnostic: never in all/train).

Outputs ($STW_DATA/derived/terrain/albedo/src/, src-june/ for June):
  global/<date>.npz   per date: level-11 cube cells (6 x 2048 x 2048) mean r, g, b (u16, 1e-4),
                      snow flag; written as each date completes (a rerun skips it)
  global_l11.npz      composite: r, g, b (u16, 1e-4, 0 = no data), n_free, snow (u8)
  region.npz          full 500 m composites of tiles h09v04 and h09v05 (rows 0..4799, v04 on top):
                      all years, 2019-2022 only and 2023 only (held-out year), same encoding
  manifest.json       items read (id, href, date), counts

Usage (pod): /workspace/venv-pipe/bin/python -I albedo_fetch.py [global|region|composite|all] [--quick]
             [--season fall|june] [--extra-year YYYY]
  --quick: two dates and tile h09v04 only (about a minute).
"""
import argparse
import json
import os
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import rasterio
import requests

sys.path.insert(0, str(Path(__file__).resolve().parent))
from build_pages import face_xyz_to_uv, uv_to_st  # noqa: E402

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
OUT = STW / "derived/terrain/albedo/src"  # main() switches it per season
STAC = "https://planetarycomputer.microsoft.com/api/stac/v1/search"
TOKEN_URL = "https://planetarycomputer.microsoft.com/api/sas/v1/token/modiseuwest/modis-061-cogs"
YEARS = (2019, 2020, 2021, 2022, 2023)
SEASONS = {"fall": ((266, 282), "src"), "june": ((169, 177), "src-june"),
           "july": ((190, 196), "src-july")}  # terrain-0035: windows 182 to 204, around 4 to 20 July
DOYS = SEASONS["fall"][0]
BANDS = (1, 4, 3, 2, 6)  # r, g, b, nir, swir1.6
L_GLOBAL = 11
OVR = 2  # overview index: 2400 / 8 = 300 px, 3.7 km
R_SIN = 6371007.181
TILE_M = 1111950.5197665233
PIX = TILE_M / 2400.0
REGION_TILES = ((9, 4), (9, 5))
FILL = 32767

os.environ.setdefault("GDAL_DISABLE_READDIR_ON_OPEN", "EMPTY_DIR")
os.environ.setdefault("GDAL_HTTP_MAX_RETRY", "6")
os.environ.setdefault("GDAL_HTTP_RETRY_DELAY", "2")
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


def date_str(year, doy):
    return time.strftime("%Y-%m-%d", time.strptime(f"{year} {doy}", "%Y %j"))


def items_for(year, doy, tiles=None):
    """All MCD43A4 items of the composite dated (year, doy)."""
    d = date_str(year, doy) + "T00:00:00Z"
    body = {"collections": ["modis-43A4-061"], "limit": 1000, "datetime": d}
    if tiles is not None:
        body["query"] = {"modis:horizontal-tile": {"in": sorted({t[0] for t in tiles})},
                         "modis:vertical-tile": {"in": sorted({t[1] for t in tiles})}}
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
    tag = f"A{year}{doy:03d}."
    out = [f for f in out if tag in f["id"]]
    if tiles is not None:
        out = [f for f in out if (f["properties"]["modis:horizontal-tile"], f["properties"]["modis:vertical-tile"]) in tiles]
    return out


def read_band(item, band, overview):
    href = item["assets"][f"Nadir_Reflectance_Band{band}"]["href"] + "?" + TOKEN.get()
    kw = {"overview_level": overview} if overview is not None else {}
    for attempt in range(5):
        try:
            with rasterio.open(href, **kw) as d:
                return d.read(1)
        except Exception as e:  # noqa: BLE001 (network: retry, then give up loudly)
            if attempt == 4:
                raise RuntimeError(f"{item['id']} band {band}: {e}") from e
            time.sleep(2 + 3 * attempt)


def read_item(item, overview):
    """(5, n, n) int16 reflectance x 1e4, FILL where missing."""
    return np.stack([read_band(item, b, overview) for b in BANDS])


def snow_and_valid(a):
    a = a.astype(np.float32)
    valid = (a != FILL).all(axis=0) & (a >= 0).all(axis=0)
    r, g, b, nir, sw = a / 1e4
    ndsi = (g - sw) / np.maximum(g + sw, 1e-6)
    snow = valid & (ndsi > 0.4) & (nir > 0.11) & (g > 0.1)
    return valid, snow


def sin_latlon(h, v, rows, cols, n):
    """Geodetic lat, lon (deg) of pixel centres of tile (h, v) at n x n pixels per tile."""
    px = TILE_M / n
    x = -20015109.354 + h * TILE_M + (np.asarray(cols) + 0.5) * px
    y = 10007554.677 - v * TILE_M - (np.asarray(rows) + 0.5) * px
    lat = y / R_SIN
    lon = x / (R_SIN * np.cos(lat))
    return np.degrees(lat), np.degrees(lon)


def latlon_to_face_cell(lat, lon, level):
    la, lo = np.radians(lat), np.radians(lon)
    x, y, z = np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)
    ax = np.abs(np.stack([x, y, z]))
    m = ax.argmax(axis=0)
    pos = np.choose(m, [x, y, z]) > 0
    face = np.where(pos, m, m + 3)
    n = 1 << level
    fi = np.zeros_like(x)
    fj = np.zeros_like(x)
    for f in range(6):
        s = face == f
        if s.any():
            u, v = face_xyz_to_uv(f, x[s], y[s], z[s])
            fi[s] = uv_to_st(u) * n
            fj[s] = uv_to_st(v) * n
    i = np.clip(fi.astype(np.int64), 0, n - 1)
    j = np.clip(fj.astype(np.int64), 0, n - 1)
    return face, i, j


def do_global(dates, quick):
    gdir = OUT / "global"
    gdir.mkdir(parents=True, exist_ok=True)
    man = []
    n = 2400 >> (OVR + 1)
    rr, cc = np.meshgrid(np.arange(n), np.arange(n), indexing="ij")
    for (year, doy) in dates:
        path = gdir / f"{year}{doy:03d}.npz"
        if path.exists():
            print(f"global {year}-{doy}: cached", flush=True)
            continue
        t0 = time.time()
        items = items_for(year, doy, REGION_TILES[:1] if quick else None)
        ncell = 6 << (2 * L_GLOBAL)
        acc = np.zeros((4, ncell), np.float64)  # r, g, b sums (snow-free), count
        sacc = np.zeros((4, ncell), np.float64)  # same for snow samples
        lock = threading.Lock()

        def work(it):
            a = read_item(it, OVR)
            valid, snow = snow_and_valid(a)
            if not valid.any():
                return
            h, v = it["properties"]["modis:horizontal-tile"], it["properties"]["modis:vertical-tile"]
            lat, lon = sin_latlon(h, v, rr, cc, n)
            ok = valid & (np.abs(lon) <= 180.0)
            face, i, j = latlon_to_face_cell(lat[ok], lon[ok], L_GLOBAL)
            idx = (face << (2 * L_GLOBAL)) + (j << L_GLOBAL) + i
            rgb = a[:3][:, ok].astype(np.float64)
            sn = snow[ok]
            parts = []
            for tgt, m in ((acc, ~sn), (sacc, sn)):
                if not m.any():
                    continue
                u, inv = np.unique(idx[m], return_inverse=True)
                sums = [np.bincount(inv, rgb[k][m]) for k in range(3)] + [np.bincount(inv)]
                parts.append((tgt, u, sums))
            with lock:
                for tgt, u, sums in parts:
                    for k in range(4):
                        tgt[k][u] += sums[k]

        with ThreadPoolExecutor(int(os.environ.get("STW_FETCH_WORKERS", "64"))) as ex:
            list(ex.map(work, items))
        free = acc[3] > 0
        anyv = free | (sacc[3] > 0)
        rgb = np.where(free, acc[:3] / np.maximum(acc[3], 1), sacc[:3] / np.maximum(sacc[3], 1))
        rgb = np.where(anyv, np.clip(np.round(rgb), 1, 65535), 0).astype(np.uint16)
        snowflag = (anyv & ~free).astype(np.uint8)
        np.savez_compressed(path.with_suffix(".tmp.npz"), rgb=rgb, snow=snowflag)
        os.replace(path.with_suffix(".tmp.npz"), path)
        man.append({"date": [year, doy], "items": [it["id"] for it in items]})
        (gdir / f"{year}{doy:03d}.items.json").write_text(json.dumps(man[-1]))
        print(f"global {year}-{doy}: {len(items)} tiles, {anyv.sum()} cells, {time.time() - t0:.0f} s", flush=True)


def median_composite(stack_rgb, stack_snow):
    """stack: (D, 3, N) u16 (0 = no data), (D, N) snow. Median of snow-free dates, else of all."""
    have = stack_rgb[:, 0] > 0
    free = have & (stack_snow == 0)
    nfree = free.sum(axis=0)
    x = stack_rgb.astype(np.float32)
    x[~np.broadcast_to(free[:, None], x.shape)] = np.nan
    with np.errstate(all="ignore"):
        import warnings
        warnings.simplefilter("ignore")
        med = np.nanmedian(x, axis=0)
        y = stack_rgb.astype(np.float32)
        y[~np.broadcast_to(have[:, None], y.shape)] = np.nan
        med_all = np.nanmedian(y, axis=0)
    out = np.where(nfree > 0, med, med_all)
    out = np.where(np.isfinite(out), np.round(out), 0).astype(np.uint16)
    snow = ((nfree == 0) & have.any(axis=0)).astype(np.uint8)
    return out, nfree.astype(np.uint8), snow


def do_global_composite(dates):
    gdir = OUT / "global"
    rgbs, snows = [], []
    for (year, doy) in dates:
        z = np.load(gdir / f"{year}{doy:03d}.npz")
        rgbs.append(z["rgb"])
        snows.append(z["snow"])
    ncell = rgbs[0].shape[1]
    out = np.zeros((3, ncell), np.uint16)
    nfree = np.zeros(ncell, np.uint8)
    snow = np.zeros(ncell, np.uint8)
    step = 1 << 22
    for s in range(0, ncell, step):
        sl = slice(s, s + step)
        o, nf, sn = median_composite(np.stack([r[:, sl] for r in rgbs]), np.stack([x[sl] for x in snows]))
        out[:, sl], nfree[sl], snow[sl] = o, nf, sn
    np.savez_compressed(OUT / "global_l11.npz", rgb=out, n_free=nfree, snow=snow, level=L_GLOBAL)
    print(f"global composite: {(out[0] > 0).sum()} cells with data, {snow.sum()} permanent snow", flush=True)


def do_region(dates, extra=()):
    per = {}
    for (year, doy) in list(dates) + list(extra):
        items = items_for(year, doy, REGION_TILES)
        got = {}
        for it in items:
            hv = (it["properties"]["modis:horizontal-tile"], it["properties"]["modis:vertical-tile"])
            got[hv] = it
        rows = []
        for hv in REGION_TILES:
            it = got.get(hv)
            a = read_item(it, None) if it else np.full((5, 2400, 2400), FILL, np.int16)
            rows.append(a)
        a = np.concatenate(rows, axis=1)  # (5, 4800, 2400)
        valid, snow = snow_and_valid(a)
        rgb = np.where(valid, np.clip(a[:3], 1, 32766), 0).astype(np.uint16)
        per[(year, doy)] = (rgb, snow)
        print(f"region {year}-{doy}: {valid.mean():.3f} valid, {snow.mean():.4f} snow", flush=True)
    res = {}
    for name, sel in (("all", lambda d: True), ("train", lambda d: d[0] != 2023), ("y2023", lambda d: d[0] == 2023)):
        ds = [d for d in dates if sel(d)]
        if not ds:
            continue
        st = np.stack([per[d][0].reshape(3, -1) for d in ds])
        sn = np.stack([per[d][1].reshape(-1) for d in ds])
        o, nf, s = median_composite(st, sn)
        res[f"{name}_rgb"] = o.reshape(3, 4800, 2400)
        res[f"{name}_nfree"] = nf.reshape(4800, 2400)
        res[f"{name}_snow"] = s.reshape(4800, 2400)
    for y in sorted({d[0] for d in extra}):
        ds = [d for d in extra if d[0] == y]
        st = np.stack([per[d][0].reshape(3, -1) for d in ds])
        sn = np.stack([per[d][1].reshape(-1) for d in ds])
        o, nf, s = median_composite(st, sn)
        res[f"y{y}_rgb"] = o.reshape(3, 4800, 2400)
        res[f"y{y}_nfree"] = nf.reshape(4800, 2400)
        res[f"y{y}_snow"] = s.reshape(4800, 2400)
    np.savez_compressed(OUT / "region.npz", tiles=np.array(REGION_TILES), **res)
    print("region composite written", flush=True)


def check_overview():
    """Is the /8 overview a block mean of the full resolution (or a point sample)?"""
    it = items_for(2021, 266, REGION_TILES[:1])[0]
    full = read_band(it, 1, None).astype(np.float64)
    ovr = read_band(it, 1, OVR).astype(np.float64)
    blk = full.reshape(300, 8, 300, 8)
    ok = (blk != FILL).all(axis=(1, 3)) & (ovr != FILL)
    mean = blk.mean(axis=(1, 3))
    best = min((np.abs(full[dy::8, dx::8] - ovr)[ok].mean(), dy, dx) for dy in range(8) for dx in range(8))
    rep = {"mean_abs_vs_block_mean": float(np.abs(mean - ovr)[ok].mean()), "best_point_offset": best}
    print("overview check:", rep, flush=True)
    return rep


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("what", nargs="?", default="all")
    ap.add_argument("--quick", action="store_true")
    ap.add_argument("--season", default="fall", choices=sorted(SEASONS))
    ap.add_argument("--extra-year", type=int, action="append", default=[])
    a = ap.parse_args()
    global OUT, DOYS
    DOYS, sub = SEASONS[a.season]
    OUT = STW / "derived/terrain/albedo" / sub
    dates = [(y, d) for y in YEARS for d in DOYS]
    extra = [(y, d) for y in a.extra_year for d in DOYS]
    if a.quick:
        dates = dates[4:6]
    OUT.mkdir(parents=True, exist_ok=True)
    if a.what in ("check", "all"):
        rep = check_overview()
        (OUT / "overview_check.json").write_text(json.dumps(rep))
    if a.what in ("global", "all"):
        do_global(dates, a.quick)
    if a.what in ("global", "composite", "all"):
        do_global_composite(dates)
    if a.what in ("region", "all"):
        do_region(dates, extra)


if __name__ == "__main__":
    main()
