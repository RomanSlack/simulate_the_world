"""terrain-0038: measured colour and height for the land around the Dive, seen from 10,000 to 20 km.

Before this, outside 39 to 42 N, 113 to 110 W the engine had 3 km heights (ETOPO, level 11) and,
outside 38 to 42 N, 114 to 109.5 W, 6 km albedo (level 10): the smeared land of terrain-0038.
This fetches, to $OUT (default /dev/shm/orbit/src, about 1 GB), each file as it completes (a rerun
skips what is there):

  modis_<season>.npz   MODIS MCD43A4 v6.1 500 m NBAR (bands 1, 4, 3; 2 and 6 for the snow test),
                       tiles h08 to h10, v04 and v05: median of the snow-free dates, as
                       albedo_fetch.py (whose reader, snow test and median this reuses).
  s2_<season>/<tile>.npz  Sentinel-2 L2A (B04, B03, B02) at 160 m, the /16 overviews, box S2_BOX:
                       median of the clear dates (scene classification at the same overview).
                       Only its detail below about 6 km is used (wide_build.py keeps MODIS colour above).
  cover/<tile>.npy     ESA WorldCover 2021 v200, 3 degree tiles at 1/600 degree: share of cropland and
                       built-up (0), share of water (1), as bytes. Masks today's fields and towns.
  dem/<tile>.npy       Copernicus GLO-30 overviews: 240 m over DEM_WIDE, 120 m over DEM_NEAR.

Sources: Microsoft Planetary Computer (MODIS: NASA LP DAAC, public domain; Sentinel-2: Copernicus,
free and open) and the Copernicus DEM bucket on AWS (free licence, attribution in SOURCES); ESA WorldCover 2021 (CC BY 4.0) on AWS.

Usage (pod): /workspace/venv-pipe/bin/python -I wide_fetch.py dem|cover|modis|s2 [--season fall|june] [--out DIR]
"""
import argparse
import os
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import rasterio
import requests

sys.path.insert(0, str(Path(__file__).resolve().parent))
import albedo_fetch as af  # noqa: E402

MODIS_TILES = [(h, v) for v in (4, 5) for h in (8, 9, 10)]
S2_BOX = (-118.9, 35.7, -103.7, 45.9)  # lon0, lat0, lon1, lat1: every level-14 page
S2_NEAR = (-115.6, 38.0, -107.9, 43.1)  # levels 15 and 16
DEM_WIDE = (-124, 32, -100, 49)
DEM_NEAR = (-117, 37, -107, 44)
DEM_URL = "https://copernicus-dem-30m.s3.amazonaws.com/{0}/{0}.tif"
COVER_URL = "https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/ESA_WorldCover_10m_2021_v200_N{0:02d}W{1:03d}_Map.tif"
S2_TOKEN = "https://planetarycomputer.microsoft.com/api/sas/v1/token/sentinel-2-l2a"
S2_DATES = {"fall": [(y, "09-08", "10-14") for y in (2019, 2020, 2021, 2022, 2023)],
            "june": [(y, "06-08", "07-12") for y in (2019, 2020, 2021, 2022, 2023)]}
S2_KEEP = 9  # clearest scenes per tile
WORKERS = int(os.environ.get("STW_FETCH_WORKERS", "24"))


def dem_tile(args):
    lat, lon, out = args
    p = out / f"N{lat:02d}W{-lon:03d}.npy"
    if p.exists():
        return 0
    name = f"Copernicus_DSM_COG_10_N{lat:02d}_00_W{-lon:03d}_00_DEM"
    near = DEM_NEAR[0] <= lon < DEM_NEAR[2] and DEM_NEAR[1] <= lat < DEM_NEAR[3]
    for attempt in range(5):
        try:
            with rasterio.open(DEM_URL.format(name)) as d:
                n = 900 if near else 450
                assert d.width == 3600, (name, d.width)
                a = d.read(1, out_shape=(n, n), resampling=rasterio.enums.Resampling.average)
            np.save(p.with_suffix(".tmp.npy"), a.astype(np.float32))
            os.replace(p.with_suffix(".tmp.npy"), p)
            return 1
        except rasterio.errors.RasterioIOError as e:
            if "404" in str(e) or "not recognized" in str(e) or "does not exist" in str(e):
                np.save(p, np.zeros((1, 1), np.float32))  # open ocean: no tile
                return 0
            time.sleep(2 + 3 * attempt)
    raise RuntimeError(name)


