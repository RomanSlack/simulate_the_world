"""Gallery charts for terrain-0007 from results.json and $STW_DATA/studies/roughness/spectra.json."""
import json
import sys
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from common import GALLERY, WORK  # noqa: E402

HERE = Path(__file__).resolve().parent
CLASSES = ["valley_floor", "alluvial_fan", "foothill", "steep_mountain", "alpine"]
LABEL = {"valley_floor": "valley floor", "alluvial_fan": "alluvial fan", "foothill": "foothill",
         "steep_mountain": "steep mountain", "alpine": "alpine (1 m only)"}
COLOR = dict(zip(CLASSES, ["#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac"]))  # validated, fixed order
INK, INK2, GRID = "#1f1f1f", "#6b6b6b", "#e6e6e6"


def style(ax):
    ax.grid(True, which="major", color=GRID, lw=0.8)
    for s in ("top", "right"):
        ax.spines[s].set_visible(False)
    for s in ("left", "bottom"):
        ax.spines[s].set_color(INK2)
    ax.tick_params(colors=INK2, labelcolor=INK)


def main():
    spec = json.loads((WORK / "roughness/spectra.json").read_text())["windows"]
    res = json.loads((HERE / "results.json").read_text())["summary"]

    # ---- spectra
    fig, ax = plt.subplots(figsize=(8.6, 6.0), dpi=100)
    style(ax)
    for c in CLASSES:
        ws = [v for v in spec.values() if v["cls"] == c]
        k = np.array(ws[0]["k"])
        logs = np.array([np.log10(np.interp(k, w["k"], w["P"])) for w in ws])
        lam = 1 / k
        ax.fill_between(lam, 10 ** logs.min(0), 10 ** logs.max(0), color=COLOR[c], alpha=0.15, lw=0)
        ax.plot(lam, 10 ** logs.mean(0), color=COLOR[c], lw=2, label=LABEL[c])
        kc = np.array(ws[0]["kc"])
        lc = np.array([np.log10(np.interp(kc, w["kc"], w["Pc"])) for w in ws]).mean(0)
        m = 1 / kc >= 90
        ax.plot(1 / kc[m], 10 ** lc[m], color=COLOR[c], lw=1.2, ls=(0, (3, 2)))
    lam_ref = np.array([1, 1000.0])
    ax.plot(lam_ref, 3e-5 * lam_ref ** 4, color=INK2, lw=1, ls=":")
    ax.text(300, 3e-5 * 300 ** 4 * 3, "slope 4 (H = 1)", color=INK2, fontsize=8, rotation=0, ha="center")
    # white-noise floor of a 2 cm (1 sigma) error at 0.5 m posts: P = sigma^2 dx^2
    ax.axhline(0.02**2 * 0.5**2, color=INK2, lw=1, ls="--")
    ax.text(1.05, 0.02**2 * 0.25 * 1.4, "2 cm white-noise level (0.5 m posts)", color=INK2, fontsize=8)
    ax.set_xscale("log")
    ax.set_yscale("log")
    ax.invert_xaxis()
    ax.set_xlabel("wavelength (m)", color=INK)
    ax.set_ylabel("radially averaged 2D power spectral density (m^4)", color=INK)
    ax.set_title("Elevation power spectra of Wasatch lidar by terrain class\n"
                 "solid: lidar 0.5 m (alpine 1 m), mean of 4 windows of 1 km^2, band = min to max\ndashed: Copernicus 30 m over 3.8 km around the same spots",
                 fontsize=10, color=INK, loc="left")
    ax.legend(frameon=False, fontsize=9, loc="lower left")
    fig.text(0.01, 0.005, "Classes are slope/height proxies on natural land cover, not geomorphic maps. 1 m products lose about 30% of 2-4 m amplitude\n"
             "(same-collection cross-check). Valley floor below about 4 m is near the lidar noise level.", fontsize=7, color=INK2)
    fig.tight_layout(rect=(0, 0.04, 1, 1))
    p = GALLERY / "150-data-roughness-spectra.png"
    fig.savefig(p)
    print(p, p.stat().st_size)

    # ---- slope vs resolution
    fig, ax = plt.subplots(figsize=(10, 5.0), dpi=100)
    style(ax)
    for c in CLASSES:
        s = res[c]
        r = [float(x[:-1]) for x in s["slope_median_by_res"]]
        ax.plot(r, list(s["slope_median_by_res"].values()), "o-", color=COLOR[c], lw=2, ms=5, label=f"{LABEL[c]}, median")
        ax.plot(r, list(s["slope_p90_by_res"].values()), "o--", color=COLOR[c], lw=1.2, ms=4)
        ax.plot([30], [s["slope_median_cop30"]], marker="s", ms=8, mfc="white", mec=COLOR[c], mew=1.8, ls="none")
    ax.set_xscale("log", base=2)
    ax.set_xticks([0.5, 1, 2, 4, 8, 16, 32])
    ax.set_xticklabels(["0.5", "1", "2", "4", "8", "16", "32"])
    ax.set_xlabel("grid spacing after block-averaging the lidar (m)", color=INK)
    ax.set_ylabel("slope (degrees)", color=INK)
    ax.set_title("Slope vs resolution, natural Wasatch terrain by class\nsolid = median, dashed = 90th percentile, open square = Copernicus 30 m median",
                 fontsize=10, color=INK, loc="left")
    ax.legend(frameon=False, fontsize=8, loc="center left", bbox_to_anchor=(1.01, 0.5))
    fig.tight_layout()
    p = GALLERY / "150-data-slope-vs-resolution.png"
    fig.savefig(p)
    print(p, p.stat().st_size)


if __name__ == "__main__":
    main()
