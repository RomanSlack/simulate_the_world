"""S10 charts: realism climb, tail-mode consistency, roughness spectra.
Writes out/s10/chart_{score,consistency,psd}.png.  Usage: python3 -I charts.py
"""

import json
import os

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "..", "..", "out", "s10")
SITES = ["talus", "oak", "fan"]
COL = {"talus": "#6b6b6b", "oak": "#9c6b30", "fan": "#2a6f97"}


def score_chart():
    rows = [json.loads(l) for l in open(os.path.join(HERE, "..", "experiments.jsonl"))]
    fig, ax = plt.subplots(figsize=(10, 4.8))
    x = list(range(len(rows)))
    for s in SITES:
        ax.plot(x, [r["D"][s] for r in rows], "-", color=COL[s], lw=1, alpha=0.6, label=f"D {s}")
    ax.plot(x, [r["mean_D"] for r in rows], "k-", lw=1.5, label="mean D (dev)")
    for i, r in enumerate(rows):
        ax.plot(i, r["mean_D"], "o", color="#2e8b57" if r["verdict"] == "keep" else "#c0392b", ms=6)
    ax.set_xticks(x)
    ax.set_xticklabels([r["step"] for r in rows], rotation=40, ha="right", fontsize=7)
    ax.set_ylabel("distance to photos D (1 = photo-to-photo)")
    ax.set_title("S10 realism climb (green kept, red reverted); lower is better")
    ax.grid(alpha=0.3)
    ax.legend(fontsize=8)
    fig.tight_layout()
    fig.savefig(os.path.join(OUT, "chart_score.png"), dpi=110)


def consistency_chart():
    fig, axs = plt.subplots(1, 3, figsize=(13, 4.2), sharey=True)
    names = {0: "0 cut (no tail)", 1: "1 mean albedo", 2: "2 calibrated cover + NDF", 3: "3 calibrated + shadow, AO (ours)"}
    for ax, s in zip(axs, SITES):
        for t in range(4):
            p = os.path.join(OUT, f"consistency_{s}_tail{t}.json")
            if not os.path.exists(p):
                continue
            r = json.load(open(p))["rows"]
            ax.plot([x["dist"] for x in r], [abs(x["bias"]) for x in r], "o-", ms=3, label=names[t])
        ax.set_xscale("log")
        ax.invert_xaxis()
        ax.set_yscale("symlog", linthresh=1)
        ax.set_title(s)
        ax.set_xlabel("camera distance (m)")
        ax.grid(alpha=0.3, which="both")
    axs[0].set_ylabel("|mean block bias| 1 spp vs 16 spp finer-LOD ref (8-bit levels)")
    axs[0].legend(fontsize=7)
    fig.suptitle("S10 scale consistency of the unresolved-grain tail")
    fig.tight_layout()
    fig.savefig(os.path.join(OUT, "chart_consistency.png"), dpi=110)


def psd_chart():
    fig, ax = plt.subplots(figsize=(9, 5))
    for s in SITES:
        p = os.path.join(OUT, "psd", f"{s}_grains_spectrum.json")
        if not os.path.exists(p):
            continue
        c = json.load(open(p))["curve"]
        ax.loglog([1 / k for k, _ in c], [v for _, v in c], "-", color=COL[s], lw=1, label=s)
    # research 05 reference slope beta = 4 (steep, 1-256 m) drawn through talus at 4 m
    ax.set_xlabel("wavelength (m)")
    ax.set_ylabel("2D PSD (m^4)")
    ax.invert_xaxis()
    ax.grid(alpha=0.3, which="both")
    ax.legend()
    ax.set_title("Generated ground height spectra, 64 m to 32 um (4 stitched probe grids)")
    fig.tight_layout()
    fig.savefig(os.path.join(OUT, "chart_psd.png"), dpi=110)


if __name__ == "__main__":
    score_chart()
    consistency_chart()
    psd_chart()
