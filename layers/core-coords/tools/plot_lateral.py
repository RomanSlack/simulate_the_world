"""Chart for core-coords-0003: precision and anchor seams during lateral flight.

Reads out/coords-lateral-447/{frames.jsonl,summary.json} (from `cargo run
--release -p stw-core-coords --example coords-lateral-447`) and writes the
PNG given as argv[1].

Usage: /data/stw/.venv/bin/python -I plot_lateral.py OUT.png
"""

import json
import os
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "..", "..", "out", "coords-lateral-447")


def main():
    rows = [json.loads(l) for l in open(os.path.join(OUT, "frames.jsonl"))]
    summ = json.load(open(os.path.join(OUT, "summary.json")))
    t = [r["t_s"] for r in rows]
    fig, (a, b) = plt.subplots(1, 2, figsize=(11, 4.0), dpi=110)
    a.semilogy(t, [r["gpu"]["max_px"] for r in rows], color="#1f4e79", lw=0.9, label="worst vertex vs f64 truth")
    a.semilogy(t, [r["seam_max_px"] for r in rows], color="#c47a1a", lw=0.9, label="same vertex from two anchors")
    a.semilogy(t, [r["gpu"]["p99_px"] for r in rows], color="#7fa7c9", lw=0.9, label="p99 vertex vs truth")
    a.axhline(0.01, color="k", ls="--", lw=0.8)
    a.text(1, 0.0115, "target 0.01 px", fontsize=8)
    edge_t = 30.0
    a.axvline(edge_t, color="grey", lw=0.8, ls=":")
    a.text(edge_t + 0.5, 2e-5, "cube face 4 / face 2 edge", fontsize=8, color="grey")
    a.set_ylim(1e-5, 0.05)
    a.set_xlabel("flight time, s (447 m/s, 100 m above the ellipsoid)")
    a.set_ylabel("on-screen error per frame, px")
    a.legend(fontsize=8, loc="lower left")
    a.grid(alpha=0.3)
    b.plot(t, [r["distinct_anchors_so_far"] / 1e3 for r in rows], color="#1f4e79")
    b.plot(t, [r["clusters"] / 1e3 for r in rows], color="#c47a1a")
    b.text(t[len(t) // 2], rows[len(rows) // 2]["distinct_anchors_so_far"] / 1e3 * 1.05, "distinct anchors drawn so far", fontsize=8)
    b.text(t[2], rows[2]["clusters"] / 1e3 + 15, "anchors (clusters) per frame", fontsize=8, color="#c47a1a")
    b.set_xlabel("flight time, s")
    b.set_ylabel("thousands")
    b.grid(alpha=0.3)
    m = summ["metrics"]
    fig.suptitle(
        f"core-coords-0003, coords-lateral-447: {summ['frames_measured']} frames, {summ['samples_checked'] / 1e6:.0f} M vertices read back from the GPU; "
        f"worst {m['precision_px_max_vs_truth']:.1e} px, seams {m['seam_px_max_shared_vertex']:.1e} px",
        fontsize=9.5,
    )
    fig.tight_layout()
    fig.savefig(sys.argv[1])
    print("wrote", sys.argv[1], os.path.getsize(sys.argv[1]), "bytes")


if __name__ == "__main__":
    main()
