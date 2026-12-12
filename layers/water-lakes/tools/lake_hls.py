"""Measured June water colour per lake from HLS v2.0 (water-lakes-0008, colour per body).

Same source and window as the terrain's June albedo (terrain-0017: NASA HLS v2.0 HLSL30 and
HLSS30 on the Microsoft Planetary Computer, anonymous COGs, 10 June to 3 July, 2020 to 2023),
so lakes and land share one reference. HLS is surface reflectance rho (LaSRC / Fmask), so
Rrs ~ rho / pi including the residual sky reflection L2 SR keeps (Pahlevan et al. 2017).

Per granule and box: median blue, green and red rho over pixels that Fmask marks water with
no cloud, cirrus, adjacency, shadow or snow bit and aerosol not high, and NIR < 0.05 (drops
mixed shore pixels and glint). A box needs >= 200 such pixels. Each result is appended to
`$STW_DATA/derived/water-lakes/hls/june.jsonl` the moment it is read (a rerun skips it).

Usage: python -I lake_hls.py [fetch|summary]
"""
import json
import os
import sys
import time
from pathlib import Path

import numpy as np
import rasterio
import requests
from pyproj import Transformer
from rasterio.windows import from_bounds

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
OUT = STW / "derived/water-lakes/hls/june.jsonl"
STAC = "https://planetarycomputer.microsoft.com/api/stac/v1/search"
TOKEN_URL = "https://planetarycomputer.microsoft.com/api/sas/v1/token/hls2-s30"
YEARS = (2020, 2021, 2022, 2023)  # 2023 held out (and the record-high spring)
WINDOW = ("06-10", "07-03")
BANDS = {"hls2-s30": ("B02", "B03", "B04", "B8A"), "hls2-l30": ("B02", "B03", "B04", "B05")}
BAD_BITS = 0b0001_1111
# Open-water boxes (lat0, lat1, lon0, lon1), at least 3 km from the modern shore.
BOXES = {
    "utah_lake": (40.17, 40.27, -111.86, -111.76),
    "gsl_gilbert": (40.95, 41.10, -112.60, -112.40),
}
os.environ.setdefault("GDAL_DISABLE_READDIR_ON_OPEN", "EMPTY_DIR")
os.environ.setdefault("GDAL_HTTP_MAX_RETRY", "6")
os.environ.setdefault("GDAL_HTTP_TIMEOUT", "60")
os.environ.setdefault("CPL_VSIL_CURL_ALLOWED_EXTENSIONS", ".tif")
_tok = [None, 0.0]


def token():
    if _tok[0] is None or time.time() - _tok[1] > 1800:
        _tok[0], _tok[1] = requests.get(TOKEN_URL, timeout=60).json()["token"], time.time()
    return _tok[0]


def search(box, year):
    la0, la1, lo0, lo1 = box
    body = {"collections": list(BANDS), "bbox": [lo0, la0, lo1, la1], "limit": 200,
            "datetime": f"{year}-{WINDOW[0]}T00:00:00Z/{year}-{WINDOW[1]}T23:59:59Z"}
    r = requests.post(STAC, json=body, timeout=120)
    r.raise_for_status()
    return r.json()["features"]


def read(href, box):
    la0, la1, lo0, lo1 = box
    with rasterio.open(href + "?" + token()) as d:
        tf = Transformer.from_crs("EPSG:4326", d.crs, always_xy=True)
        xs, ys = tf.transform([lo0, lo1, lo0, lo1], [la0, la0, la1, la1])
        w = from_bounds(min(xs), min(ys), max(xs), max(ys), d.transform)
        return d.read(1, window=w, boundless=True, fill_value=-9999)


def fetch():
    OUT.parent.mkdir(parents=True, exist_ok=True)
    done = set()
    if OUT.exists():
        done = {(j["box"], j["id"]) for j in map(json.loads, OUT.open())}
    for name, box in BOXES.items():
        for year in YEARS:
            for it in search(box, year):
                if (name, it["id"]) in done:
                    continue
                a = it["assets"]
                try:
                    fm = read(a["Fmask"]["href"], box).astype(np.int32)
                    st = np.stack([read(a[b]["href"], box) for b in BANDS[it["collection"]]]).astype(np.float64)
                except Exception as e:  # noqa: BLE001 (network: log and move on; a rerun retries)
                    print(f"{name} {it['id']}: {e}", file=sys.stderr)
                    continue
                n = min(fm.shape[0], st.shape[1]), min(fm.shape[1], st.shape[2])
                fm, st = fm[:n[0], :n[1]], st[:, :n[0], :n[1]]
                ok = ((fm & BAD_BITS) == 0) & ((fm >> 5) & 1 == 1) & (((fm >> 6) & 3) < 3) & (fm != 255)
                ok &= (st[:3] > 0).all(axis=0) & (st[:3] < 16000).all(axis=0) & (st[3] > -100) & (st[3] < 500)
                rec = {"box": name, "id": it["id"], "date": it["properties"]["datetime"][:10],
                       "collection": it["collection"], "n": int(ok.sum()),
                       "sun_el": it["properties"].get("view:sun_elevation")}
                if ok.sum() >= 200:
                    rec["rho_bgr"] = [float(np.median(st[k][ok])) * 1e-4 for k in range(3)]
                with OUT.open("a") as fh:
                    fh.write(json.dumps(rec) + "\n")
                print(name, rec["date"], rec["collection"], rec["n"], rec.get("rho_bgr"))


def summary():
    rows = [j for j in map(json.loads, OUT.open()) if "rho_bgr" in j]
    res = {}
    for name in BOXES:
        for split, yrs in (("train", ("2020", "2021", "2022")), ("held_out_2023", ("2023",))):
            v = np.array([r["rho_bgr"] for r in rows if r["box"] == name and r["date"][:4] in yrs])
            if len(v):
                med = np.median(v, axis=0) / np.pi
                res[f"{name}/{split}"] = {"scenes": len(v), "rrs_bgr": [round(x, 5) for x in med],
                                          "rrs_bgr_iqr": [[round(x, 5) for x in np.percentile(v[:, k] / np.pi, [25, 75])] for k in range(3)]}
    print(json.dumps(res, indent=1))
    return res


if __name__ == "__main__":
    {"fetch": fetch, "summary": summary}[sys.argv[1] if len(sys.argv) > 1 else "fetch"]()
