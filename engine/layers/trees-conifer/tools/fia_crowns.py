"""trees-conifer (scout-crowns): size, crown and mortality statistics of Utah trees from FIA.
Prints per species, for the Wasatch counties: height, DBH over height, uncompacted crown ratio, crown width
over height by height class, the power fits of near.rs, the standing dead share and the species mix by elevation.
Crown width is not measured by FIA: it is the FVS Utah equation (USDAForestService/ForestVegetationSimulator,
vie/cwcalc.f; Crookston 2005 for conifers and aspen, Bechtold 2004 for the rest) at each tree's own size.
Data: $STW_DATA/raw/ecology/fia/UT_{TREE.zip,COND.csv,PLOT.csv} (FIADB). Usage: fia_crowns.py"""
import os
import numpy as np
import pandas as pd

D = os.environ.get("STW_DATA", "/data/stw") + "/raw/ecology/fia/"
SP = {202: "PSME", 15: "ABCO", 19: "ABLA", 93: "PIEN", 113: "PIFL", 746: "POTR5", 749: "POAN3", 748: "POFR2", 322: "ACGR3", 814: "QUGA", 313: "ACNE2"}
WASATCH = [3, 5, 11, 23, 29, 33, 35, 43, 45, 49, 51, 57]
ALL_UTAH = (748, 749, 313)  # too few in the Wasatch counties
t = pd.read_csv(D + "UT_TREE.zip", low_memory=False, usecols="PLT_CN CONDID COUNTYCD STATUSCD SPCD DIA HT HTCD ACTUALHT CR UNCRCD STANDING_DEAD_CD TPA_UNADJ".split())
t = t.merge(pd.read_csv(D + "UT_COND.csv", usecols=["PLT_CN", "CONDID", "BALIVE"], low_memory=False), on=["PLT_CN", "CONDID"], how="left")
t = t.merge(pd.read_csv(D + "UT_PLOT.csv", usecols=["CN", "PLOT", "INVYR", "LAT", "LON", "ELEV"], low_memory=False).rename(columns={"CN": "PLT_CN"}), on="PLT_CN", how="left")
t["h"], t["e"] = t.HT * 0.3048, t.ELEV * 0.3048
q = lambda v: " / ".join(f"{a:.3g}" for a in np.nanpercentile(v, [10, 50, 90]))


def width_ft(s, x):
    """Largest crown width (ft) from DBH (in), height (ft), crown ratio (%), basal area (ft2/ac), elevation (100 ft)."""
    d, h, cr, ba, el = x.DIA, x.HT, x.CR, x.BALIVE.fillna(80), x.ELEV / 100
    cl = h * cr / 100
    if s == 202: return 6.0227 * d**0.54361 * h**-0.20669 * cl**0.20395 * (ba + 1) ** -0.00644 * np.exp(-0.00378 * el.clip(1, 75))
    if s == 15: return 5.0312 * d**0.5368 * h**-0.18957 * cl**0.16199 * (ba + 1) ** 0.04385 * np.exp(-0.00651 * el.clip(2, 75))
    if s == 19: return 5.8827 * d**0.51479 * h**-0.21501 * cl**0.17916 * (ba + 1) ** 0.03277 * np.exp(-0.00828 * el.clip(10, 85))
    if s == 93: return 6.7575 * d**0.55048 * h**-0.25204 * cl**0.19002 * np.exp(-0.00313 * el.clip(1, 85))
    if s == 746: return 4.7961 * d**0.64167 * h**-0.18695 * cl**0.18581
    hi = ((x.ELEV - 5449) / 100 + (x.LAT - 42.16) * 4 + (-116.39 - x.LON) * 1.25).clip(-26, -2)
    big, f = d.clip(lower=5), (d / 5).clip(upper=1)
    if s == 113: return (4.0181 + 0.8528 * big) * f
    if s in (748, 749): return (4.1687 + 1.5355 * big + 0.1275 * hi) * f
    if s in (322, 313): return (5.9765 + 0.8648 * big + 0.0675 * cr) * f
    if s == 814: return (0.3309 + 0.8918 * big + 0.0510 * cr) * f


last = t.INVYR == t.groupby(["COUNTYCD", "PLOT"]).INVYR.transform("max")
for s, n in SP.items():
    here = (t.SPCD == s) & (t.COUNTYCD.isin(WASATCH) | (s in ALL_UTAH))
    x = t[here & (t.STATUSCD == 1) & (t.HTCD == 1) & t.h.notna() & (t.CR > 0) & (t.DIA > 0)]
    w = width_ft(s, x) * 0.3048
    print(f"{n} n={len(x)}  h m {q(x.h)}  dbh/h {q(x.DIA * 0.0254 / x.h)}  crown ratio % {q(x.UNCRCD)}")
    k = x.h > 2.5
    b, a = np.polyfit(np.log(x.h[k]), np.log(w[k] / 2), 1)
    res = np.exp(np.percentile(np.log(w[k] / 2) - a - b * np.log(x.h[k]), [10, 90]))
    print(f"   radius m = {np.exp(a):.3f} h^{b:.2f}, residual 10 / 90% x{res[0]:.2f} / x{res[1]:.2f}")
    for lo, hi in ((2, 5), (5, 8), (8, 12), (12, 16), (16, 20), (20, 25), (25, 35)):
        m = (x.h >= lo) & (x.h < hi)
        if m.sum() >= 15:
            print(f"   {lo:2}-{hi:2} m n={m.sum():5}  width/h {q(w[m] / x.h[m])}")
    y = t[here & last & (t.INVYR >= 2009) & (t.DIA >= 5)]
    dead = y[(y.STATUSCD == 2) & (y.STANDING_DEAD_CD == 1)]
    live = y[y.STATUSCD == 1]
    if len(dead):
        print(f"   over 12.7 cm: standing dead {dead.TPA_UNADJ.sum() / (dead.TPA_UNADJ.sum() + live.TPA_UNADJ.sum()):.2f} of stems, top broken off {(dead.ACTUALHT < 0.95 * dead.HT).mean():.2f} of the dead, {(live.ACTUALHT < 0.95 * live.HT).mean():.3f} of the live")
m = last & (t.INVYR >= 2009) & (t.STATUSCD == 1) & (t.DIA >= 5) & t.COUNTYCD.isin([11, 29, 35, 43, 49, 51, 57]) & (t.LON < -111.2)
y = t[m].assign(sp=t.SPCD.map(SP).fillna("other"), z=t.e // 200 * 200)
mix = y.pivot_table(index="z", columns="sp", values="TPA_UNADJ", aggfunc="sum").fillna(0)
print(mix.div(mix.sum(axis=1), axis=0).assign(plots=y.groupby("z").PLT_CN.nunique()).round(2).to_string())
