"""Deterministic choice of the default Natural Present weather day (clouds-0004, spec Decision 1).

Ranking, as written in layers/clouds/README.md:
  candidates  every day of 1991 to 2020 within 15 days of 21 June (6 June to 6 July), at the
              path hour 18:00 UTC (noon MDT), from ERA5 (ARCO-ERA5 0.25 deg, anonymous HTTPS);
  filter 1    Salt Lake area total cloud cover inside the climatological interquartile range,
              where "climatological" = the 930 candidate days themselves (30 years x 31 days);
  filter 2    global area-weighted total cloud cover within 1 standard deviation of its mean
              over the same 930 days (the "monthly mean" of the spec: a 31-day window);
  filter 3    low or mid cloud over the Wasatch: max(mean lcc, mean mcc) >= 1/8 (one okta,
              WMO "few") over the 2 x 2 cells around Twin Peaks;
  score       |SLC - median| / IQR + |global - median| / sigma, smallest first;
              ties broken by earliest date.

Boxes (0.25 deg cell centres, inclusive):
  Salt Lake area  40.25 to 41.25 N, 112.25 to 111.25 W (25 cells: valley, Wasatch Front, Oquirrhs,
                  south shore of the Great Salt Lake)
  Wasatch         40.50 to 40.75 N, 111.75 to 111.50 W (4 cells containing Twin Peaks,
                  40.595 N 111.721 W)

Every fetched chunk's sha256 is written to the results file the moment it is reduced, so reruns
skip finished days and anyone can check that the inputs are the same bytes. Usage:

  python select_day.py --out $STW_DATA/derived/clouds/selection   [--workers 16]
"""
from __future__ import annotations

import argparse
import json
import os
import threading
from concurrent.futures import ThreadPoolExecutor
from datetime import date, datetime, timedelta

import numpy as np

import arco

YEARS = range(1991, 2021)
HOUR = 18
WINDOW_DAYS = 15
OKTA = 1.0 / 8.0
SLC_LAT = (40.25, 41.25)
SLC_LON = (247.75, 248.75)  # 112.25 W to 111.25 W
WAS_LAT = (40.50, 40.75)
WAS_LON = (248.25, 248.50)  # 111.75 W to 111.50 W


def candidates() -> list[date]:
    out = []
    for y in YEARS:
        c = date(y, 6, 21)
        out += [c + timedelta(days=d) for d in range(-WINDOW_DAYS, WINDOW_DAYS + 1)]
    return out


def box_mean(field, lat, lon, w, la, lo):
    i = np.where((lat >= la[0] - 1e-9) & (lat <= la[1] + 1e-9))[0]
    j = np.where((lon >= lo[0] - 1e-9) & (lon <= lo[1] + 1e-9))[0]
    sub = field[np.ix_(i, j)].astype(np.float64)
    ww = w[i][:, None] * np.ones((1, len(j)))
    return float((sub * ww).sum() / ww.sum())


def load(path):
    rows = {}
    if os.path.exists(path):
        with open(path) as f:
            for line in f:
                line = line.strip()
                if line:
                    r = json.loads(line)
                    rows[r["date"]] = r
    return rows


