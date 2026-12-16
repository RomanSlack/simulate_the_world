#!/usr/bin/env python3
"""Chart for celestial-0009: the DE440-fitted Sun and Moon series.

Left: maximum position error per 50-year bin against DE440 (1550 to 2650)
and Horizons DE441 samples beyond it, for one or more fits (`fit_de440.py
check` output), Moon solid, Sun dashed.
Right: Moon geocentric apparent error against the Horizons fixture
(1950-2050) through the Python chain (light time, ERFA pnm80, like the
crate's IAU 1980 nutation), for the shipped fit and for DE440s itself.

Run: PY=/data/stw/tools/venv-moon/bin/python
     $PY -I layers/celestial/tools/plot_de440_fit.py out.png SHIPPED_TAG LABEL=check.json [LABEL=check.json ...]
"""

import json
import os
import sys

import matplotlib
import numpy as np

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import fit_de440 as fit  # noqa: E402
import moon_paths_check as chk  # noqa: E402

BLUE, ORANGE, GREEN, GREY = "#257de0", "#f47230", "#00a676", "#888888"


def main():
    out, tag = sys.argv[1], sys.argv[2]
    models = fit.load_models(tag)
    fig, (a, b) = plt.subplots(1, 2, figsize=(12.5, 4.8), dpi=110)
    colours = [BLUE, ORANGE, GREEN, GREY]
    for (label, path), colour in zip((arg.split("=", 1) for arg in sys.argv[3:]), colours):
        check = json.load(open(path))
        for body, style in (("moon", "o-"), ("sun", "s--")):
            pts = {}
            for key, bins in check[body].items():
                if key.startswith("by_50yr") or key.startswith("de441"):
                    pts.update({int(k): v[0] for k, v in bins.items()})
            x = np.array(sorted(pts)) + 25
            y = np.array([pts[k - 25] for k in x])
            a.semilogy(x, y, style, color=colour, ms=4, label=f"{label}: {body.capitalize()}")
    a.axvspan(1550, 2650, color=GREY, alpha=0.1)
    a.text(1560, 0.02, "shaded: DE440 span; outside: Horizons DE441", fontsize=8, transform=a.get_xaxis_transform())
    a.axhline(1.0, color="k", lw=0.8, ls=":")
    a.set_xlabel("year (50-year bins)")
    a.set_ylabel("max angle error (arcsec)")
    a.set_title("Fitted series vs DE440/DE441")
    a.legend(fontsize=7, loc="upper center", ncol=2)
    a.grid(alpha=0.3, which="both")

    rows = np.array([[float(v) for v in ln.split(",")] for ln in open(chk.FIX) if not ln.startswith("#")])
    jd = rows[:, 0]
    ra, dec = np.radians(rows[:, 1]), np.radians(rows[:, 2])
    ref = np.stack([np.cos(dec) * np.cos(ra), np.cos(dec) * np.sin(ra), np.sin(dec)], -1)

    def series_geo(j):
        tt = (j - fit.J2000) / 36525.0
        sph = [fit.eval_series(models[("moon", c)]["poly"], models[("moon", c)]["series"], tt)
               for c in ("lon", "lat", "dist")]
        return fit.sph_to_icrs(*sph)

    from jplephem.spk import SPK
    spk = SPK.open(chk.BSP)

    def de_geo(j):
        return (spk[3, 301].compute(j) - spk[3, 399].compute(j)).T

    years = 2000 + (jd - fit.J2000) / 365.25
    for name, fn, colour in (("fitted series", series_geo, BLUE), ("DE440s", de_geo, GREY)):
        e = chk.sep(chk.apparent(fn, jd, "80"), ref)
        b.plot(years, e, ".", ms=3, color=colour, label=f"{name}: max {e.max():.3f}, rms {np.sqrt((e**2).mean()):.3f}")
    b.set_xlabel("year")
    b.set_ylabel("Moon apparent error vs Horizons (arcsec)")
    b.set_title(f"Moon vs JPL Horizons, 501 instants (pnm80 chain), fit {tag}")
    b.legend(fontsize=8)
    b.grid(alpha=0.3)
    fig.tight_layout()
    fig.savefig(out)
    print("wrote", out)


if __name__ == "__main__":
    main()
