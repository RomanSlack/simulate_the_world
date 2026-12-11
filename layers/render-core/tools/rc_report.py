#!/usr/bin/env python3
"""Summarize an rc-bench run and (with --gallery DIR) write the chart and images.

Usage: python3 layers/render-core/tools/rc_report.py out/render-core/<tag> [--gallery gallery/2026-12-10]
"""
import json
import sys
from pathlib import Path


def fmt(d):
    return {k: (round(v, 4) if isinstance(v, float) else v) for k, v in d.items()}


def summary(r):
    print("lock held:", r["gpu_lock_parent"], "load:", r["loadavg_start"], r.get("loadavg_end"))
    if "timer" in r:
        t = r["timer"]
        print("TIMER warm", t["warm_before_measuring"], "power", t["power"])
        print("  busy", fmt(t["gpu_busy_fraction"]))
        print("  coverage", fmt(t["timer_coverage"]))
        print("  with ts", fmt(t["gpu_ms_with_pass_timestamps"]))
        print("  without", fmt(t["gpu_ms_without_pass_timestamps"]))
        print("  overhead p50", round(t["overhead_frac_p50"], 5), [round(x["gpu_ms_p50"], 4) for x in t["rounds"]])
        print("  example", t["example_frame"])
    if "record" in r:
        x = r["record"]
        print("RECORD load", x["loadavg_start_end"], "power", x["power"])
        print("  cpu_ms_record", fmt(x["cpu_ms_record"]), "gpu p50", round(x["gpu_ms_total"]["p50"], 4))
    if "vis" in r:
        for s, x in r["vis"].items():
            print(s.upper(), fmt({k: v for k, v in x.items() if k not in ("gpu", "power", "reference")}))
            print("  power", x["power"], "reference", x.get("reference"))
            for k, v in x["gpu"].items():
                print("   ", k, round(v["p50"], 4), round(v["p99"], 4), v["n"])


def gallery(run, r, out):
    import matplotlib

    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    from PIL import Image

    out.mkdir(parents=True, exist_ok=True)
    # 100: pass timing chart.
    fig, axes = plt.subplots(1, 3, figsize=(13, 3.8))
    t = r["timer"]
    ex = t["example_frame"]
    ax = axes[0]
    names = [p[0].split(".")[1] for p in ex["passes"]]
    vals = [p[1] for p in ex["passes"]]
    ax.barh(names[::-1], vals[::-1], color="#4c78a8")
    ax.set_title(f"3-pass test frame: {ex['gpu_ms_total']:.3f} ms GPU\ncoverage p50 {t['timer_coverage']['p50']*100:.1f}%", fontsize=10)
    ax.set_xlabel("GPU ms")
    ax = axes[1]
    on, off = t["gpu_ms_with_pass_timestamps"], t["gpu_ms_without_pass_timestamps"]
    ax.bar(["pass timestamps\non", "off"], [on["p50"], off["p50"]], color=["#4c78a8", "#9ecae9"])
    ax.set_title(f"timer overhead: {t['overhead_frac_p50']*100:+.2f}% (p50)", fontsize=10)
    ax.set_ylabel("GPU frame ms (p50)")
    ax = axes[2]
    labels, raster, other = [], [], []
    for s, x in r["vis"].items():
        g = x["gpu"]
        labels.append(f"{s.replace('_', ' ')}\n{x['triangles']/1e6:.2f} M tris")
        raster.append(g["render.vis_raster_hw"]["p50"])
        other.append(g["render.vis_clear"]["p50"] + g["render.vis_resolve"]["p50"])
    ax.bar(labels, raster, color="#4c78a8", label="raster (HW, 64-bit atomics)")
    ax.bar(labels, other, bottom=raster, color="#f58518", label="clear + resolve")
    ax.set_title("visibility buffer at 1080p (p50)", fontsize=10)
    ax.set_ylabel("GPU ms")
    ax.legend(fontsize=8)
    fig.tight_layout()
    fig.savefig(out / "100-render-core-pass-timings.png", dpi=110)
    # 101/102: visibility buffer false colour.
    for src, dst in [("fixed-clusters-gpu.ppm", "101-render-core-fixed-clusters-vis.jpg"), ("terrain-4px-gpu.ppm", "102-render-core-terrain-4px-vis.jpg")]:
        p = run / src
        if p.exists():
            Image.open(p).convert("RGB").save(out / dst, quality=85)
    print("gallery files written to", out)


def main():
    run = Path(sys.argv[1])
    r = json.loads((run / "results.json").read_text())
    summary(r)
    if "--gallery" in sys.argv:
        gallery(run, r, Path(sys.argv[sys.argv.index("--gallery") + 1]))


if __name__ == "__main__":
    main()
