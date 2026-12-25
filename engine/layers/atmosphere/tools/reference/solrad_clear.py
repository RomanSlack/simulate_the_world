#!/usr/bin/env python3
"""Measured clear-day sun and sky by sun height, Salt Lake City (hour-1300). Evaluation only.

    python3 -I solrad_clear.py get DIR 2015:2027 06-25 42   # 42 days from 25 June of each year
    python3 -I solrad_clear.py table DIR [EL,EL,..]

NOAA GML SOLRAD station slc, 40.772 N 111.955 W, 1,288 m: 1-minute direct normal, global and
diffuse, W/m2, 280 to 3000 nm (README_SOLRAD.txt there; before 2015 the data are 3-minute and
fail the clear test below). `get` keeps year doy hh mm(UTC) zenith G q DNI q DHI q of the
minutes with the sun above -6 deg, one file per UTC day, and skips days already on disk.

Clear minute: 31 minutes around it (15 below 20.5 deg) without a gap, all flags 0, beam within
1% (or 3 W/m2) and sky within 2% (or 1.5 W/m2) of a parabola in time, and above 20.5 deg
closure G = DNI sin(el) + DHI within 5%. One value per half day: the median of its clear
minutes within 0.75 deg, if at least half are clear. Scaled to 1 AU. Elevation is geometric.
"""
import datetime
import glob
import os
import sys
import urllib.request

import numpy as np
from numpy.lib.stride_tricks import sliding_window_view

LAT, LON = 40.7722, -111.95495
URL = "https://gml.noaa.gov/aftp/data/radiation/solrad/slc"


def get(out, years, start, n):
    os.makedirs(out, exist_ok=True)
    a, b = map(int, years.split(":"))
    mo, da = map(int, start.split("-"))
    for d in (datetime.date(y, mo, da) + datetime.timedelta(i) for y in range(a, b) for i in range(int(n))):
        name = f"slc{d:%y}{d.timetuple().tm_yday:03d}.dat"
        dst = os.path.join(out, name)
        if os.path.exists(dst):
            continue
        try:
            text = urllib.request.urlopen(f"{URL}/{d.year}/{name}", timeout=40).read().decode()
        except OSError as e:
            print(name, e)
            continue
        rows = [c for c in (l.split() for l in text.splitlines()[2:]) if float(c[7]) < 96]
        with open(dst + ".part", "w") as f:
            f.write("\n".join(" ".join(c[:2] + c[4:6] + c[7:14]) for c in rows))
        os.rename(dst + ".part", dst)


def sun(t):
    """Geometric elevation, hour angle (deg), distance (AU); low-precision almanac formula."""
    d = t / 86400 + 2440587.5 - 2451545.0
    g = np.radians((357.529 + 0.98560028 * d) % 360)
    lam = np.radians(280.459 + 0.98564736 * d + 1.915 * np.sin(g) + 0.02 * np.sin(2 * g))
    e = np.radians(23.439 - 3.6e-7 * d)
    ra, dec = np.arctan2(np.cos(e) * np.sin(lam), np.cos(lam)), np.arcsin(np.sin(e) * np.sin(lam))
    ha = np.radians((18.697374558 + 24.06570982441908 * d) % 24 * 15 + LON) - ra
    ha = (ha + np.pi) % (2 * np.pi) - np.pi
    la = np.radians(LAT)
    s = np.sin(la) * np.sin(dec) + np.cos(la) * np.cos(dec) * np.cos(ha)
    return np.degrees(np.arcsin(s)), np.degrees(ha), 1.00014 - 0.01671 * np.cos(g) - 0.00014 * np.cos(2 * g)


def smooth(t, b, f, ok, w):
    """Minutes whose window of 2 w + 1 minutes is whole and follows a parabola."""
    x = np.arange(-w, w + 1.0) / w
    a = np.stack([np.ones_like(x), x, x * x], 1)
    p = a @ np.linalg.pinv(a)

    def off(v):
        s = sliding_window_view(v, 2 * w + 1)
        return np.abs(s - s @ p.T).max(1), s.mean(1)

    (rb, mb), (rf, mf) = off(b), off(f)
    c = sliding_window_view(ok, 2 * w + 1).all(1) & (t[2 * w:] - t[:-2 * w] == 2 * w * 60)
    out = np.zeros(len(t), bool)
    out[w:-w] = c & (rb < np.maximum(0.01 * mb, 3)) & (rf < np.maximum(0.02 * mf, 1.5))
    return out


def table(src, els):
    ts, ds = [], []
    for name in glob.glob(os.path.join(src, "slc*.dat")):
        a = np.loadtxt(name, ndmin=2)
        if a.size:
            t0 = datetime.datetime(int(a[0, 0]), 1, 1, tzinfo=datetime.timezone.utc).timestamp()
            ts.append(t0 + (a[:, 1] - 1) * 86400 + a[:, 2] * 3600 + a[:, 3] * 60 - 30)
            ds.append(a[:, 5:11])
    t, d = np.concatenate(ts), np.concatenate(ds)
    o = np.argsort(t)
    t, (g, qg, b, qb, f, qf) = t[o], d[o].T
    el, ha, r = sun(t)
    ok = (qg == 0) & (qb == 0) & (qf == 0) & (b > 50) & (f > 5)
    with np.errstate(all="ignore"):
        closes = np.abs((b * np.sin(np.radians(el)) + f) / g - 1) < 0.05
    clear = np.where(el < 20.5, smooth(t, b, f, ok, 7), smooth(t, b, f, ok, 15) & closes)
    half = 2 * np.floor((t - 7 * 3600) / 86400) + (ha >= 0)
    print("el half-days | DNI p25 p50 p75 | DHI p25 p50 p75 | DHI / (DNI sin el) p25 p50 p75 | cleanest quarter: DNI DHI")
    for e in els:
        s = np.abs(el - e) < 0.75
        v = []
        for h in np.unique(half[s]):
            k = s & (half == h)
            c = k & clear
            if c.sum() >= max(3, 0.5 * k.sum()):
                v.append((np.median((b * r * r)[c]), np.median((f * r * r)[c]), np.median(el[c])))
        if len(v) < 5:
            print(e, len(v))
            continue
        v = np.array(v)
        q = v[:, 1] / v[:, 0] / np.sin(np.radians(v[:, 2]))
        best = q <= np.quantile(q, 0.25)
        cols = [np.percentile(x, [25, 50, 75]).round(3) for x in (v[:, 0], v[:, 1], q)]
        print(e, len(v), *cols, np.median(v[best, 0]).round(1), np.median(v[best, 1]).round(1))


if __name__ == "__main__":
    if sys.argv[1] == "get":
        get(*sys.argv[2:6])
    else:
        table(sys.argv[2], [float(x) for x in sys.argv[3].split(",")] if len(sys.argv) > 3 else [5, 10, 15, 20, 30, 45, 60, 69.9])