def run_stage(days, path, work, workers):
    done = load(path)
    todo = [d for d in days if d.isoformat() not in done]
    lock = threading.Lock()
    print(f"{path}: {len(done)} done, {len(todo)} to fetch", flush=True)

    def job(d):
        r = work(d)
        with lock, open(path, "a") as f:
            f.write(json.dumps(r) + "\n")
            f.flush()
        return r

    with ThreadPoolExecutor(workers) as ex:
        for k, _ in enumerate(ex.map(job, todo)):
            if k % 50 == 0:
                print(f"  {k + 1}/{len(todo)}", flush=True)
    return load(path)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--workers", type=int, default=16)
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    lat, lon = arco.grid()
    w = arco.cell_area_weights(lat)
    wsum = w.sum() * arco.NLON
    days = candidates()

    def stage1(d):
        t = arco.time_index(datetime(d.year, d.month, d.day, HOUR))
        f, sha, n = arco.fetch("total_cloud_cover", t)
        return {"date": d.isoformat(), "t": t,
                "global_tcc": float((f.astype(np.float64) * w[:, None]).sum() / wsum),
                "slc_tcc": box_mean(f, lat, lon, w, SLC_LAT, SLC_LON),
                "sha256_tcc": sha, "bytes": n}

    s1 = run_stage(days, os.path.join(a.out, "stage1_tcc.jsonl"), stage1, a.workers)
    rows = [s1[d.isoformat()] for d in days]
    slc = np.array([r["slc_tcc"] for r in rows])
    glo = np.array([r["global_tcc"] for r in rows])
    q25, q50, q75 = (float(np.percentile(slc, p)) for p in (25, 50, 75))
    iqr = q75 - q25
    gmean, gstd, gmed = float(glo.mean()), float(glo.std()), float(np.median(glo))
    pass12 = [r for r in rows if q25 <= r["slc_tcc"] <= q75 and abs(r["global_tcc"] - gmean) <= gstd]

    def stage2(d):
        t = arco.time_index(datetime(d.year, d.month, d.day, HOUR))
        lcc, sl, _ = arco.fetch("low_cloud_cover", t)
        mcc, sm, _ = arco.fetch("medium_cloud_cover", t)
        return {"date": d.isoformat(), "was_lcc": box_mean(lcc, lat, lon, w, WAS_LAT, WAS_LON),
                "was_mcc": box_mean(mcc, lat, lon, w, WAS_LAT, WAS_LON),
                "sha256_lcc": sl, "sha256_mcc": sm}

    s2 = run_stage([date.fromisoformat(r["date"]) for r in pass12],
                   os.path.join(a.out, "stage2_lmcc.jsonl"), stage2, a.workers)
    ranked = []
    for r in pass12:
        x = s2[r["date"]]
        lm = max(x["was_lcc"], x["was_mcc"])
        score = abs(r["slc_tcc"] - q50) / iqr + abs(r["global_tcc"] - gmed) / gstd
        ranked.append({**r, **x, "was_low_or_mid": lm, "pass3": lm >= OKTA, "score": score})
    final = sorted([r for r in ranked if r["pass3"]], key=lambda r: (round(r["score"], 12), r["date"]))

    summary = {
        "store": arco.STORE_ID, "hour_utc": HOUR, "n_candidates": len(rows),
        "slc_q25_q50_q75": [q25, q50, q75], "global_mean_std_median": [gmean, gstd, gmed],
        "n_pass_slc_and_global": len(pass12), "n_pass_all": len(final),
        "chosen": final[0]["date"] if final else None,
        "top5": [{k: r[k] for k in ("date", "score", "slc_tcc", "global_tcc", "was_lcc", "was_mcc")}
                 for r in final[:5]],
        "input_digest": __import__("hashlib").sha256(
            "".join(r["sha256_tcc"] for r in rows).encode()).hexdigest(),
    }
    with open(os.path.join(a.out, "selection.json"), "w") as f:
        json.dump(summary, f, indent=1)
    print(f"candidates {len(rows)}; SLC tcc quartiles {q25:.3f} / {q50:.3f} / {q75:.3f}; "
          f"global tcc mean {gmean:.4f} sd {gstd:.4f} median {gmed:.4f}")
    print(f"pass SLC IQR and global 1 sigma: {len(pass12)}; plus Wasatch low/mid >= 1/8: {len(final)}")
    print("rank date        score   SLC_tcc global_tcc Wasatch_lcc Wasatch_mcc")
    for k, r in enumerate(final[:5]):
        print(f"{k + 1:4d} {r['date']}  {r['score']:.4f}  {r['slc_tcc']:.3f}   {r['global_tcc']:.4f}"
              f"     {r['was_lcc']:.3f}       {r['was_mcc']:.3f}")
    print("chosen:", summary["chosen"])


if __name__ == "__main__":
    main()
