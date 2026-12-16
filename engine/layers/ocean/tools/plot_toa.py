#!/usr/bin/env python3
"""Gallery chart for ocean-0006: OSOAA TOA reflectance in the solar principal plane vs the
engine-composition candidate (ocean-toa), and the OSOAA TOA spectrum off and in glint.

    plot_toa.py CANDIDATE.json OUT.png
"""

import json
import math
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402

REPO = Path(__file__).resolve().parents[3]
ref = json.loads((REPO / "bench/refs/public/ocean/osoaa_toa.json").read_text())
cand = json.loads(Path(sys.argv[1]).read_text())
ax = ref["axes"]
pw = {r["wl_nm"]: r for r in ref["per_wavelength"]}
toa = np.array(ref["I_toa"])
VZA = np.array(ax["vza_deg"])
i_s, i_c = ax["sza_deg"].index(30.0), ax["chl_mg_m3"].index(0.1)
r0, r180 = ax["raz_deg"].index(0.0), ax["raz_deg"].index(180.0)
x = np.concatenate([-VZA[::-1], VZA[1:]])  # negative: sun side (raz 180), positive: glint side

fig, axs = plt.subplots(1, 3, figsize=(13, 3.8), dpi=90)
colors = {440.0: "#3b6fd4", 550.0: "#3a9a5b", 680.0: "#c8453a"}
var = cand["variants"]["engine_ms_albedo_0.3"]
var06 = cand["variants"]["ms_albedo_0.06"]
for k, wind in enumerate([2.0, 7.0]):
    a = axs[k]
    i_w = ax["wind_m_s"].index(wind)
    for wl in (440.0, 550.0, 680.0):
        j = ax["wl_nm"].index(wl)
        jc = cand["axes"]["wl_nm"].index(wl)
        mu_s = math.cos(math.radians(30.0))
        t_o3 = np.exp(-pw[wl]["o3_no2_tau"] * (1 / mu_s + 1 / np.cos(np.radians(VZA))))
        ref_line = toa[j, i_s, i_w, i_c] * t_o3[:, None]
        c_line = np.array(var[jc][i_s][i_w][i_c])
        c06 = np.array(var06[jc][i_s][i_w][i_c])
        y_r = np.concatenate([ref_line[::-1, r180], ref_line[1:, r0]]) / mu_s
        y_c = np.concatenate([c_line[::-1, r180], c_line[1:, r0]]) / mu_s
        a.semilogy(x, y_r, "-", color=colors[wl], lw=2, label=f"OSOAA {wl:.0f} nm")
        y_6 = np.concatenate([c06[::-1, r180], c06[1:, r0]]) / mu_s
        a.semilogy(x, y_c, "--", color=colors[wl], lw=1.0, label=f"engine, ms albedo 0.3, {wl:.0f} nm")
        a.semilogy(x, y_6, ":", color=colors[wl], lw=1.6, label=f"engine, ms albedo 0.06, {wl:.0f} nm")
    a.set_title(f"principal plane, sun 30 deg, W {wind:.0f} m/s, chl 0.1")
    a.set_xlabel("view zenith (deg); + = glint side")
    a.set_ylabel("TOA reflectance")
    a.grid(alpha=0.3)
    if k == 0:
        a.legend(fontsize=6)
a = axs[2]
wls = np.array(ax["wl_nm"])
i_w = ax["wind_m_s"].index(7.0)
for (iv, ir, lab, ls) in [(ax["vza_deg"].index(30.0), r180, "off glint (vza 30, raz 180)", "-"),
                          (ax["vza_deg"].index(30.0), r0, "in glint (vza 30, raz 0)", "--")]:
    for chl, col in ((0.1, "#1f4e9c"), (1.0, "#2e8b57")):
        y = toa[:, i_s, i_w, ax["chl_mg_m3"].index(chl), iv, ir] / math.cos(math.radians(30.0))
        a.plot(wls, y, ls, color=col, label=f"{lab}, chl {chl:g}")
a.set_yscale("log")
a.set_title("OSOAA TOA spectrum (gas-free), sun 30, W 7")
a.set_xlabel("wavelength (nm)")
a.grid(alpha=0.3)
a.legend(fontsize=6)
fig.tight_layout()
fig.savefig(sys.argv[2])
print("wrote", sys.argv[2])
