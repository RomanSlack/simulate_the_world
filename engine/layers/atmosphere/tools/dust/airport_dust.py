#!/usr/bin/env python3
"""Dust days at Salt Lake City airport from its own weather reports (ADR 0302).

Usage: airport_dust.py slc.csv      (the file: see URL below; local time, 21 MB)
A dust report has DU, BLDU, DRDU, DS, SS, SA or PO in the present-weather group (not in the
vicinity, VC, and not the TSSN of a snow thunderstorm). A dust day has one or more dust reports with visibility at or below
VIS_KM (6 statute miles = 10 km, the threshold the published climatologies use).
"""
import collections, csv, datetime as dt, json, re, statistics as st, sys

URL = ("https://mesonet.agron.iastate.edu/cgi-bin/request/asos.py?station=SLC&data=vsby&data=wxcodes"
       "&data=sknt&data=drct&data=gust&year1=1973&month1=1&day1=1&year2=2026&month2=1&day2=1"
       "&tz=America%2FDenver&format=onlycomma&latlon=no&missing=empty&trace=empty&report_type=3&report_type=4")
DUST = re.compile(r"(^| )[-+]?(TS)?(BLDU|DRDU|DU|BLSA|SA|DS|SS|PO)( |$)")
WET = re.compile(r"(RA|SN|DZ|FG|BR|FU|GR|GS|PL|UP)")
MI = 1.609344
VIS_KM = 10.0
FIRST = 1997  # present-weather codes for dust are absent before the automated station


def q(v, p):
    v = sorted(v)
    return round(v[min(int(p * len(v)), len(v) - 1)], 2) if v else None


def main():
    days, all_days = collections.defaultdict(list), collections.defaultdict(set)
    rows = []
    for r in csv.DictReader(open(sys.argv[1])):
        t = dt.datetime.strptime(r["valid"], "%Y-%m-%d %H:%M")
        if t.year < FIRST or t.year > 2025:
            continue
        all_days[t.year].add(t.date())
        f = lambda k: float(r[k]) if r[k] else None
        rows.append((t, f("vsby"), r["wxcodes"], f("sknt"), f("drct"), f("gust")))
        w = r["wxcodes"]
        if DUST.search(w) and f("vsby") is not None and f("vsby") * MI <= VIS_KM + 0.1:
            days[t.date()].append((t, f("vsby") * MI, f("sknt"), f("drct"), f("gust"), bool(WET.search(w))))
    years = [y for y in all_days if len(all_days[y]) > 330]
    n = len([d for d in days if d.year in years])
    month = collections.Counter(d.month for d in days)
    hour = collections.Counter(t[0].hour for v in days.values() for t in v)
    dry = {d: v for d, v in days.items() if not any(x[5] for x in v)}
    vmin = [min(x[1] for x in v) for v in days.values()]
    span = [(v[-1][0] - v[0][0]).total_seconds() / 3600 for v in days.values()]
    peak = [max(v, key=lambda x: -(x[1])) for v in days.values()]
    decades = {f"{a}s": round(sum(1 for d in days if d.year // 10 * 10 == a) / max(1, sum(1 for y in years if y // 10 * 10 == a)), 2)
               for a in range(1990, 2030, 10)}
    # wind of the hour of least visibility, and 3 h after the last dust report
    sect = collections.Counter(int(((p[3] + 22.5) % 360) // 45) for p in peak if p[3] is not None and p[2])
    ordinary = [r[1] * MI for r in rows if r[1] is not None and r[0].month in (3, 4, 5) and 12 <= r[0].hour <= 18 and not r[2]]
    print(json.dumps({
        "years": len(years), "dust_days": n, "per_year": round(n / len(years), 2), "per_year_by_decade": decades,
        "days_without_rain_in_the_dust_reports": len(dry),
        "by_month": {m: month[m] for m in range(1, 13)},
        "reports_by_hour": {h: hour[h] for h in range(24)},
        "min_visibility_km": {p: q(vmin, p / 100) for p in (5, 25, 50, 75)},
        "hours_first_to_last_report": {p: q(span, p / 100) for p in (25, 50, 75, 90)},
        "wind_at_worst_m_s": {p: q([p_[2] * 0.514444 for p_ in peak if p_[2] is not None], p / 100) for p in (10, 25, 50, 75, 90)},
        "gust_at_worst_m_s": {p: q([p_[4] * 0.514444 for p_ in peak if p_[4]], p / 100) for p in (25, 50, 75)},
        "wind_from_N_NE_E_SE_S_SW_W_NW": [sect[k] for k in range(8)],
        "share_vis_below_5km": round(sum(v <= 5 for v in vmin) / len(vmin), 3),
        "share_vis_below_1_6km": round(sum(v <= 1.7 for v in vmin) / len(vmin), 3),
        "all_reports_visibility_cap_km": max(r[1] for r in rows if r[1] is not None) * MI,
        "ordinary_spring_afternoon_km": {p: q(ordinary, p / 100) for p in (5, 25, 50)},
    }, indent=1))
    # how often a strong wind raises dust (spring, dry): the rule's threshold
    tot, dus = collections.Counter(), collections.Counter()
    best = {}
    for t, v, w, s, d, g in rows:
        if s is not None and d is not None and not WET.search(w) and 135 <= d <= 235:
            k = t.date()
            best[k] = max(best.get(k, 0), s * 0.514444)
    for k, s in best.items():
        for name, ms in (("Mar-Aug", range(3, 9)), ("Sep-Feb", (9, 10, 11, 12, 1, 2)), ("year", range(1, 13))):
            if k.month in ms:
                b = (name, min(int(s // 2) * 2, 18))
                tot[b] += 1
                dus[b] += k in days
    print("season, max south wind bin m/s: dust days / days")
    for b in sorted(tot):
        if b[1] >= 8:
            print(b, dus[b], tot[b], round(dus[b] / tot[b], 3))
    print("wind from S (120-240) or NW (240-360) at the worst report, and median visibility:")
    for name, lo, hi in (("S", 120, 240), ("NW", 240, 361)):
        v = [p[1] for p in peak if p[3] is not None and p[2] and lo <= p[3] < hi]
        print(name, len(v), round(st.median(v), 1), "km")
    dates = sorted(str(d) for d in days)
    open("/tmp/air-dust-days.txt", "w").write("\n".join(dates))
    out = sorted(days.items(), key=lambda kv: min(x[1] for x in kv[1]))
    print("worst since 2000:", [(str(d), round(min(x[1] for x in v), 1)) for d, v in out if d.year >= 2000][:12])


main()
