"""Fetch SNODAS daily tars and cut the snow-ice region window.

    /data/stw/.venv/bin/python -I pipeline/run.py snow.snodas fetch 2026-10-01 2026-12-11
    /data/stw/.venv/bin/python -I pipeline/run.py snow.snodas window 2026-10-01 2026-12-11

Source: SNODAS Data Products (NOAA NOHRSC, distributed by NSIDC as G02158), masked CONUS
grid, 30 arc-second (about 1 km), daily at 06 UTC. Anonymous HTTPS archive
https://noaadata.apps.nsidc.org/NOAA/G02158/masked/. Public domain (NOAA, US Government work);
cite: National Operational Hydrologic Remote Sensing Center 2004, SNODAS Data Products at
NSIDC, Version 1, doi:10.7265/N5TB14TC.

Products used (headers read from each file, never assumed):
  1034 SWE (m / 1000), 1036 snow depth (m / 1000), 1025 SlL01 24 h solid precipitation
  (kg m^-2 / 10), 1038 snowpack mean temperature (K / 1).

fetch:  raw tars to $STW_DATA/raw/snow/snodas/SNODAS_YYYYMMDD.tar (.part, then rename;
        existing files skipped); sha256 and bytes appended to manifest.jsonl per file.
window: $STW_DATA/derived/snow-ice/snodas/v1/YYYYMMDD.npz, the region box below:
        swe_mm, depth_mm (i16, -9999 nodata), snowfall_swe_mm (f32), lat/lon of cell centres.
        Written per day as it completes; a rerun skips existing days.
"""
import datetime as dt
import gzip
import hashlib
import io
import json
import os
import sys
import tarfile
import urllib.request
from pathlib import Path

import numpy as np

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
RAW = STW / "raw/snow/snodas"
OUT = STW / "derived/snow-ice/snodas/v1"
BASE = "https://noaadata.apps.nsidc.org/NOAA/G02158/masked"
# Region box: terrain's albedo region (38 to 42 N, 114 to 109.5 W; terrain README, "Albedo").
BOX = (38.0, 42.0, -114.0, -109.5)
PRODUCTS = {"swe_mm": "11034tS__T0001", "depth_mm": "11036tS__T0001", "snowfall": "01025SlL01T0024", "temp_k": "11038wS__A0024"}


def days(a, b):
    d0, d1 = dt.date.fromisoformat(a), dt.date.fromisoformat(b)
    while d0 <= d1:
        yield d0
        d0 += dt.timedelta(days=1)


def sha256(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for c in iter(lambda: f.read(1 << 20), b""):
            h.update(c)
    return h.hexdigest()


def fetch(a, b):
    RAW.mkdir(parents=True, exist_ok=True)
    for d in days(a, b):
        name = f"SNODAS_{d:%Y%m%d}.tar"
        dest = RAW / name
        if dest.exists():
            continue
        url = f"{BASE}/{d:%Y}/{d:%m_%b}/{name}"
        part = dest.with_name(name + ".part")
        try:
            urllib.request.urlretrieve(url, part)
        except Exception as e:  # missing days exist in the archive
            print("missing", url, e, flush=True)
            part.unlink(missing_ok=True)
            continue
        part.rename(dest)
        rec = {"file": name, "url": url, "bytes": dest.stat().st_size, "sha256": sha256(dest), "fetched": dt.datetime.now(dt.timezone.utc).isoformat()}
        with open(RAW / "manifest.jsonl", "a") as f:
            f.write(json.dumps(rec) + "\n")
        print("got", name, rec["bytes"], flush=True)


def header(txt):
    h = {}
    for line in txt.decode("ascii", "replace").splitlines():
        if ":" in line:
            k, v = line.split(":", 1)
            h[k.strip()] = v.strip()
    return h


def read_product(tf, code):
    names = tf.getnames()
    dat = [n for n in names if code in n and n.endswith(".dat.gz")]
    txt = [n for n in names if code in n and n.endswith(".txt.gz")]
    if not dat or not txt:
        raise KeyError(code)
    h = header(gzip.decompress(tf.extractfile(txt[0]).read()))
    ncol, nrow = int(h["Number of columns"]), int(h["Number of rows"])
    x0, y1 = float(h["Minimum x-axis coordinate"]), float(h["Maximum y-axis coordinate"])
    res = float(h["X-axis resolution"])
    assert h["Data bytes per pixel"] == "2", h["Data bytes per pixel"]
    units = h["Data units"]
    div = float(units.split("/")[-1]) if "/" in units else 1.0
    a = np.frombuffer(gzip.decompress(tf.extractfile(dat[0]).read()), dtype=">i2").reshape(nrow, ncol)
    return a, (x0, y1, res), div, float(h["No data value"])


def window(a, b):
    OUT.mkdir(parents=True, exist_ok=True)
    lat0, lat1, lon0, lon1 = BOX
    for d in days(a, b):
        dest = OUT / f"{d:%Y%m%d}.npz"
        src = RAW / f"SNODAS_{d:%Y%m%d}.tar"
        if dest.exists() or not src.exists():
            continue
        out = {}
        with tarfile.open(src) as tf:
            for key, code in PRODUCTS.items():
                try:
                    arr, (x0, y1, res), div, nod = read_product(tf, code)
                except KeyError:
                    print(d, "no product", code, flush=True)
                    continue
                c0, c1 = int(round((lon0 - x0) / res)), int(round((lon1 - x0) / res))
                r0, r1 = int(round((y1 - lat1) / res)), int(round((y1 - lat0) / res))
                w = arr[r0:r1, c0:c1].astype(np.int32)
                if key in ("swe_mm", "depth_mm"):
                    # units are m / 1000 = mm: store as i16 mm
                    assert abs(div - 1000.0) < 1e-6, (key, div)
                    out[key] = np.where(w == nod, -9999, w).astype(np.int16)
                elif key == "snowfall":
                    out["snowfall_swe_mm"] = np.where(w == nod, np.nan, w / div).astype(np.float32)  # kg m^-2 = mm
                else:
                    out[key] = np.where(w == nod, np.nan, w / div).astype(np.float32)
                out["lat"] = (y1 - (np.arange(r0, r1) + 0.5) * res).astype(np.float64)
                out["lon"] = (x0 + (np.arange(c0, c1) + 0.5) * res).astype(np.float64)
        part = dest.with_name(dest.stem + ".part.npz")
        np.savez_compressed(part, **out)
        part.rename(dest)
        print("window", dest.name, {k: v.shape for k, v in out.items() if k not in ("lat", "lon")}, flush=True)


if __name__ == "__main__":
    cmd, a, b = sys.argv[1], sys.argv[2], sys.argv[3]
    {"fetch": fetch, "window": window}[cmd](a, b)
