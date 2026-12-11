#!/usr/bin/env python3
"""Chart for celestial-0003: Moon position error vs JPL Horizons (DE441).

Left: error per fixture instant 1950-2050 for the truncated ELP/MPP02 (849
terms, as shipped), the full series and DE440s, each through the same Python
chain (light time, ERFA pnm80 precession-nutation; the Rust crate uses IAU
2006 precession with IAU 1980 nutation and measures max 0.60 arcsec).
Right: truncation sweep, error vs the full series against the number of terms.

Input: the sweep output of `gen_elpmpp02.py --sweep` (JSON lines).
Run:   python3 -I layers/celestial/tools/plot_moon_error.py sweep.jsonl out.png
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
import gen_elpmpp02 as elp  # noqa: E402
import moon_paths_check as chk  # noqa: E402
from jplephem.spk import SPK  # noqa: E402

BLUE, ORANGE, AQUA = "#257de0", "#f47230", "#00b894"
INK, INK2 = "#191919", "#666666"


def main():
    sweep = [json.loads(l) for l in open(sys.argv[1]) if l.startswith("{")]
    rows = np.array([[float(x) for x in l.split(",")] for l in open(chk.FIX) if not l.startswith("#")])
    jd = rows[:, 0]
    ra, dec = np.radians(rows[:, 1]), np.radians(rows[:, 2])
    ref = np.stack([np.cos(dec) * np.cos(ra), np.cos(dec) * np.sin(ra), np.sin(dec)], -1)
    series = elp.load()
    mask = elp.keep_mask(series, elp.EPS_ANGLE, elp.EPS_DIST)
    trunc = {k: a[mask[k]] for k, a in series.items()}
    spk = SPK.open(chk.BSP)

    def make(s):
        return lambda j: chk.ecl_to_eq(chk.elp_ecl_j2000(s, j))

    curves = [
        (f"ELP/MPP02 truncated ({sum(len(a) for a in trunc.values())} terms)", make(trunc), BLUE),
        ("ELP/MPP02 full (35,901 terms)", make(series), ORANGE),
        ("DE440s", lambda j: (spk[3, 301].compute(j) - spk[3, 399].compute(j)).T, AQUA),
    ]
    year = 2000.0 + (jd - 2451545.0) / 365.25
    fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(11, 4.2), dpi=110)
    for label, fn, color in curves:
        e = chk.sep(chk.apparent(fn, jd, "80"), ref)
        ax1.plot(year, e, "o", ms=3, color=color, label=f"{label}: max {e.max():.2f}\"")
    ax1.axhline(1.0, color=INK2, lw=1, ls="--")
    ax1.text(1951, 0.93, "target 1 arcsec (Meeus ch. 47 before: max 9.82\")", color=INK2, fontsize=8)
    ax1.set_xlabel("year (501 Horizons instants)")
    ax1.set_ylabel("geocentric apparent direction error (arcsec)")
    ax1.set_title("Moon vs JPL Horizons (DE441), Python chain", fontsize=10, color=INK)
    ax1.set_ylim(0, 1.5)
    ax1.legend(fontsize=8, frameon=False, loc="upper right")

    n = [r["terms"] for r in sweep]
    for span, color in (("1900-2100", BLUE), ("1000-3000", ORANGE)):
        ax2.plot(n, [r[span]["angle_max_arcsec"] for r in sweep], "-o", lw=2, ms=4, color=color,
                 label=f"max, {span}")
        ax2.plot(n, [r[span]["angle_rms_arcsec"] for r in sweep], ":", lw=2, color=color, label=f"RMS, {span}")
    chosen = [r for r in sweep if r["eps_angle_arcsec"] == elp.EPS_ANGLE][0]
    ax2.annotate(f"shipped: {chosen['terms']} terms, A >= {elp.EPS_ANGLE}\" / {elp.EPS_DIST} km",
                 (chosen["terms"], chosen["1900-2100"]["angle_max_arcsec"]), xytext=(900, 6),
                 fontsize=8, color=INK, arrowprops=dict(arrowstyle="-", color=INK2))
    ax2.set_xscale("log")
    ax2.set_yscale("log")
    ax2.set_xlabel("terms kept (of 35,901)")
    ax2.set_ylabel("truncation error vs full series (arcsec)")
    ax2.set_title("Truncation sweep, 3000 random instants per span", fontsize=10, color=INK)
    ax2.legend(fontsize=8, frameon=False)
    for ax in (ax1, ax2):
        ax.grid(alpha=0.25)
        for s in ("top", "right"):
            ax.spines[s].set_visible(False)
    fig.tight_layout()
    fig.savefig(sys.argv[2])
    print("wrote", sys.argv[2])


if __name__ == "__main__":
    main()
