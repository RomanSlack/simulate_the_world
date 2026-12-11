#!/usr/bin/env python3
"""Charts for render-core-0005 (culling debug view) and 0007 (depth ladder).

Usage:
  python3 layers/render-core/tools/cull_ladder_report.py cull   out/render-core/<tag> gallery/2026-12-10/210-render-core-cull-debug.jpg
  python3 layers/render-core/tools/cull_ladder_report.py ladder out/render-core/<tag> gallery/2026-12-10/211-render-core-depth-ladder.png
"""
import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.collections import PatchCollection
from matplotlib.patches import Rectangle
from PIL import Image

STATUS = {1: ("outside frustum", "#b8b8b8"), 2: ("drawn, main pass", "#3fae55"), 3: ("drawn, post pass", "#ff9620"), 4: ("occluded (both passes)", "#d03030")}


def cull(run, out):
    r = json.loads((run / "results.json").read_text())["cull"]
    rows, cam = [], None
    for line in (run / "cull-1800-nodes.csv").read_text().splitlines()[1:]:
        if line.startswith("# camera"):
            cam = [float(v) for v in line.split()[2:]]
            continue
        x0, z0, s, st = line.split(",")
        rows.append((float(x0), float(z0), float(s), int(st)))
    fig = plt.figure(figsize=(16, 6.2), dpi=100)
    ax = fig.add_axes([0.06, 0.08, 0.28, 0.84])
    half = 1500.0
    for st, (label, color) in STATUS.items():
        patches = [Rectangle((x0, z0), s, s) for x0, z0, s, t in rows if t == st and abs(x0 - cam[0]) < half + s and abs(z0 - cam[2]) < half + s]
        ax.add_collection(PatchCollection(patches, facecolor=color, edgecolor="#00000030", linewidth=0.2))
        ax.plot([], [], "s", color=color, label=f"{label}: {sum(1 for row in rows if row[3] == st):,}")
    ax.plot(cam[0], cam[2], "k^", ms=8)
    ax.set_xlim(cam[0] - half, cam[0] + half)
    ax.set_ylim(cam[2] + half, cam[2] - half)  # heading -Z drawn upwards
    ax.set_aspect("equal")
    ax.set_xlabel("x (m)")
    ax.set_ylabel("z (m), camera flies up the page")
    ax.legend(loc="lower left", fontsize=8, framealpha=0.9)
    c = next(x for x in r["correctness"] if x["frame"] == 1800)
    ax.set_title(f"Candidates within 1.5 km (of {c['candidates']:,} out to 30 km)", fontsize=10)
    img = Image.open(run / "cull-1800-status.ppm")
    ax2 = fig.add_axes([0.36, 0.08, 0.62, 0.84])
    ax2.imshow(img)
    ax2.set_axis_off()
    t = r["timing"]["culled"]["cull_visbuffer_ms"]
    ax2.set_title(
        f"stress-1000mph-100m stand-in, frame 1800, 1080p. Green: drawn in the main pass, orange: post pass.\n"
        f"False negatives vs brute force: {c['false_negative_px']} px. Cull + raster (render.cull_visbuffer) p50 {t['p50']:.3f} ms, p99 {t['p99']:.3f} ms",
        fontsize=10,
    )
    fig.savefig(out, pil_kwargs={"quality": 85} if str(out).endswith(".jpg") else None)
    print("wrote", out, out.stat().st_size // 1024, "KB")


def ladder(run, out):
    r = json.loads((run / "results.json").read_text())["ladder"]
    sw = r["separation_sweep"]
    fig, (a, b) = plt.subplots(1, 2, figsize=(13, 4.8), dpi=110)
    styles = {
        "reversed_near_5pct": ("reversed Z, near 5% (engine)", "#1f6fb4", "o-"),
        "reversed_near_1e-6": ("reversed Z, near 1e-6 of distance", "#7fb2e0", "x--"),
        "conventional_near_5pct": ("conventional float Z, near 5% (emulated)", "#e08a1f", "s-"),
        "conventional_near_1e-6": ("conventional float Z, near 1e-6 (emulated)", "#c0392b", "d-"),
    }
    for k, (label, color, st) in styles.items():
        cfg = sw["configs"][k]
        xs = [10.0 ** e for e in cfg["exponents"]]
        ys = [v if v is not None else float("nan") for v in cfg["smallest_resolved_separation"]]
        a.plot(xs, ys, st, color=color, label=label, ms=5)
    a.axhline(1e-3, color="k", lw=0.8, ls=":")
    a.text(2e-5, 1.3e-3, "test separation 0.1%", fontsize=8)
    a.set_xscale("log")
    a.set_yscale("log")
    a.set_xlabel("camera distance (m)")
    a.set_ylabel("smallest separation resolved / distance")
    a.set_title(f"Depth-order floor per decade ({sw['resolution'][0]}x{sw['resolution'][1]}, sweep in half decades)", fontsize=10)
    a.legend(fontsize=8)
    a.grid(True, which="major", alpha=0.3)
    names = [
        ("near_5pct", "near 5%"),
        ("near_policy", "near policy (5%, clamp 50 m)"),
        ("fault_near_1e-6", "near 1e-6 (task's fault)"),
        ("fault_conventional_near_5pct", "conventional Z, near 5%"),
        ("fault_conventional_near_1e-6", "conventional Z, near 1e-6"),
        ("fault_f32_subtraction", "f32 camera-relative subtraction"),
    ]
    vals = [r[k]["depth_order_errors"] for k, _ in names]
    colors = ["#3fae55" if v == 0 else "#d03030" for v in vals]
    b.barh([n for _, n in names], [max(v, 0.5) for v in vals], color=colors)
    for i, v in enumerate(vals):
        b.text(max(v, 0.5) * 1.3, i, f"{v:,}", va="center", fontsize=9)
    b.set_xscale("log")
    b.set_xlim(0.3, 3e7)
    b.invert_yaxis()
    b.set_xlabel("render.depth_order_errors, all 13 decades (px, 1080p, separation 0.1%)")
    b.set_title("Engine settings pass; injected faults are caught", fontsize=10)
    fig.tight_layout()
    fig.savefig(out)
    print("wrote", out, out.stat().st_size // 1024, "KB")


if __name__ == "__main__":
    what, run, out = sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3])
    out.parent.mkdir(parents=True, exist_ok=True)
    {"cull": cull, "ladder": ladder}[what](run, out)