def do_dem(out):
    out = out / "dem"
    out.mkdir(parents=True, exist_ok=True)
    jobs = [(la, lo, out) for la in range(DEM_WIDE[1], DEM_WIDE[3]) for lo in range(DEM_WIDE[0], DEM_WIDE[2])]
    t0 = time.time()
    with ThreadPoolExecutor(WORKERS) as ex:
        n = sum(ex.map(dem_tile, jobs))
    print(f"dem: {len(jobs)} tiles, {n} new, {time.time() - t0:.0f} s", flush=True)


def do_cover(out):
    out = out / "cover"
    out.mkdir(parents=True, exist_ok=True)

    def one(k):
        p = out / f"N{k[0]:02d}W{-k[1]:03d}.npy"
        if p.exists():
            return
        with rasterio.open(COVER_URL.format(k[0], -k[1])) as d:
            a = d.read(1, out_shape=(9000, 9000), resampling=rasterio.enums.Resampling.nearest)
        share = lambda m: np.round(m.reshape(1800, 5, 1800, 5).mean(axis=(1, 3)) * 255).astype(np.uint8)  # noqa: E731
        np.save(p.with_suffix(".tmp.npy"), np.stack([share((a == 40) | (a == 50)), share(a == 80)]))
        os.replace(p.with_suffix(".tmp.npy"), p)

    t0 = time.time()
    lo, la = np.floor(np.array(S2_BOX[:2]) / 3).astype(int) * 3
    ks = [(j, i) for j in range(la, int(np.ceil(S2_BOX[3])), 3) for i in range(lo, int(np.ceil(S2_BOX[2])), 3)]
    with ThreadPoolExecutor(8) as ex:
        list(ex.map(one, ks))
    print(f"cover: {len(ks)} tiles, {time.time() - t0:.0f} s", flush=True)


def do_modis(out, season):
    p = out / f"modis_{season}.npz"
    if p.exists():
        return print("modis: cached")
    dates = [(y, d) for y in (2020, 2021, 2022) for d in af.SEASONS[season][0]]
    t0 = time.time()
    items = {dt: {(i["properties"]["modis:horizontal-tile"], i["properties"]["modis:vertical-tile"]): i
                  for i in af.items_for(*dt, MODIS_TILES)} for dt in dates}

    def one(hv):
        q = out / f"modis_{season}_h{hv[0]:02d}v{hv[1]:02d}.npy"
        if q.exists():
            return np.load(q)
        rgbs, snows = [], []
        for dt in dates:
            if hv not in items[dt]:
                continue
            a = af.read_item(items[dt][hv], None)
            valid, snow = af.snow_and_valid(a)
            rgbs.append(np.where(valid, np.clip(a[:3], 1, 32766), 0).astype(np.uint16).reshape(3, -1))
            snows.append(snow.reshape(-1))
        o, _, _ = af.median_composite(np.stack(rgbs), np.stack(snows))
        o = o.reshape(3, 2400, 2400)
        np.save(q, o)
        print(f"modis {season} {hv}: {len(rgbs)} dates, {time.time() - t0:.0f} s", flush=True)
        return o

    with ThreadPoolExecutor(3) as ex:
        got = list(ex.map(one, MODIS_TILES))
    np.savez(p, tiles=np.array(MODIS_TILES), rgb=np.stack(got))


