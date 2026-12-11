"""Gallery chart for water-lakes-0004: salinity timeline with the used Landsat scenes, and
per-scene reference Rrs by month against the gsl_open IOP set (prior and calibrated)."""

import csv
import os
import sys
from datetime import date

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import colour_err as C  # noqa: E402
import lake_iops as L  # noqa: E402

out = sys.argv[1]
ref = C.reference()
sal = list(csv.DictReader(open(os.path.join(C.PUB, "gsl_south_arm_salinity.csv"))))
fig, ax = plt.subplots(1, 2, figsize=(11, 4.2), dpi=100)

d = [date.fromisoformat(r["date"]) for r in sal]
s = [float(r["salinity_wt_pct"]) for r in sal]
ax[0].axhspan(13, 17, color="#cfe8d8", label="natural range 13-17%")
ax[0].plot(d, s, ".", color="#555", ms=4, label="USGS surface salinity, Gilbert Bay")
for e in ref["per_scene"]:
    ax[0].axvline(date.fromisoformat(e["date"]), color="#2a7ab0", lw=0.4, alpha=0.5)
ax[0].plot([], [], color="#2a7ab0", lw=1, label=f"Landsat scenes used ({len(ref['per_scene'])})")
ax[0].set_ylabel("salinity, % by weight")
ax[0].set_title("South arm salinity and reference scenes")
ax[0].legend(fontsize=7, loc="upper left")

cols = {"B2": "#3060c0", "B3": "#30a050", "B4": "#c04040"}
sets = L.load_sets()
p = L.params(sets["gsl_open"])
prior = dict(p, a_g440=0.065 * p["chl"] ** 0.63 * np.exp(-0.018 * 40.0), c_min=0.0, bbp_chl555=0.0)
mb, pb = L.band_rrs(p), L.band_rrs(prior)
for b, c in cols.items():
    mo = [e["month"] + (list(cols).index(b) - 1) * 0.12 for e in ref["per_scene"]]
    ax[1].plot(mo, [e[f"rrs_{b}"] for e in ref["per_scene"]], "o", color=c, ms=3, alpha=0.6, label=f"Landsat {b}")
    ax[1].plot([5.6, 6.4], [mb[b]] * 2, "-", color=c, lw=2.5)
    ax[1].plot([5.6, 6.4], [pb[b]] * 2, ":", color=c, lw=1.5)
ax[1].plot([], [], "k-", lw=2.5, label="gsl_open set, June (calibrated)")
ax[1].plot([], [], "k:", lw=1.5, label="Case-1 prior, June")
ax[1].set_xticks(range(1, 13))
ax[1].set_xlabel("month")
ax[1].set_ylabel("Rrs (1/sr)")
ax[1].set_title("Reference Rrs per scene vs IOP set")
ax[1].legend(fontsize=7, ncol=2)
fig.tight_layout()
fig.savefig(out)
print(out)
