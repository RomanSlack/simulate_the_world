"""Chart for planet-shape-0005: EGM2008 and the GPU grid error.

Reads out/planet-shape/geoid.json and geoid_maps.f32 (from `cargo run
--release --bin planet-shape-geoid`) and writes the PNG given as argv[1].

Usage: /data/stw/.venv/bin/python -I plot_geoid.py OUT.png
"""

import json
import os
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "..", "..", "out", "planet-shape")


def main():
    rep = json.load(open(os.path.join(OUT, "geoid.json")))
    maps = np.fromfile(os.path.join(OUT, "geoid_maps.f32"), dtype="<f4").reshape(3, 720, 1440)
    n, e5, e15 = maps
    ext = [-180, 180, -90, 90]
    fig = plt.figure(figsize=(12, 6.4), dpi=100)
    ax = fig.add_subplot(2, 2, 1)
    im = ax.imshow(n, origin="lower", extent=ext, cmap="RdBu_r", vmin=-107, vmax=86)
    fig.colorbar(im, ax=ax, shrink=0.8, label="N, m")
    ax.plot([-111.7311], [40.5958], "k*", ms=7)
    ax.set_title("EGM2008 geoid undulation N (CPU, 2.5' bicubic); star: Twin Peaks, N = -16.06 m", fontsize=9)
    for k, (e, name) in enumerate([(e15, "15' grid (2.1 MB)"), (e5, "5' grid (18.7 MB, chosen)")]):
        ax = fig.add_subplot(2, 2, 2 + k)
        im = ax.imshow(np.abs(e), origin="lower", extent=ext, cmap="magma_r", vmin=0, vmax=0.2)
        fig.colorbar(im, ax=ax, shrink=0.8, label="|GPU - CPU|, m")
        ax.set_title(f"GPU bicubic on the {name}: error vs CPU", fontsize=9)
    ax = fig.add_subplot(2, 2, 4)
    rows = rep["gpu_table"]
    labels = [f"{r['grid']} {r['interp']}" for r in rows]
    x = np.arange(len(rows))
    ax.bar(x - 0.2, [r["ocean_vs_cpu"]["max_m"] for r in rows], 0.4, color="#1f4e79", label="ocean, max")
    ax.bar(x + 0.2, [r["ocean_vs_cpu"]["p99_m"] for r in rows], 0.4, color="#7fa7c9", label="ocean, p99")
    ax.axhline(0.10, color="k", ls="--", lw=0.8)
    ax.text(-0.4, 0.11, "target 0.10 m over ocean", fontsize=8)
    ax.set_yscale("log")
    ax.set_xticks(x, labels, fontsize=8)
    ax.set_ylabel("GPU - CPU, m")
    ax.set_title(f"GPU grids vs CPU at {rep['gpu_points_ocean']:,} random ocean points", fontsize=9)
    ax.legend(fontsize=8)
    c = rep["cpu"]["bicubic_vs_geoideval_cubic"]
    fig.suptitle(
        f"planet-shape-0005: EGM2008 on CPU and GPU. CPU vs GeographicLib GeoidEval at 10,005 points: max {c['max_m'] * 1000:.1f} mm",
        fontsize=10,
    )
    fig.tight_layout()
    fig.savefig(sys.argv[1])
    print("wrote", sys.argv[1], os.path.getsize(sys.argv[1]), "bytes")


if __name__ == "__main__":
    main()