def do_s2(out, season):
    out = out / f"s2_{season}"
    out.mkdir(parents=True, exist_ok=True)
    tok = {"t": 0.0}

    def token():
        if time.time() - tok["t"] > 1500:
            tok["v"], tok["t"] = requests.get(S2_TOKEN, timeout=60).json()["token"], time.time()
        return tok["v"]

    per = {}
    for y, a, b in S2_DATES[season]:
        body = {"collections": ["sentinel-2-l2a"], "bbox": list(S2_BOX), "limit": 1000,
                "datetime": f"{y}-{a}T00:00:00Z/{y}-{b}T23:59:59Z",
                "query": {"eo:cloud_cover": {"lt": 8}, "s2:nodata_pixel_percentage": {"lt": 60}}}
        url = af.STAC
        while url:
            r = requests.post(url, json=body, timeout=120)
            r.raise_for_status()
            j = r.json()
            for f in j["features"]:
                per.setdefault(f["properties"]["s2:mgrs_tile"], []).append(f)
            nxt = [lk for lk in j.get("links", []) if lk.get("rel") == "next"]
            url, body = (nxt[0]["href"], nxt[0].get("body", body)) if nxt else (None, None)
    print(f"s2 {season}: {len(per)} tiles, {sum(map(len, per.values()))} scenes", flush=True)

    def read(item, key, resampling):
        for attempt in range(5):
            try:
                with rasterio.open(item["assets"][key]["href"] + "?" + token()) as d:
                    return d.read(1, out_shape=(686, 686), resampling=resampling), d.crs.to_epsg(), d.bounds
            except Exception:  # noqa: BLE001 (network: retry, then give up loudly)
                if attempt == 4:
                    raise
                time.sleep(2 + 3 * attempt)

    def one(tile):
        p = out / f"{tile}.npz"
        if p.exists():
            return
        sc = sorted(per[tile], key=lambda f: f["properties"]["eo:cloud_cover"] + 0.3 * f["properties"]["s2:nodata_pixel_percentage"])[:S2_KEEP]
        stack = []
        avg, near = rasterio.enums.Resampling.average, rasterio.enums.Resampling.nearest
        for f in sc:
            off = 1000.0 if float(f["properties"].get("s2:processing_baseline", "0")) >= 4.0 else 0.0
            scl, epsg, bounds = read(f, "SCL", near)
            bands = np.stack([read(f, k, avg)[0].astype(np.float32) for k in ("B04", "B03", "B02")])
            bad = (bands <= 0).any(axis=0) | np.isin(scl, (0, 1, 3, 8, 9, 10, 11))
            v = np.clip((bands - off) / 1e4, 0.001, 1.0)
            v[:, bad] = np.nan
            stack.append(v)
        with np.errstate(all="ignore"):
            import warnings
            warnings.simplefilter("ignore")
            med = np.nanmedian(np.stack(stack), axis=0)
        med = np.where(np.isfinite(med), np.round(med * 1e4), 0).astype(np.uint16)
        np.savez_compressed(p.with_suffix(".tmp.npz"), rgb=med, epsg=epsg, bounds=np.array(bounds))
        os.replace(p.with_suffix(".tmp.npz"), p)
        print(f"s2 {tile}: {len(sc)} scenes, {(med[0] > 0).mean():.3f} filled", flush=True)

    t0 = time.time()
    with ThreadPoolExecutor(WORKERS) as ex:
        list(ex.map(one, sorted(per)))
    print(f"s2 {season}: done in {time.time() - t0:.0f} s", flush=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("what", choices=["dem", "cover", "modis", "s2"])
    ap.add_argument("--season", default="fall", choices=["fall", "june"])
    ap.add_argument("--out", type=Path, default=Path("/dev/shm/orbit/src"))
    a = ap.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    {"dem": lambda: do_dem(a.out), "cover": lambda: do_cover(a.out), "modis": lambda: do_modis(a.out, a.season), "s2": lambda: do_s2(a.out, a.season)}[a.what]()


if __name__ == "__main__":
    main()
