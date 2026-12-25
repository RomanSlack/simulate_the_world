"""Down wood, litter and seedlings by forest type from Utah's Forest Inventory plots.

    python fia_loads.py DIR     # DIR holds UT_*.csv from the FIA DataMart (CSV per state)

Prints the numbers behind src/stand.rs. Wasatch = the ten counties from Box Elder to Juab.
Every condition counts once (its newest evaluation); statewide where Wasatch has under 12.
"""
import sys
import numpy as np
import pandas as pd

d = sys.argv[1]
rd = lambda n, c: pd.read_csv(f"{d}/UT_{n}.csv", usecols=c, low_memory=False)
WASATCH = {3, 5, 11, 23, 29, 33, 35, 43, 49, 51, 57}
TYPES = {"spruce-fir": [265, 266, 268], "Douglas-fir": [201], "white fir": [261], "lodgepole": [281],
         "aspen": [901], "cottonwood": [703, 706, 704, 709], "Gambel oak": [971], "bigtooth maple": [975],
         "pinyon-juniper": [182, 184, 185], "mountain mahogany": [974]}
M3HA = 0.0283168 / 0.404686  # cubic feet per acre to m3 per hectare
PHA = 1 / 0.404686
IN = 0.0254

dwm = rd("COND_DWM_CALC", ["CND_CN", "EVALID", "MEASYEAR", "CONDPROP_CWD", "CWD_VOLCF_COND",
                           "FWD_SM_VOLCF_COND", "FWD_MD_VOLCF_COND", "FWD_LG_VOLCF_COND", "DUFF_DEPTH", "LITTER_DEPTH"])
dwm = dwm.sort_values("EVALID").drop_duplicates("CND_CN", keep="last")
cond = rd("COND", ["CN", "PLT_CN", "CONDID", "COUNTYCD", "FORTYPCD", "COND_STATUS_CD", "BALIVE", "CONDPROP_UNADJ"])
m = dwm.merge(cond, left_on="CND_CN", right_on="CN")
m = m[m.COND_STATUS_CD == 1]
m["w"] = m.COUNTYCD.isin(WASATCH)

cwd = rd("DWM_COARSE_WOODY_DEBRIS", ["PLT_CN", "CONDID", "SPCD", "DECAYCD", "TRANSDIA", "LARGEDIA", "LENGTH", "LENGTH_CD", "LARGE_END_DIA_CLASS", "VOLCF_AC_COND"])
cwd = cwd[(cwd.LENGTH_CD != 2) & (cwd.VOLCF_AC_COND > 0)]
cwd = cwd.merge(cond[["CN", "PLT_CN", "CONDID", "COUNTYCD", "FORTYPCD"]], on=["PLT_CN", "CONDID"])
# Line intersect: a crossing of diameter d (in) over transect length L (ft) stands for
# 43560 pi^2 d^2 / (8 144 L) cubic feet and 43560 pi / (2 L) feet of log per acre. The published
# volume therefore gives the length of log without needing L.
cwd["m_ha"] = cwd.VOLCF_AC_COND * 576 / (np.pi * cwd.TRANSDIA**2) * .3048 * PHA
cwd["cls"] = cwd.LARGE_END_DIA_CLASS.fillna(pd.cut(cwd.LARGEDIA, [0, 5, 9, 15, 21, 40, 999], right=False, labels=False) + 1)
cwd["cls"] = cwd.cls.clip(upper=5)
# Measured lengths (670 logs, 2002 to 2006). Crossing probability grows with length, so a log
# counts as 1/length when asking how many logs there are.
ln = cwd[cwd.LENGTH.notna()].copy()
ln["m"] = ln.LENGTH * .3048
print("measured log lengths by large-end class (m): number-weighted mean, p25/50/75")


seed = rd("SEEDLING", ["PLT_CN", "CONDID", "SPCD", "TPA_UNADJ", "INVYR"])
seed = seed[seed.INVYR >= 2000]
ann = rd("PLOT", ["CN", "INVYR"])
cond_a = cond.merge(ann, left_on="PLT_CN", right_on="CN", suffixes=("", "_p"))
cond_a = cond_a[(cond_a.INVYR >= 2000) & (cond_a.COND_STATUS_CD == 1)]


def wq(x, w, q):
    o = np.argsort(x.values)
    c = np.cumsum(w.values[o])
    return [float(x.values[o][np.searchsorted(c, k * c[-1])]) for k in q]


mean_len = {}
for k, g in ln.groupby("cls"):
    mean_len[k] = len(g) / (1 / g.m).sum()
    print(f"  class {k:.0f}: {mean_len[k]:.1f}   {[round(x, 1) for x in wq(g.m, 1 / g.m, [.25, .5, .75])]}   n {len(g)}")

