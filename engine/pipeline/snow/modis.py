"""Fetch MODIS daily snow cover (MOD10A1 / MYD10A1 v6.1, NDSI_Snow_Cover) for the region.

    /data/stw/.venv/bin/python -I pipeline/run.py snow.modis fetch 2026-12-01 2026-12-07
    /data/stw/.venv/bin/python -I pipeline/run.py snow.modis grid 2026-12-01 2026-12-07

Source: Hall and Riggs 2021, MODIS/Terra and Aqua Snow Cover Daily L3 Global 500 m SIN Grid,
Version 61, NSIDC DAAC, doi:10.5067/MODIS/MOD10A1.061 and 10.5067/MODIS/MYD10A1.061; read
anonymously as cloud-optimized GeoTIFFs from the Microsoft Planetary Computer copy
(collection `modis-10A1-061`, SAS token from the public token endpoint). Public domain (NASA
data use policy: no restrictions on use, cite the DOI). Terra (MOD) ends 2026-11-30 on the
mirror; Aqua (MYD) continues.

NDSI_Snow_Cover codes (user guide C6.1, Riggs et al. 2019): 0 to 100 NDSI x 100 where snow was
detected, 200 missing, 201 no decision, 211 night, 237 inland water, 239 ocean, 250 cloud,
254 detector saturated, 255 fill.

fetch: raw COGs to $STW_DATA/raw/snow/modis10a1/<platform>/<YYYYDDD>/<tile>.tif (+ manifest).
grid:  $STW_DATA/derived/snow-ice/modis10a1/v1/<platform>_<YYYYMMDD>.npz on the SNODAS grid of
       the region box (1/120 deg): fsc (Salomonson and Appel 2004, FSC = 1.45 NDSI - 0.01,
       clipped), snow_ndsi10 (share of 500 m pixels with NDSI >= 0.1, the C6 snow test),
       valid (share of 500 m pixels that are clear land), n (pixels per cell).
"""
import datetime as dt
import hashlib
import json
import os
import sys
import urllib.request
from pathlib import Path

import numpy as np

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
RAW = STW / "raw/snow/modis10a1"
OUT = STW / "derived/snow-ice/modis10a1/v1"
STAC = "https://planetarycomputer.microsoft.com/api/stac/v1/search"
TOKEN = "https://planetarycomputer.microsoft.com/api/sas/v1/token/modiseuwest/modis-061-cogs"
TILES = ((9, 4), (9, 5))
R_SIN = 6371007.181
TILE_M = 1111950.5197665233
BOX = (38.0, 42.0, -114.0, -109.5)
RES = 1.0 / 120.0


def days(a, b):
    d0, d1 = dt.date.fromisoformat(a), dt.date.fromisoformat(b)
    while d0 <= d1:
        yield d0
        d0 += dt.timedelta(days=1)


def post(url, body):
    req = urllib.request.Request(url, data=json.dumps(body).encode(), headers={"content-type": "application/json"})
    with urllib.request.urlopen(req, timeout=120) as r:
        return json.load(r)


def fetch(a, b):
    tok = json.load(urllib.request.urlopen(TOKEN, timeout=60))["token"]
    res = post(STAC, {"collections": ["modis-10A1-061"], "bbox": [BOX[2], BOX[0], BOX[3], BOX[1]], "datetime": f"{a}T00:00:00Z/{b}T23:59:59Z", "limit": 500})
    for f in res["features"]:
        p = f["properties"]
        tile = (p["modis:horizontal-tile"], p["modis:vertical-tile"])
        if tile not in TILES:
            continue
        plat = f["id"][:3]
        doy = f["id"].split(".")[1][1:]
        dest = RAW / plat / doy / f"h{tile[0]:02d}v{tile[1]:02d}.tif"
        if dest.exists():
            continue
        dest.parent.mkdir(parents=True, exist_ok=True)
        href = f["assets"]["NDSI_Snow_Cover"]["href"]
        part = dest.with_name(dest.name + ".part")
        urllib.request.urlretrieve(href + "?" + tok, part)
        part.rename(dest)
        h = hashlib.sha256(dest.read_bytes()).hexdigest()
        with open(RAW / "manifest.jsonl", "a") as m:
            m.write(json.dumps({"id": f["id"], "href": href, "file": str(dest.relative_to(RAW)), "sha256": h, "bytes": dest.stat().st_size}) + "\n")
        print("got", f["id"], flush=True)


