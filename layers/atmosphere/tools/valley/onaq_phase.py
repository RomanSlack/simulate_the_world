#!/usr/bin/env python3
"""Measured aerosol phase function for clean summer days at AERONET NEON_ONAQ (atmosphere-0014).

    python3 -I onaq_phase.py OUT.json [AOD550_MAX]      # default 0.06

Inputs ($STW_DATA/refs/valley-view/): AERONET V3 almucantar inversions, level 1.5, daily
means (`aeronet_ONAQ_inv_PFN_l15.csv`, total phase function at 440/675/870/1020 nm on 83
angles) and level 2.0 daily AOD (`aeronet_NEON_ONAQ_daily_l2.csv`). Days kept: June to
August with AOD at 550 nm (from 500 nm and the 440-870 Angstrom exponent) at most
AOD550_MAX, the clean state ADR 0021 uses (OPAC's own phase is the alternative). Median
per angle, then ln P interpolated in ln wavelength to the engine channels 630/550/445 nm
(445 by extrapolating 440-675 by 1.5%). Output normalised to 1 over the sphere (1/sr),
with the OPAC table's ratio for comparison. AERONET's inversion is weakest at low AOD
(Dubovik et al. 2000: phase function still within about 10 to 20% at AOD440 near 0.1):
an evaluation input, not yet a preset.
"""
import csv
import json
import sys
from pathlib import Path

import numpy as np

D = Path("/data/stw/refs/valley-view")
CH = [630.0, 550.0, 445.0]


def rows(path):
    r = list(csv.reader(open(path)))
    i = next(k for k, x in enumerate(r) if len(x) > 1 and x[1].startswith("Date("))
    return r[i], r[i + 1:]


def main():
    out = Path(sys.argv[1])
    amax = float(sys.argv[2]) if len(sys.argv) > 2 else 0.06
    h, data = rows(D / "aeronet_NEON_ONAQ_daily_l2.csv")
    i500, iang = h.index("AOD_500nm"), h.index("440-870_Angstrom_Exponent")
    aod = {}
    for x in data:
        a, al = float(x[i500]), float(x[iang])
        if a > 0 and al > -50:
            aod[x[1]] = a * (550 / 500) ** -al
    h, data = rows(D / "aeronet_ONAQ_inv_PFN_l15.csv")
    cols = {wl: [(float(c.split("[")[0]), k) for k, c in enumerate(h) if c.endswith(f"[{wl}nm]-Total") and c[0].isdigit()] for wl in (440, 675)}
    th = np.array(sorted(t for t, _ in cols[440]))
    keep = {440: [], 675: []}
    days = []
    for x in data:
        d = x[1]
        if int(d.split(":")[1]) not in (6, 7, 8) or d not in aod or aod[d] > amax:
            continue
        days.append((d, round(aod[d], 4)))
        for wl in (440, 675):
            m = dict((t, float(x[k])) for t, k in cols[wl])
            keep[wl].append([m[t] for t in th])
    med = {wl: np.median(np.array(v), 0) for wl, v in keep.items()}
    # ln P linear in ln wavelength between 440 and 675
    f = lambda wl: np.exp(np.log(med[440]) + (np.log(med[675]) - np.log(med[440])) * (np.log(wl) - np.log(440)) / (np.log(675) - np.log(440)))
    p = []
    mu = np.cos(np.radians(th))
    for wl in CH:
        v = f(wl)
        order = np.argsort(mu)
        norm = 2 * np.pi * getattr(np, "trapezoid", getattr(np, "trapz", None))(v[order], mu[order])  # integral over the sphere
        p.append((v / norm).tolist())
    res = {"source": "AERONET V3 L1.5 almucantar inversions, NEON_ONAQ daily means, June-August, AOD550 <= %.3f" % amax,
           "generator": "layers/atmosphere/tools/valley/onaq_phase.py", "n_days": len(days), "days": days,
           "aod550_median": float(np.median([a for _, a in days])), "channels_nm": CH, "theta_deg": th.tolist(), "phase_per_sr": p}
    out.write_text(json.dumps(res))
    print(json.dumps({k: res[k] for k in ("source", "n_days", "aod550_median")}))
    for a in (0, 2, 10, 30, 60, 90, 120, 150, 180):
        k = int(np.argmin(np.abs(th - a)))
        print(f"theta {th[k]:6.2f}  P(630,550,445) 1/sr {p[0][k]:.4f} {p[1][k]:.4f} {p[2][k]:.4f}")


if __name__ == "__main__":
    main()
