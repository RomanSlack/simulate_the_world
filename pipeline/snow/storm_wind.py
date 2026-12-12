"""Storm drift wind for a snow field: the wind that shaped drift tails behind emergent tufts
(ADR 0038 amendment 1), added to the field's meta.json as "storm_wind".

    /data/stw/.venv/bin/python -I pipeline/run.py snow.storm_wind 20130201T1500

Source: NOAA ASOS hourly METARs for KSLC (Salt Lake City airport, about 10 km from the
Valley View pose) through the Iowa Environmental Mesonet archive, cached raw under
$STW_DATA/raw/snow/asos/. Window: the 7 days before the field's instant. Only hours
reporting snow (SN in the present weather) count, weighted by the drift transport, which
grows about as the cube of the wind speed above a threshold (Pomeroy and Gray 1990; Li and
Pomeroy 1997 give 4 to 11 m/s for the threshold of dry snow; 5 m/s used here). The
weighted downwind directions are grouped into 45 degree sectors; the two strongest sectors
become two modes (downwind azimuth, share of the transport), because a storm often blows
from two directions (pre- and post-frontal).
"""
import csv
import datetime as dt
import io
import json
import math
import os
import sys
import urllib.request
from pathlib import Path

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
STATION = "SLC"
THRESHOLD_MS = 5.0
URL = ("https://mesonet.agron.iastate.edu/cgi-bin/request/asos.py?station={st}&data=drct&data=sknt"
       "&data=wxcodes&data=p01i&year1={a.year}&month1={a.month}&day1={a.day}&year2={b.year}&month2={b.month}"
       "&day2={b.day}&tz=Etc/UTC&format=onlycomma&latlon=no&missing=M&trace=T&direct=no&report_type=3")


def fetch(t0, t1):
    raw = STW / "raw/snow/asos" / f"{STATION}_{t0:%Y%m%d}_{t1:%Y%m%d}.csv"
    if not raw.exists():
        raw.parent.mkdir(parents=True, exist_ok=True)
        req = urllib.request.Request(URL.format(st=STATION, a=t0, b=t1), headers={"User-Agent": "stw-data-pipeline"})
        data = urllib.request.urlopen(req, timeout=120).read()
        tmp = raw.with_suffix(".part")
        tmp.write_bytes(data)
        tmp.rename(raw)
    return raw


def modes(rows, t_end):
    sectors = [[0.0, 0.0, 0.0] for _ in range(8)]  # weight, sum sin, sum cos of downwind
    total = 0.0
    for r in rows:
        if "SN" not in (r["wxcodes"] or ""):
            continue
        t = dt.datetime.strptime(r["valid"], "%Y-%m-%d %H:%M")
        if t > t_end:
            continue
        if r["drct"] in ("M", "") or r["sknt"] in ("M", ""):
            continue
        u = float(r["sknt"]) * 0.514444
        w = max(u - THRESHOLD_MS, 0.0) ** 3
        if w <= 0.0:
            continue
        to = math.radians(float(r["drct"]) + 180.0)
        k = int(((math.degrees(to) % 360.0) + 22.5) // 45.0) % 8
        sectors[k][0] += w
        sectors[k][1] += w * math.sin(to)
        sectors[k][2] += w * math.cos(to)
        total += w
    best = sorted(sectors, key=lambda s: -s[0])[:2]
    out = []
    for s in best:
        if s[0] > 0.0:
            out.append({"toward_deg": round(math.degrees(math.atan2(s[1], s[2])) % 360.0, 1), "share": round(s[0] / total, 3)})
    return out, total


def main(key):
    d = STW / "derived/snow-ice/field/v1" / key
    meta_p = d / "meta.json"
    meta = json.loads(meta_p.read_text())
    t_end = dt.datetime.strptime(key, "%Y%m%dT%H%M")
    t0 = t_end - dt.timedelta(days=7)
    raw = fetch(t0.date(), t_end.date() + dt.timedelta(days=1))
    rows = list(csv.DictReader(io.StringIO(raw.read_text())))
    m, total = modes(rows, t_end)
    meta["storm_wind"] = {
        "modes": m,
        "station": f"K{STATION}",
        "window_utc": [f"{t0:%Y-%m-%dT%H:%MZ}", f"{t_end:%Y-%m-%dT%H:%MZ}"],
        "weight": f"snow hours, (u - {THRESHOLD_MS} m/s)^3",
        "source": f"{raw.relative_to(STW)} (NOAA ASOS via Iowa Environmental Mesonet)",
    }
    meta_p.write_text(json.dumps(meta, indent=1))
    print(json.dumps(meta["storm_wind"], indent=1))


if __name__ == "__main__":
    main(sys.argv[1])