for name, codes in TYPES.items():
    a = m[m.FORTYPCD.isin(codes)]
    n_w = int(a.w.sum())
    if n_w >= 12:
        a = a[a.w]
    f = lambda c, k=1.0: (a[c].dropna() * k)
    print(f"\n## {name}: {len(a)} conditions ({'Wasatch' if n_w >= 12 else 'statewide'}; Wasatch has {n_w})")
    print(f"  live basal area m2/ha      mean {f('BALIVE', .2296).mean():.1f}")
    v = f("CWD_VOLCF_COND", M3HA)
    print(f"  coarse wood m3/ha          mean {v.mean():.1f}  p10/50/90 {np.percentile(v, [10, 50, 90]).round(1)}  share with none {(v == 0).mean():.2f}")
    for c, l in [("FWD_SM_VOLCF_COND", "twigs <6 mm"), ("FWD_MD_VOLCF_COND", "6 to 25 mm"), ("FWD_LG_VOLCF_COND", "25 to 76 mm")]:
        print(f"  {l:<14} m3/ha        mean {f(c, M3HA).mean():.2f}")
    for c in ["LITTER_DEPTH", "DUFF_DEPTH"]:
        v = f(c, IN * 100)
        print(f"  {c.lower():<14} cm           mean {v.mean():.1f}  p10/50/90 {np.percentile(v, [10, 50, 90]).round(1)}")
    t = cwd[cwd.FORTYPCD.isin(codes)]
    if n_w >= 12:
        t = t[t.COUNTYCD.isin(WASATCH)]
    t = t[t.CN.isin(a.CND_CN)]
    if len(t):
        per = t.groupby("cls").m_ha.sum() / len(a)
        num = {int(k): round(x / mean_len[k]) for k, x in per.items()}
        print(f"  log length m/ha            {per.sum():.0f}   by large-end class {per.round(0).astype(int).to_dict()}   ({len(t)} logs)")
        print(f"  logs /ha                   {sum(num.values())}   by large-end class {num}")
        s = t.groupby("DECAYCD").m_ha.sum()
        print(f"  length by decay class 1-5  {(s / s.sum()).round(3).to_dict()}")
        print(f"  diameter at crossing cm    p10/25/50/75/90 {[round(x * 2.54, 1) for x in wq(t.TRANSDIA, t.m_ha, [.1, .25, .5, .75, .9])]}")
    ca = cond_a[cond_a.FORTYPCD.isin(codes)]
    if n_w >= 12:
        ca = ca[ca.COUNTYCD.isin(WASATCH)]
    sd = seed.merge(ca[["PLT_CN", "CONDID"]], on=["PLT_CN", "CONDID"])
    print(f"  seedlings /ha              mean {sd.TPA_UNADJ.sum() * PHA / max(ca.CONDPROP_UNADJ.sum(), 1):.0f}  top species {(sd.groupby('SPCD').TPA_UNADJ.sum() / max(sd.TPA_UNADJ.sum(), 1)).sort_values(ascending=False).head(3).round(2).to_dict()}  ({len(ca)} conditions)")

# Ground surface (P3 vegetation subplots, statewide: too few for the Wasatch alone), understory
# cover below 0.6 m (P2 vegetation structure), standing dead trees (UT_TREE.csv optional).
gc = rd("VEG_SUBPLOT", ["PLT_CN", "SUBP", "VEG_SUBP_STATUS_CD", "CRYPTO_CRUST_COVER_PCT", "LICHEN_COVER_PCT", "LITTER_DUFF_COVER_PCT",
                        "MINERAL_SOIL_COVER_PCT", "MOSS_COVER_PCT", "ROCK_COVER_PCT", "WOOD_COVER_PCT"])
gc = gc.merge(cond[(cond.CONDID == 1) & (cond.COND_STATUS_CD == 1)][["PLT_CN", "FORTYPCD"]], on="PLT_CN")
p2 = rd("P2VEG_SUBP_STRUCTURE", ["PLT_CN", "CONDID", "SUBP", "GROWTH_HABIT_CD", "LAYER", "COVER_PCT"])
p2 = p2[p2.LAYER == 1].merge(cond_a[["PLT_CN", "CONDID", "FORTYPCD", "COUNTYCD"]], on=["PLT_CN", "CONDID"])
try:
    tr = rd("TREE", ["PLT_CN", "CONDID", "STATUSCD", "DIA", "TPA_UNADJ", "STANDING_DEAD_CD", "INVYR"])
    tr = tr[(tr.INVYR >= 2000) & (tr.DIA >= 5)]
except FileNotFoundError:
    tr = None
print("\n\n# ground surface %, understory cover % below 0.6 m, standing dead trees over 12.7 cm")
for name, codes in TYPES.items():
    g = gc[gc.FORTYPCD.isin(codes)]
    cols = [c for c in gc.columns if c.endswith("COVER_PCT")]
    tot = g[cols].sum(axis=1)  # the rows do not add up to 100: give shares of what was recorded
    g = g[cols][tot > 0].div(tot[tot > 0], axis=0) * 100
    line = "  ".join(f"{c.split('_COVER')[0].lower()} {g[c].mean():.1f}" for c in cols)
    h = p2[p2.FORTYPCD.isin(codes) & p2.COUNTYCD.isin(WASATCH)]
    cov = h.groupby("GROWTH_HABIT_CD").COVER_PCT.mean().round(1).to_dict()
    out = f"{name:<18} [{line}] n {len(g)}   understory {cov} n {h.groupby(['PLT_CN', 'SUBP']).ngroups}"
    if tr is not None:
        ca = cond_a[cond_a.FORTYPCD.isin(codes) & cond_a.COUNTYCD.isin(WASATCH)]
        t = tr.merge(ca[["PLT_CN", "CONDID"]], on=["PLT_CN", "CONDID"])
        n = lambda q: (t[q].TPA_UNADJ.sum() * PHA / max(ca.CONDPROP_UNADJ.sum(), 1))
        out += f"   live /ha {n(t.STATUSCD == 1):.0f}  snags /ha {n((t.STATUSCD == 2) & (t.STANDING_DEAD_CD == 1)):.0f}"
    print(out)
