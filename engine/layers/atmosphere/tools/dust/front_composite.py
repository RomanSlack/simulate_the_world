#!/usr/bin/env python3
"""Extinction (3 / visibility) at Salt Lake City airport around the cold front of each dust day
(ADR 0302): median and quartiles by hour from the wind shift. The shift is the first report with
wind from 250 to 360 degrees after at least two of the four hours before had wind from 130 to 230.
Usage: front_composite.py slc.csv days.txt
"""
import collections, csv, datetime as dt, statistics as st, sys

want = set(open(sys.argv[2]).read().split())
rows = collections.defaultdict(list)
keep = {str(dt.date.fromisoformat(d) + dt.timedelta(days=k)) for d in want for k in (-1, 0, 1)}
for r in csv.DictReader(open(sys.argv[1])):
    d = r["valid"][:10]
    if d in keep and r["vsby"]:
        f = lambda k: float(r[k]) if r[k] else None
        rows[d].append((dt.datetime.strptime(r["valid"], "%Y-%m-%d %H:%M"), f("vsby"), f("drct"), f("sknt"), r["wxcodes"]))
S = lambda w: w[2] is not None and w[3] and 130 <= w[2] <= 230 and w[3] > 8
NW = lambda w: w[2] is not None and w[3] and 250 <= w[2] <= 360
bins, wind, used, before = collections.defaultdict(list), collections.defaultdict(list), 0, []
for d in sorted(want):
    d0 = dt.date.fromisoformat(d)
    v = sorted(x for k in (-1, 0, 1) for x in rows[str(d0 + dt.timedelta(days=k))])
    shift = next((w[0] for w in v if w[0].date() == d0 and NW(w)
                  and len({x[0].hour for x in v if S(x) and 0 < (w[0] - x[0]).total_seconds() <= 4 * 3600}) >= 2), None)
    if not shift:
        continue
    used += 1
    hourly = collections.defaultdict(list)
    for t, vis, _, kt, wx in v:
        if any(c in wx for c in ("RA", "SN", "BR", "FG", "UP")):
            continue
        h = (t - shift).total_seconds() / 3600
        hourly[int(h // 1)].append((3 / (vis * 1.609344), kt or 0))
    for h, x in hourly.items():
        bins[h].append(max(a for a, _ in x))
        wind[h].append(st.mean(b for _, b in x) * 0.514444)
    before.append(max((x[3] * 0.514444 for x in v if S(x) and 0 < (shift - x[0]).total_seconds() < 43200), default=0))
print("dust days with a front:", used, "of", len(want), " strongest south wind before, p25 p50 p75:", [round(sorted(before)[int(q * used)], 1) for q in (.25, .5, .75)])
print("hour from shift, days, extinction per km p25 p50 p75 mean, wind m/s")
for h in range(-12, 8):
    b = sorted(bins[h])
    if len(b) > 4:
        print(h, len(b), [round(b[int(q * len(b))], 3) for q in (.25, .5, .75)], round(st.mean(b), 3), round(st.median(wind[h]), 1))
