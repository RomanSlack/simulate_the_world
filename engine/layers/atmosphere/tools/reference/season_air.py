#!/usr/bin/env python3
"""Clear-sky aerosol, water vapour and Angstrom exponent by month, from AERONET daily means.

season_air.py <aeronet_daily_l2.csv>

AERONET version 3 level 2.0 direct sun (default file: $STW_DATA/refs/valley-view/
aeronet_NEON_ONAQ_daily_l2.csv, NEON Onaqui, 40.18 N 112.45 W, 1,656 m). AOD at 550 nm is
AOD(500) carried by the 440-870 nm Angstrom exponent of the same day. AERONET only sees days
with the sun out, so this is the air of clear days. Prints days, AOD p10/p25/p50/p75/p90,
median Angstrom exponent and median precipitable water (cm) per calendar month.
"""
import csv, os, statistics as st, sys

path = sys.argv[1] if len(sys.argv) > 1 else os.path.join(
    os.environ.get("STW_DATA", "/data/stw"), "refs/valley-view/aeronet_NEON_ONAQ_daily_l2.csv")
lines = open(path, encoding="latin-1").read().splitlines()
start = next(i for i, l in enumerate(lines) if l.startswith("AERONET_Site,"))
rows = list(csv.DictReader(lines[start:]))


def q(v, p):
    v = sorted(v)
    x = p * (len(v) - 1)
    i = int(x)
    return v[i] + (x - i) * (v[min(i + 1, len(v) - 1)] - v[i])


months, half = {m: [] for m in range(1, 13)}, []
for r in rows:
    d, m, y = map(int, r["Date(dd:mm:yyyy)"].split(":"))
    a500, ang, pw = (float(r[k]) for k in ("AOD_500nm", "440-870_Angstrom_Exponent", "Precipitable_Water(cm)"))
    if a500 < 0 or ang < -5:
        continue
    row = (a500 * (550 / 500) ** -ang, ang, pw if pw >= 0 else None, y)
    months[m].append(row)
    if (m, d) >= (4, 16) and (m, d) <= (5, 15):
        half.append(row)

print("month  days yrs   p10   p25   p50   p75   p90  angstrom  water_cm(p25 p50 p75)")
for name, v in [*months.items(), ("16Apr-15May", half)]:
    if len(v) < 5:
        print(name, len(v), "too few")
        continue
    a, w = [x[0] for x in v], [x[2] for x in v if x[2] is not None]
    print(f"{name!s:>5} {len(v):5d} {len({x[3] for x in v}):3d} ", *(f"{q(a, p):.3f}" for p in (.1, .25, .5, .75, .9)),
          f"  {st.median(x[1] for x in v):.2f}     ", *(f"{q(w, p):.2f}" for p in (.25, .5, .75)))
