"""Chart for planet-shape-0004: GPU rel_offset error vs naive f32.

Reads out/planet-shape/gpu_offset.json (from `cargo run --release --bin
planet-shape-gpu-offset`) and writes the gallery PNG given as argv[1].

Usage: /data/stw/.venv/bin/python -I plot_gpu_offset.py OUT.png
"""

import json
import os
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

HERE = os.path.dirname(os.path.abspath(__file__))
REPORT = os.path.join(HERE, "..", "..", "..", "out", "planet-shape", "gpu_offset.json")


def main():
    rep = json.load(open(REPORT))
    groups = rep["groups"]
    lv = [g for g in groups if g["group"].startswith("level")]
    of = [g for g in groups if g["group"].startswith("offset")]
    levels = [int(g["group"].split()[1]) for g in lv]
    exps = [int(g["group"].split("^")[1]) for g in of]
    fig, (a, b) = plt.subplots(1, 2, figsize=(11, 4.2), dpi=110)
    a.semilogy(levels, [g["naive_max_px"] for g in lv], "o-", color="#c0392b", ms=3, label="naive: absolute f32 positions subtracted")
    a.semilogy(levels, [g["gpu_max_px"] for g in lv], "o-", color="#1f4e79", ms=3, label="GPU rel_offset (read back)")
    a.axhline(0.01, color="k", ls="--", lw=0.8)
    a.text(0.5, 0.012, "target 0.01 px", fontsize=8)
    a.set_xlabel("node level (0 = whole face, 29 = 1.7 cm)")
    a.set_ylabel("worst error, px at the node's draw distance")
    a.set_title("Every node level, drawn at the 4 px split distance", fontsize=10)
    a.legend(fontsize=8, loc="upper left")
    a.grid(alpha=0.3)
    sizes = [2.0 ** e * 2.0e-3 for e in exps]  # one finest unit is about 2 mm
    b.loglog(sizes, [g["naive_max_rel"] for g in of], "o-", color="#c0392b", ms=3, label="naive")
    b.loglog(sizes, [g["gpu_max_rel"] for g in of], "o-", color="#1f4e79", ms=3, label="GPU rel_offset")
    b.axhline(0.01 / 935.3, color="k", ls="--", lw=0.8)
    b.text(sizes[0], 0.0125 / 935.3, "0.01 px seen from the anchor", fontsize=8)
    b.set_xlabel("offset from anchor, metres (2^0 to 2^24 finest units)")
    b.set_ylabel("worst relative error of the offset")
    b.set_title("Camera-cell case: anchor at a level-16 cell", fontsize=10)
    b.legend(fontsize=8)
    b.grid(alpha=0.3, which="both")
    m = rep["summary"]["metrics"]
    fig.suptitle(
        f"planet-shape-0004: GPU vertex offsets on the WGS84 ellipsoid, {rep['summary']['samples']:,} samples; "
        f"face-edge seams {m['gpu_offset_edge_seam_px']:.1e} px",
        fontsize=10,
    )
    fig.tight_layout()
    fig.savefig(sys.argv[1])
    print("wrote", sys.argv[1], os.path.getsize(sys.argv[1]), "bytes")


if __name__ == "__main__":
    main()
