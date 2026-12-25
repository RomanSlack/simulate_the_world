"""Measured clear-sky sun and sky irradiance at Salt Lake City, any hour (NOAA GML SOLRAD/ISIS station slc).

Station: 40.77 N, 111.95 W, 1288 m, valley floor, 10 km north-west of the Valley View. One-minute means of direct
normal (NIP), diffuse (shaded, no thermal offset) and global horizontal irradiance, W/m2, broadband 0.3 to 3 um.
Source and format: https://gml.noaa.gov/aftp/data/radiation/isis/slc/README_SOLRAD.txt
A day counts as clear at the wanted time when, within 20 minutes of it, direct and diffuse are flagged good,
direct changes by less than 2 % after a straight line is removed, diffuse by less than 3 %, direct + diffuse closes on
global within 5 %, and the cloudless DNI limit holds (direct over 60 % of 1361 W/m2 x 0.75^(airmass^0.678)).
Smoke passes this screen (it is smooth), so look at the percentiles: the high DNI end is clean air.

  python solrad_slc.py fetch DIR DOY0 DOY1 [YEAR0 YEAR1]        (about 130 kB a day, skips what is there)
  python solrad_slc.py table DIR UTC_HOUR [DOY0 DOY1]           (UTC_HOUR decimal; 16:00 MDT is 22.0)
  python solrad_slc.py day DIR YYYY-MM-DDTHH:MM                 (one moment, e.g. a photo)
"""
import subprocess
import sys
from datetime import datetime
from pathlib import Path

import numpy as np

URL = "https://gml.noaa.gov/aftp/data/radiation/isis/slc"


def load(p):
    rows = [r.split() for r in Path(p).read_text().replace("\r", "\n").split("\n")[2:]]
    a = np.array([[float(x) for x in r[:16]] for r in rows if len(r) >= 14 and len(r[:16]) == 16])
    return dict(h=a[:, 6], zen=a[:, 7], ghi=a[:, 8], dni=a[:, 10], qd=a[:, 11], dhi=a[:, 12], qs=a[:, 13]) if len(a) else None


def at(d, hour, half=1 / 3):
    m = np.abs(d["h"] - hour) <= half
    if m.sum() < 30:
        return None
    g = {k: v[m] for k, v in d.items()}
    mu = np.cos(np.radians(g["zen"]))
    fit = lambda y: y - np.polyval(np.polyfit(g["h"] - hour, y, 1), g["h"] - hour)  # noqa: E731
    r = {k: float(np.polyval(np.polyfit(g["h"] - hour, g[k], 1), 0)) for k in ("zen", "ghi", "dni", "dhi")}
    muc = np.cos(np.radians(r["zen"]))
    r["dir_h"] = r["dni"] * muc
    r["clear"] = bool((g["qd"] == 0).all() and (g["qs"] == 0).all() and g["dni"].min() > 0 and g["dhi"].min() > 0
                      and np.ptp(fit(g["dni"])) < 0.02 * r["dni"] + 4 and np.ptp(fit(g["dhi"])) < 0.03 * r["dhi"] + 3
                      and abs(np.mean(g["dni"] * mu + g["dhi"]) / np.mean(g["ghi"]) - 1) < 0.05
                      and r["dni"] > 0.6 * 1361 * 0.75 ** (max(muc, 0.03) ** -0.678))
    return r


def main():
    cmd, dr = sys.argv[1], Path(sys.argv[2])
    if cmd == "fetch":
        d0, d1 = int(sys.argv[3]), int(sys.argv[4])
        y0, y1 = (int(sys.argv[5]), int(sys.argv[6])) if len(sys.argv) > 6 else (2008, 2026)
        cfg = "".join(f"url={URL}/{y}/slc{y % 100:02d}{d:03d}.dat\noutput={dr}/slc{y % 100:02d}{d:03d}.dat\n"
                      for y in range(y0, y1 + 1) for d in range(d0, d1 + 1) if not (dr / f"slc{y % 100:02d}{d:03d}.dat").exists())
        dr.mkdir(parents=True, exist_ok=True)
        subprocess.run(["curl", "-sS", "-f", "--retry", "2", "--parallel", "--parallel-max", "3", "-K", "-"], input=cfg.encode())
    elif cmd == "day":
        t = datetime.fromisoformat(sys.argv[3])
        r = at(load(dr / f"slc{t:%y%j}.dat"), t.hour + t.minute / 60)
        print({k: (round(v, 1) if isinstance(v, float) else v) for k, v in r.items()}, "sky/sun on level ground", round(r["dhi"] / r["dir_h"], 3))
    else:
        hour = float(sys.argv[3])
        lo, hi = (int(sys.argv[4]), int(sys.argv[5])) if len(sys.argv) > 5 else (1, 366)
        n, ok = 0, []
        for f in sorted(dr.glob("slc[0-9][0-9][0-9][0-9][0-9].dat")):
            if not lo <= int(f.stem[5:]) <= hi:
                continue
            d = load(f)
            r = at(d, hour) if d else None
            n += r is not None
            if r and r["clear"]:
                ok.append((f.stem, r))
        print(f"{len(ok)} clear of {n} days at {hour} UTC")
        if not ok:
            return
        A = {k: np.array([r[k] for _, r in ok]) for k in ("zen", "dni", "dhi", "ghi", "dir_h")}
        A["dhi/dir_h"] = A["dhi"] / A["dir_h"]
        A["dhi/ghi"] = A["dhi"] / (A["dhi"] + A["dir_h"])
        o = np.argsort(-A["dni"])
        q = max(1, len(o) // 4)
        print(f"{'':10s} {'clean 25%':>10s} {'median':>10s} {'hazy 25%':>10s}   (days sorted by direct sun)")
        for k, v in A.items():
            print(f"{k:10s} {np.median(v[o[:q]]):10.3f} {np.median(v):10.3f} {np.median(v[o[-q:]]):10.3f}")
        print("cleanest:", ", ".join(ok[i][0] for i in o[:5]))


main()
