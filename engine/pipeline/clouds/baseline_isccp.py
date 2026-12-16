"""ERA5 vs satellite cloud cover baseline for the default day (clouds-0004).

The task asked for MODIS MOD08_D3 / MYD08_D3. Neither is usable here: LAADS file downloads
redirect to an Earthdata login (HTTP 303), and no account may be created. The substitute is
ISCCP-H HGG (NOAA CDR, public domain, anonymous HTTPS from NCEI): 3-hourly, 1 x 1 deg
equal-angle, July 1983 to June 2017, so the times match ERA5 exactly instead of the ~10:30 /
13:30 local overpasses. HGG cldamt is int16 with scale 0.1 and offset 50 and no _FillValue
attribute: raw 32767 (fill) decodes to 3326.7 %, so values outside 0 to 100 are masked.

For each 3-hourly time: ERA5 tcc (0.25 deg, from the ARCO cache that fetch_day.py filled) is
averaged area-weighted onto the ISCCP 1 deg cells; compared with ISCCP cldamt / 100 where
ISCCP is valid. Reports bias (ERA5 - ISCCP), Pearson correlation and RMSE, globally
(area-weighted) and in latitude bands, per time and for the whole day.

Downloads are written as they complete and skipped on rerun.

usage: baseline_isccp.py 2012-06-25
"""

import datetime as dt
import hashlib
import json
import os
import sys
import urllib.request

import numpy as np
import xarray as xr

import arco

DATA = os.environ.get("STW_DATA", "/data/stw")
BASE = ("https://www.ncei.noaa.gov/data/international-satellite-cloud-climate-project-"
        "isccp-h-series-data/access/isccp-basic/hgg/{ym}/"
        "ISCCP-Basic.HGG.v01r00.GLOBAL.{y}.{m}.{d}.{hh}00.GPC.10KM.CS00.EA1.00.nc")


def fetch(day, hour, out_dir):
    url = BASE.format(ym=day.strftime("%Y%m"), y=day.strftime("%Y"), m=day.strftime("%m"),
                      d=day.strftime("%d"), hh=f"{hour:02d}")
    path = os.path.join(out_dir, url.rsplit("/", 1)[1])
    if not os.path.exists(path):
        tmp = path + ".part"
        with urllib.request.urlopen(url, timeout=120) as r, open(tmp, "wb") as f:
            f.write(r.read())
        os.replace(tmp, path)
    sha = hashlib.sha256(open(path, "rb").read()).hexdigest()
    return path, url, sha


def to_1deg(field, lat):
    """0.25 deg ERA5 (721 x 1440, lat 90..-90, lon 0..359.75, point values) to 1 deg cells
    (180 x 360, lat 89.5..-89.5, lon 0.5..359.5): each 1 deg cell averages the 4 x 4 nodes
    strictly inside it (node centres at 0.125, 0.375, ... offsets are not on the grid, so use
    the 5 x 5 nodes on the cell's closed boundary with half weights at edges and quarter
    weights at corners, i.e. the trapezoid rule), weighted by cos(lat)."""
    w1 = np.array([0.5, 1, 1, 1, 0.5])
    out = np.zeros((180, 360))
    coslat = np.cos(np.radians(lat))
    f = np.concatenate([field, field[:, :1]], axis=1)  # wrap longitude
    c = np.concatenate([coslat[:, None] * np.ones((1, 1441))], axis=0)
    for i in range(180):
        rows = slice(4 * i, 4 * i + 5)
        wr = w1[:, None] * c[rows]
        for j in range(360):
            cols = slice(4 * j, 4 * j + 5)
            ww = wr[:, :5] * w1[None, :]
            out[i, j] = np.sum(ww * f[rows, cols]) / np.sum(ww)
    return out


def stats(a, b, w):
    m = np.isfinite(a) & np.isfinite(b)
    a, b, w = a[m], b[m], w[m]
    w = w / w.sum()
    bias = np.sum(w * (a - b))
    ma, mb = np.sum(w * a), np.sum(w * b)
    cov = np.sum(w * (a - ma) * (b - mb))
    r = cov / np.sqrt(np.sum(w * (a - ma) ** 2) * np.sum(w * (b - mb) ** 2))
    rmse = np.sqrt(np.sum(w * (a - b) ** 2))
    return {"bias": round(float(bias), 4), "r": round(float(r), 4), "rmse": round(float(rmse), 4),
            "era5_mean": round(float(ma), 4), "isccp_mean": round(float(mb), 4),
            "cells": int(m.sum())}