def tile_latlon(h, v):
    """Centre lat/lon (deg) of every 500 m pixel of tile (h, v)."""
    n = 2400
    pix = TILE_M / n
    x = -20015109.354 + h * TILE_M + (np.arange(n) + 0.5) * pix
    y = 10007554.677 - v * TILE_M - (np.arange(n) + 0.5) * pix
    lat = y / R_SIN
    lon = x[None, :] / (R_SIN * np.cos(lat)[:, None])
    return np.degrees(np.broadcast_to(lat[:, None], (n, n))), np.degrees(lon)


def grid(a, b):
    import rasterio

    OUT.mkdir(parents=True, exist_ok=True)
    lat0, lat1, lon0, lon1 = BOX
    nr, nc = int(round((lat1 - lat0) / RES)), int(round((lon1 - lon0) / RES))
    ll = {t: tile_latlon(*t) for t in TILES}
    for d in days(a, b):
        doy = f"{d:%Y}{d.timetuple().tm_yday:03d}"
        for plat in ("MOD", "MYD"):
            dest = OUT / f"{plat}_{d:%Y%m%d}.npz"
            if dest.exists():
                continue
            acc = {k: np.zeros(nr * nc) for k in ("n", "valid", "fsc", "snow10")}
            have = False
            for t in TILES:
                src = RAW / plat / doy / f"h{t[0]:02d}v{t[1]:02d}.tif"
                if not src.exists():
                    continue
                have = True
                with rasterio.open(src) as ds:
                    a8 = ds.read(1)
                lat, lon = ll[t]
                m = (lat >= lat0) & (lat < lat1) & (lon >= lon0) & (lon < lon1)
                r = ((lat1 - lat[m]) / RES).astype(int)
                c = ((lon[m] - lon0) / RES).astype(int)
                idx = r * nc + c
                v = a8[m].astype(np.float64)
                land = v <= 100
                ndsi = np.where(land, v / 100.0, 0.0)
                fsc = np.clip(1.45 * ndsi - 0.01, 0.0, 1.0) * land
                np.add.at(acc["n"], idx, 1)
                np.add.at(acc["valid"], idx, land)
                np.add.at(acc["fsc"], idx, fsc)
                np.add.at(acc["snow10"], idx, land & (ndsi >= 0.1))
            if not have:
                continue
            n = np.maximum(acc["valid"], 1)
            out = {
                "fsc": (acc["fsc"] / n).reshape(nr, nc).astype(np.float32),
                "snow_ndsi10": (acc["snow10"] / n).reshape(nr, nc).astype(np.float32),
                "valid": (acc["valid"] / np.maximum(acc["n"], 1)).reshape(nr, nc).astype(np.float32),
                "n": acc["n"].reshape(nr, nc).astype(np.int16),
                "lat": lat1 - (np.arange(nr) + 0.5) * RES,
                "lon": lon0 + (np.arange(nc) + 0.5) * RES,
            }
            part = dest.with_name(dest.stem + ".part.npz")
            np.savez_compressed(part, **out)
            part.rename(dest)
            sel = out["valid"] > 0.5
            print(dest.name, "clear cells %.2f" % sel.mean(), "fsc mean (clear) %.3f" % (out["fsc"][sel].mean() if sel.any() else float("nan")), flush=True)


if __name__ == "__main__":
    cmd, a, b = sys.argv[1], sys.argv[2], sys.argv[3]
    {"fetch": fetch, "grid": grid}[cmd](a, b)
