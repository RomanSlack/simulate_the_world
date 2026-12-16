"""Ingest: download every ARCO-ERA5 chunk the snapshot builder needs for one UTC day.

Raw chunks (blosc-compressed Zarr bytes, immutable) go to $STW_DATA/raw/era5_arco/<date>/,
each written as .part and renamed when complete; manifest.jsonl gets one line per chunk
(variable, time index, url, sha256, bytes) the moment it lands, and reruns skip what exists.

  python fetch_day.py 2012-06-25 [--hours 0-23] [--workers 12]
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import threading
from concurrent.futures import ThreadPoolExecutor
from datetime import date, datetime

import arco

VARS_3D = ["fraction_of_cloud_cover", "specific_cloud_liquid_water_content",
           "specific_cloud_ice_water_content", "geopotential", "u_component_of_wind",
           "v_component_of_wind"]
VARS_2D = ["low_cloud_cover", "medium_cloud_cover", "high_cloud_cover", "total_cloud_cover",
           "cloud_base_height", "surface_pressure", "geopotential_at_surface", "land_sea_mask",
           "total_column_cloud_liquid_water", "total_column_cloud_ice_water",
           # clouds-0012: boundary-layer cumulus (lifting condensation level, mixed-layer depth)
           "2m_temperature", "2m_dewpoint_temperature", "boundary_layer_height",
           "convective_available_potential_energy"]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("day")
    ap.add_argument("--hours", default="0-23")
    ap.add_argument("--workers", type=int, default=12)
    ap.add_argument("--root", default=os.path.join(os.environ.get("STW_DATA", "/data/stw"), "raw", "era5_arco"))
    a = ap.parse_args()
    d = date.fromisoformat(a.day)
    h0, h1 = (int(x) for x in a.hours.split("-"))
    out = os.path.join(a.root, d.isoformat())
    os.makedirs(out, exist_ok=True)
    free = shutil.disk_usage(out).free / 1e9
    if free < 20:
        raise SystemExit(f"only {free:.1f} GB free on {out}; pipeline rule: stop below 20 GB")
    man_path = os.path.join(out, "manifest.jsonl")
    have = set()
    if os.path.exists(man_path):
        with open(man_path) as f:
            have = {(r["var"], r["t"]) for r in map(json.loads, filter(str.strip, f))}
    jobs = []
    for h in range(h0, h1 + 1):
        t = arco.time_index(datetime(d.year, d.month, d.day, h))
        jobs += [(v, t) for v in VARS_3D + VARS_2D if (v, t) not in have]
    print(f"{len(have)} chunks present, {len(jobs)} to fetch into {out}", flush=True)
    lock = threading.Lock()

    def job(vt):
        v, t = vt
        raw = arco.fetch_raw(v, t, cache_dir=out)
        rec = {"var": v, "t": t, "url": f"{arco.STORE}/{v}/{t}." + ("0.0.0" if v in arco.PRESSURE_LEVEL_VARS else "0.0"),
               "sha256": hashlib.sha256(raw).hexdigest(), "bytes": len(raw)}
        with lock, open(man_path, "a") as f:
            f.write(json.dumps(rec) + "\n")
        return rec

    total = 0
    with ThreadPoolExecutor(a.workers) as ex:
        for k, r in enumerate(ex.map(job, jobs)):
            total += r["bytes"]
            if k % 20 == 0:
                print(f"  {k + 1}/{len(jobs)} {total / 1e9:.2f} GB", flush=True)
    print("done", flush=True)


if __name__ == "__main__":
    main()
