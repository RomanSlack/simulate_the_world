#!/usr/bin/env python3
"""Leaf optics of the stand shader (trees-conifer-0015 follow-up): PROSPECT-D via `prosail`
(pip install prosail numba) averaged over terrain's albedo bands. Prints (band, R, T)."""
import numpy as np, prosail
wl = np.arange(400, 2501)
bands = {"red": (620, 670), "green": (545, 565), "blue": (459, 479)}  # MODIS 1, 4, 3 (terrain's albedo channels)
cases = {
    # name: (N, Cab, Car, Cbrown, Cw, Cm, Ant)
    "needle (conifer)": (2.3, 45.0, 11.0, 0.0, 0.035, 0.025, 1.0),
    "broadleaf (oak/maple/aspen)": (1.6, 40.0, 9.0, 0.0, 0.012, 0.006, 1.0),
}
for k, p in cases.items():
    N, cab, car, cbr, cw, cm, ant = p
    _, r, t = prosail.run_prospect(N, cab, car, cbr, cw, cm, ant=ant, prospect_version="D")
    out = []
    for b, (a, z) in bands.items():
        m = (wl >= a) & (wl <= z)
        out.append((b, round(float(r[m].mean()), 4), round(float(t[m].mean()), 4)))
    print(k, out)
