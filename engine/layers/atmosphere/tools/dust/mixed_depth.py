#!/usr/bin/env python3
"""Depth of the dusty layer: mixed layer of the 00 UTC (17 MST) Salt Lake City sounding on the
dust days of airport_dust.py that had a report between 12 and 20 h (ADR 0302). The top is where
the potential temperature first exceeds its value 100 to 500 m above the ground by 1.5 K.
Usage: mixed_depth.py days.txt cache.jsonl   (one sounding a request, each saved at once)
"""
import datetime as dt, json, os, sys, time, urllib.request

URL = "https://mesonet.agron.iastate.edu/json/raob.py?ts=%s0000&station=KSLC"


def depth(profile):
    p = [(x["hght"], (x["tmpc"] + 273.15) * (1000 / x["pres"]) ** 0.2857) for x in profile if x["tmpc"] is not None and x["hght"] is not None]
    if len(p) < 6:
        return None
    z0 = p[0][0]
    low = [t for z, t in p if 100 <= z - z0 <= 500]
    if not low:
        return None
    base = sum(low) / len(low)
    for (z1, t1), (z2, t2) in zip(p, p[1:]):
        if z2 - z0 > 500 and t2 > base + 1.5:
            f = 0 if t1 > base + 1.5 or t2 == t1 else (base + 1.5 - t1) / (t2 - t1)
            return z1 + max(f, 0) * (z2 - z1) - z0
    return None


have = {}
if os.path.exists(sys.argv[2]):
    have = {r["day"]: r["depth_m"] for r in map(json.loads, open(sys.argv[2]))}
for d in open(sys.argv[1]).read().split():
    if d in have:
        continue
    ts = (dt.date.fromisoformat(d) + dt.timedelta(days=1)).strftime("%Y%m%d")
    try:
        j = json.load(urllib.request.urlopen(URL % ts, timeout=40))
        have[d] = depth(j["profiles"][0]["profile"]) if j["profiles"] else None
    except Exception as e:
        print(d, e, file=sys.stderr)
        continue
    with open(sys.argv[2], "a") as f:
        f.write(json.dumps({"day": d, "depth_m": have[d]}) + "\n")
    time.sleep(0.3)
for name, ms in (("all", range(1, 13)), ("Mar-May", (3, 4, 5)), ("Jun-Sep", (6, 7, 8, 9))):
    v = sorted(x for d, x in have.items() if x and int(d[5:7]) in ms)
    print(name, len(v), "depth m p10 p50 p90:", [round(v[int(q * len(v))]) for q in (0.1, 0.5, 0.9)])
