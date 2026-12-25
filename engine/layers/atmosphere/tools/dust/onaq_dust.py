#!/usr/bin/env python3
"""Dust days at AERONET NEON_ONAQ (40.18 N 112.45 W, between the Sevier and Great Salt Lake
desert playas and the Salt Lake valley): optical depth, and the inverted albedo, asymmetry and
phase function of the dustiest days (ADR 0302). Same files as tools/valley/onaq_phase.py.

A dust day: Angstrom exponent 440-870 nm below 0.5 (coarse aerosol; smoke is above 1.3).
Usage: onaq_dust.py
"""
import collections, csv, json, math, statistics as st
from pathlib import Path

D = Path("/data/stw/refs/valley-view")


def rows(path):
    r = list(csv.reader(open(path)))
    i = next(k for k, x in enumerate(r) if len(x) > 1 and x[1].startswith("Date("))
    return r[i], r[i + 1:]


def num(x):
    v = float(x)
    return v if v > -900 else None


def main():
    h, data = rows(D / "aeronet_NEON_ONAQ_daily_l2.csv")
    i500, ia = h.index("AOD_500nm"), h.index("440-870_Angstrom_Exponent")
    day = {}
    for x in data:
        a, al = num(x[i500]), num(x[ia])
        if a and al is not None:
            day[x[1]] = (a * 1.1 ** -al, al)
    n = len(day)
    dust = {d: v for d, v in day.items() if v[1] < 0.5 and v[0] > 0.1}
    out = {"days": n, "dust_days_alpha<0.5_aod>0.1": len(dust)}
    out["by_month"] = dict(sorted(collections.Counter(int(d.split(":")[1]) for d in dust).items()))
    out["days_measured_by_month"] = dict(sorted(collections.Counter(int(d.split(":")[1]) for d in day).items()))
    out["largest"] = sorted(((round(v[0], 3), round(v[1], 2), d) for d, v in dust.items()), reverse=True)[:12]
    out["aod550_median"] = st.median(v[0] for v in dust.values()) if dust else None

    def field(name, pick):
        h, data = rows(D / name)
        k = [i for i, c in enumerate(h) if pick(c)]
        return [h[i] for i in k], {x[1]: [num(x[i]) for i in k] for x in data}

    hs, ssa = field("aeronet_ONAQ_inv_SSA_l15.csv", lambda c: c.startswith("Single"))
    ha, asy = field("aeronet_ONAQ_inv_ASY_l15.csv", lambda c: "-Total" in c or "-Coarse" in c)
    hz, siz = field("aeronet_ONAQ_inv_SIZ_l15.csv", lambda c: c[:1].isdigit())
    for lo in (0.1, 0.2):
        ds = [d for d, v in dust.items() if v[0] >= lo and d in ssa]
        if not ds:
            continue
        med = lambda t, k: round(st.median(t[d][k] for d in ds if t[d][k] is not None), 3)
        out[f"inversions_aod>={lo}"] = {
            "days": len(ds), "ssa_440_675_870_1020": [med(ssa, k) for k in range(4)],
            "asymmetry": {c.split("Factor-")[1]: med(asy, i) for i, c in enumerate(ha)},
            "dV/dlnr": {hz[i]: med(siz, i) for i in range(len(hz))}}
        hp, pfn = field("aeronet_ONAQ_inv_PFN_l15.csv", lambda c: c.endswith("nm]-Total") and c[:1].isdigit())
        for wl in ("440", "675"):
            idx = [(float(c.split("[")[0]), i) for i, c in enumerate(hp) if f"[{wl}nm]" in c]
            pts = sorted((t, med(pfn, i)) for t, i in idx)
            s = sum((b[0] - a[0]) * math.pi / 180 * 0.5 * (a[1] * math.sin(math.radians(a[0])) + b[1] * math.sin(math.radians(b[0])))
                    for a, b in zip(pts, pts[1:])) / 2
            want = (0, 3, 6, 10, 20, 30, 45, 60, 90, 120, 150, 180)
            out[f"inversions_aod>={lo}"][f"P11_{wl}"] = {round(min(pts, key=lambda p: abs(p[0] - w))[0], 1): round(min(pts, key=lambda p: abs(p[0] - w))[1] / s, 3) for w in want}
    print(json.dumps(out, indent=None).replace('], "', '],\n "').replace('}, "', '},\n "'))


main()
