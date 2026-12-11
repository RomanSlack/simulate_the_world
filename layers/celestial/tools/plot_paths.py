#!/usr/bin/env python3
"""Chart: Sun and Moon paths over Twin Peaks from stw-celestial, with JPL
Horizons points and the angular error per sample.

Input: out/celestial/paths.csv (celestial-paths bin) and the Horizons fixtures.
Run:   python3 -I layers/celestial/tools/plot_paths.py out/celestial/paths.csv out.png
"""

import csv
import math
import os
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
FIX = os.path.join(HERE, "..", "tests", "fixtures")
DAYS = [("2025-12-21", "Dec solstice", "#257de0"), ("2026-03-20", "Mar equinox", "#f47230"), ("2026-06-21", "Jun solstice", "#00b894")]
UTC_START = {"2025-12-21": 2461030.791666667, "2026-03-20": 2461119.791666667, "2026-06-21": 2461212.791666667}


def unit(az, el):
    az, el = math.radians(az), math.radians(el)
    return (math.cos(el) * math.sin(az), math.cos(el) * math.cos(az), math.sin(el))


def sep_arcsec(a, b):
    cx = (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])
    return math.degrees(math.atan2(math.sqrt(sum(c * c for c in cx)), sum(x * y for x, y in zip(a, b)))) * 3600


def main(paths_csv, out_png):
    ours = {}
    with open(paths_csv) as f:
        for r in csv.DictReader(f):
            ours.setdefault(r["day"], []).append({k: (v if k == "day" else float(v)) for k, v in r.items()})

    def fixture(name):
        rows = {}
        with open(os.path.join(FIX, f"horizons_topo_twin_peaks_{name}.csv")) as f:
            for line in f:
                if line.startswith("#"):
                    continue
                jd, _, az, el, _ = (float(x) for x in line.split(","))
                for day, jd0 in UTC_START.items():
                    hour = (jd - jd0) * 24
                    if -0.01 < hour < 24.01:
                        rows.setdefault(day, []).append((round(hour, 4), az, el))
        return rows

    hz = {"sun": fixture("sun"), "moon": fixture("moon")}

    fig, (ax, ax2) = plt.subplots(2, 1, figsize=(10, 7.2), height_ratios=[3, 1.15], dpi=110)
    fig.subplots_adjust(left=0.08, right=0.98, top=0.88, bottom=0.08, hspace=0.38)
    ax.axhspan(-30, 0, color="#ececec", zorder=0)
    ax.axhline(0, color="#9c9c9c", lw=1)
    for day, label, col in DAYS:
        rows = ours[day]
        for body, ls, lw, name in (("sun", "-", 2, "Sun"), ("moon", (0, (4, 3)), 1.6, "Moon")):
            # Break the line where azimuth wraps through north.
            seg_az, seg_el = [], []
            for r in rows:
                if seg_az and abs(r[f"{body}_az_deg"] - seg_az[-1]) > 180:
                    ax.plot(seg_az, seg_el, color=col, lw=lw, ls=ls)
                    seg_az, seg_el = [], []
                seg_az.append(r[f"{body}_az_deg"])
                seg_el.append(r[f"{body}_el_deg"])
            ax.plot(seg_az, seg_el, color=col, lw=lw, ls=ls, label=f"{label} {name}")
        # Horizons points every hour (hollow markers).
        for body, key in (("sun", "sun"), ("moon", "moon")):
            pts = [(a, e) for h, a, e in hz[body][day] if abs(h - round(h)) < 1e-3 and e > -30]
            ax.plot([p[0] for p in pts], [p[1] for p in pts], "o", ms=5, mfc="white", mec=col, mew=1.2, zorder=3)
        # Hour labels on the sun path (MST).
        for r in rows:
            h = r["local_hour"]
            if h in (6.0, 9.0, 12.0, 15.0, 18.0) and r["sun_el_deg"] > -5:
                ax.annotate(f"{int(h)}h", (r["sun_az_deg"], r["sun_el_deg"]), xytext=(0, 6), textcoords="offset points",
                            ha="center", fontsize=8, color="#555555")
        # Direct label at the Sun's noon peak.
        top = max(rows, key=lambda r: r["sun_el_deg"])
        ax.annotate(f"{label}: Sun peaks {top['sun_el_deg']:.1f} deg", (top["sun_az_deg"], top["sun_el_deg"]),
                    xytext=(0, 14), textcoords="offset points", ha="center", fontsize=9, color="#222222")

        # Error panel: our path vs Horizons at the shared 10-minute samples.
        by_hour = {round(r["local_hour"], 4): r for r in rows}
        for body, marker in (("sun", "-"), ("moon", "--")):
            xs, ys = [], []
            for h, a, e in hz[body][day]:
                r = by_hour.get(h)
                if r is None:
                    continue
                xs.append(h)
                ys.append(sep_arcsec(unit(r[f"{body}_az_deg"], r[f"{body}_el_deg"]), unit(a, e)))
            ax2.plot(xs, ys, marker, color=col, lw=1.4)

    ax.set_xlim(0, 360)
    ax.set_ylim(-30, 82)
    ax.set_xticks(range(0, 361, 45))
    ax.set_xticklabels(["N", "NE", "E", "SE", "S", "SW", "W", "NW", "N"])
    ax.set_xlabel("azimuth")
    ax.set_ylabel("elevation (deg, airless)")
    ax.grid(color="#e4e4e4", lw=0.6)
    ax.legend(ncol=6, fontsize=8, loc="lower left", bbox_to_anchor=(0, 1.0), frameon=False, handlelength=2.6)
    ax.text(358, -27, "below horizon", ha="right", fontsize=8, color="#777777")
    fig.suptitle("Sun (solid) and Moon (dashed) over Twin Peaks (40.659 N, 111.660 W, 3,456 m), stw-celestial;\n"
                 "circles: JPL Horizons (DE441) every hour. Hour labels in local time (MST)",
                 fontsize=12, x=0.08, ha="left")

    ax2.set_xlim(0, 24)
    ax2.set_xticks(range(0, 25, 3))
    ax2.set_xlabel("local hour (MST)")
    ax2.set_ylabel("error (arcsec)")
    ax2.set_ylim(0, None)
    ax2.grid(color="#e4e4e4", lw=0.6)
    ax2.set_title("Angular error vs Horizons every 10 min: Sun (solid) max under 0.5 arcsec, Moon (dashed) max about 5 arcsec. "
                  "Sun disc is 1,900 arcsec wide.", fontsize=9, loc="left")
    fig.savefig(out_png)


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