def main():
    day = dt.datetime.strptime(sys.argv[1], "%Y-%m-%d")
    raw_dir = os.path.join(DATA, "raw", "isccp_h_hgg", day.strftime("%Y%m%d"))
    os.makedirs(raw_dir, exist_ok=True)
    out_dir = os.path.join(DATA, "derived", "clouds", "baseline")
    os.makedirs(out_dir, exist_ok=True)
    era_cache = os.path.join(DATA, "raw", "era5_arco", day.strftime("%Y-%m-%d"))
    lat, _lon = arco.grid()
    lat1 = np.arange(89.5, -90, -1.0)
    w1 = np.cos(np.radians(lat1))[:, None] * np.ones((1, 360))
    all_e, all_i, all_w = [], [], []
    per_time = []
    files = []
    for hour in range(0, 24, 3):
        path, url, sha = fetch(day, hour, raw_dir)
        files.append({"url": url, "sha256": sha, "bytes": os.path.getsize(path)})
        ds = xr.open_dataset(path, decode_times=False)
        ca = ds["cldamt"].values.squeeze().astype(float)  # percent; lat ascending?
        ilat = ds["lat"].values
        ilon = ds["lon"].values
        if ilat[0] < ilat[-1]:
            ca = ca[::-1]
            ilat = ilat[::-1]
        assert np.allclose(ilat, lat1), ilat[:3]
        if ilon[0] < 0:  # -179.5..179.5 -> 0.5..359.5
            k = int(np.argmin(np.abs(ilon - 0.5)))
            ca = np.roll(ca, -k, axis=1)
            ilon = np.roll(ilon, -k) % 360
        assert np.allclose(ilon, np.arange(0.5, 360, 1.0)), ilon[:3]
        ca[(ca < 0) | (ca > 100)] = np.nan
        isccp = ca / 100.0
        t = arco.time_index(day + dt.timedelta(hours=hour))
        tcc, _, _ = arco.fetch("total_cloud_cover", t, era_cache)
        era = to_1deg(tcc.astype(float), lat)
        st = {"hour": hour, "global": stats(era, isccp, w1)}
        for name, lo, hi in [("60S-90S", -90, -60), ("30S-60S", -60, -30), ("30S-30N", -30, 30),
                             ("30N-60N", 30, 60), ("60N-90N", 60, 90)]:
            band = (lat1 >= lo) & (lat1 < hi)
            st[name] = stats(era[band], isccp[band], w1[band])
        per_time.append(st)
        print(json.dumps(st["global"] | {"hour": hour}))
        all_e.append(era)
        all_i.append(isccp)
        all_w.append(w1)
    e, i_, w = np.stack(all_e), np.stack(all_i), np.stack(all_w)
    day_stats = {"global": stats(e, i_, w)}
    for name, lo, hi in [("60S-90S", -90, -60), ("30S-60S", -60, -30), ("30S-30N", -30, 30),
                         ("30N-60N", 30, 60), ("60N-90N", 60, 90)]:
        band = (lat1 >= lo) & (lat1 < hi)
        day_stats[name] = stats(e[:, band], i_[:, band], w[:, band])
    # Daily means per cell (8 times) correlate better than snapshots: report both.
    em, im = np.nanmean(e, axis=0), np.nanmean(i_, axis=0)
    day_stats["daily_mean_global"] = stats(em, im, w1)
    res = {"date": sys.argv[1], "reference": "ISCCP-H HGG v01r00 (NOAA CDR, public domain)",
           "era5": "ARCO-ERA5 total_cloud_cover, 0.25 deg averaged to 1 deg (trapezoid, cos lat)",
           "why_not_modis": "LAADS downloads need an Earthdata login (no account may be created)",
           "files": files, "day": day_stats, "per_time": per_time}
    out = os.path.join(out_dir, f"era5_vs_isccp-{sys.argv[1]}.json")
    with open(out, "w") as f:
        json.dump(res, f, indent=1)
    print(json.dumps(day_stats, indent=1))
    print("wrote", out)


if __name__ == "__main__":
    main()
