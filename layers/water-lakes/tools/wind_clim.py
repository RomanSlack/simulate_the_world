"""June 10 m wind climatology over the lakes, by hour of day (water-lakes-0005).

Sources (each raw response saved under $STW_DATA/raw/lakes/wind/ as it arrives; a rerun
skips what is there):
  ERA5 hourly 10 m wind (Hersbach et al. 2020, Copernicus C3S, licence: Copernicus
    licence with attribution) at the nearest 0.25 deg cell, through the Open-Meteo
    historical API (`models=era5`, `cell_selection=nearest`), June 1991 to 2020.
    Points: Great Salt Lake Gilbert Bay (41.00 N, 112.50 W, an ERA5 lake cell) and
    Utah Lake (40.25 N, 111.75 W), Wasatch tarns (40.60 N, 111.70 W: a mountain cell whose
    smoothed terrain cannot resolve cirque shelter; UNVERIFIED for the tarns themselves).
  NOAA ISD hourly (public domain, AWS open data `noaa-global-hourly-pds`), measured at
    Salt Lake City Intl (KSLC, 725720-24127, 4 km from the GSL's south shore marshes) and
    Provo (KPVU, 725724-24174, on Utah Lake's east shore), June 2006 to 2020 (KPVU's
    current record starts 2006). WND field: direction, speed (0.1 m/s), quality codes
    0/1/4/5/9 kept, calms (speed 0) kept as 0.

Output (small, committed): layers/water-lakes/wind_june.json. Per lake and local hour (MDT,
UTC-6): ERA5 median, p25, p75 speed and the speed-weighted vector-mean direction (where the
wind blows FROM, deg), plus the station's median at the same hour and the ERA5 / station
median ratio over the overlap years 2006 to 2020 (a check, not a correction).

Usage: python -I wind_clim.py [fetch|summary]
"""
import csv
import io
import json
import os
import sys
import time
from pathlib import Path

import numpy as np
import requests

RAW = Path(os.environ.get("STW_DATA", "/data/stw")) / "raw/lakes/wind"
HERE = Path(__file__).resolve().parent
OUT = HERE.parent / "wind_june.json"
POINTS = {"gsl": (41.00, -112.50), "utah": (40.25, -111.75), "tarns": (40.60, -111.70)}
STATIONS = {"gsl": "72572024127", "utah": "72572424174"}
ERA5_YEARS = range(1991, 2021)
ISD_YEARS = range(2006, 2021)
UTC_TO_MDT = -6


def get(url, path, binary=False):
    if path.exists():
        return
    for attempt in range(6):
        try:
            r = requests.get(url, timeout=180, headers={"User-Agent": "stw-data-pipeline"})
            if r.status_code == 429:
                time.sleep(60)
                continue
            r.raise_for_status()
            break
        except requests.RequestException:
            if attempt == 5:
                raise
            time.sleep(5 + 10 * attempt)
    tmp = path.with_suffix(".tmp")
    tmp.write_bytes(r.content)
    tmp.rename(path)
    print("saved", path.name, flush=True)


def fetch():
    RAW.mkdir(parents=True, exist_ok=True)
    for name, (lat, lon) in POINTS.items():
        for y in ERA5_YEARS:
            get("https://archive-api.open-meteo.com/v1/archive?"
                f"latitude={lat}&longitude={lon}&start_date={y}-06-01&end_date={y}-06-30"
                "&hourly=wind_speed_10m,wind_direction_10m&wind_speed_unit=ms&timezone=GMT&models=era5&cell_selection=nearest",
                RAW / f"era5_{name}_{y}.json")
            time.sleep(1)
    for name, st in STATIONS.items():
        for y in ISD_YEARS:
            path = RAW / f"isd_{st}_{y}_june.csv"
            if path.exists():
                continue
            r = requests.get(f"https://noaa-global-hourly-pds.s3.amazonaws.com/{y}/{st}.csv", timeout=300)
            if r.status_code == 404:
                print("missing", st, y)
                continue
            r.raise_for_status()
            rows = csv.reader(io.StringIO(r.text))
            head = next(rows)
            i_date, i_wnd = head.index("DATE"), head.index("WND")
            keep = [(row[i_date], row[i_wnd]) for row in rows if row[i_date][5:7] == "06"]
            with open(path, "w", newline="") as fh:
                csv.writer(fh).writerows([("DATE", "WND")] + keep)
            print("saved", path.name, len(keep), flush=True)


def era5(name, years):
    out = []
    for y in years:
        j = json.load(open(RAW / f"era5_{name}_{y}.json"))
        h = j["hourly"]
        for t, s, d in zip(h["time"], h["wind_speed_10m"], h["wind_direction_10m"]):
            if s is not None and d is not None:
                out.append((y, (int(t[11:13]) + UTC_TO_MDT) % 24, s, d))
    return out, (j["latitude"], j["longitude"], j.get("elevation"))


def isd(st, years):
    out = []
    for y in years:
        path = RAW / f"isd_{st}_{y}_june.csv"
        if not path.exists():
            continue
        seen = set()
        for row in list(csv.DictReader(open(path))):
            d, q_d, typ, s, q_s = row["WND"].split(",")
            if s == "9999" or q_s not in "01459" or row["DATE"][:13] in seen:
                continue
            seen.add(row["DATE"][:13])  # one report per hour (the first: METAR/SYNOP duplicates)
            out.append((y, (int(row["DATE"][11:13]) + UTC_TO_MDT) % 24, int(s) / 10.0, None if d == "999" else int(d)))
    return out


def vec_dir(rows):
    u = sum(-s * np.sin(np.radians(d)) for _, _, s, d in rows if d is not None)
    v = sum(-s * np.cos(np.radians(d)) for _, _, s, d in rows if d is not None)
    return float(np.degrees(np.arctan2(-u, -v)) % 360.0)  # direction the wind comes FROM


def summary():
    res = {"schema": "stw.water-lakes.wind-june/1", "local_time": "MDT (UTC-6)",
           "sources": __doc__.split("Output")[0].strip(), "lakes": {}}
    for name in POINTS:
        e_all, cell = era5(name, ERA5_YEARS)
        e_ov, _ = era5(name, ISD_YEARS)
        st = isd(STATIONS[name], ISD_YEARS) if name in STATIONS else []
        hours = []
        for h in range(24):
            e = [r for r in e_all if r[1] == h]
            sp = np.array([r[2] for r in e])
            eo = np.array([r[2] for r in e_ov if r[1] == h])
            so = np.array([r[2] for r in st if r[1] == h])
            hours.append({"hour": h, "era5_median_ms": round(float(np.median(sp)), 2),
                          "era5_p25_ms": round(float(np.percentile(sp, 25)), 2), "era5_p75_ms": round(float(np.percentile(sp, 75)), 2),
                          "era5_from_deg": round(vec_dir(e), 1),
                          "station_median_ms": round(float(np.median(so)), 2) if len(so) else None,
                          "station_from_deg": round(vec_dir([r for r in st if r[1] == h]), 1) if len(so) else None,
                          "era5_over_station_2006_2020": round(float(np.median(eo) / np.median(so)), 3) if len(so) and np.median(so) > 0 else None,
                          "n_era5": len(sp), "n_station": len(so)})
        # The engine's choice per lake ("use"): GSL from the ERA5 lake cell (the lake spans
        # many cells); Utah Lake from the KPVU measurement (its ERA5 cell is mostly shore and
        # reads 0.4 to 0.9x the station); tarns from ERA5 (no station).
        use = "station" if name == "utah" else "era5"
        for h in hours:
            h["use_ms"] = h["station_median_ms"] if use == "station" else h["era5_median_ms"]
            h["use_from_deg"] = h["station_from_deg"] if use == "station" else h["era5_from_deg"]
        res["lakes"][name] = {"era5_cell": cell, "station": STATIONS.get(name), "use": use, "hours": hours}
    json.dump(res, open(OUT, "w"), indent=1)
    open(OUT, "a").write("\n")
    for name, v in res["lakes"].items():
        print(name, v["era5_cell"])
        for h in v["hours"]:
            print(f"  {h['hour']:2d}h era5 {h['era5_median_ms']:4.1f} ({h['era5_p25_ms']:.1f}-{h['era5_p75_ms']:.1f}) from {h['era5_from_deg']:5.0f}"
                  f" | station {h['station_median_ms']} from {h['station_from_deg']} | ratio {h['era5_over_station_2006_2020']}"
                  f" | use {h['use_ms']} from {h['use_from_deg']}")


if __name__ == "__main__":
    {"fetch": fetch, "summary": summary}[sys.argv[1] if len(sys.argv) > 1 else "fetch"]()
