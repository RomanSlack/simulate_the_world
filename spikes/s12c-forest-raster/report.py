"""S12 reports.
  python report.py bench <tag> [<tag> ...]         clock-verified frame times per band (+ chart with --chart out.png)
  python report.py errors <results.jsonl> <out.png> appearance error per band chart
"""
import csv
import datetime
import json
import os
import sys

import numpy as np

S = os.path.join(os.environ.get("STW_DATA", "/data/stw"), os.environ.get("S12B_DIR", "spikes/s12c-l40s"))
LADDER = [16000.0, 4000.0, 1000.0, 200.0, 30.0, 3.0, 0.3]


def pstate(tag):
    rows = []
    for r in csv.reader(open(os.path.join(S, f"pstate-{tag}.csv"))):
        if len(r) < 4:
            continue
        try:
            t = datetime.datetime.strptime(r[0].strip(), "%Y/%m/%d %H:%M:%S.%f")
            if os.environ.get("STW_PSTATE_UTC"):  # logs from the pod (UTC clock) read on this machine
                t = t.replace(tzinfo=datetime.timezone.utc)
            t = t.timestamp() * 1e3
            clk = float(r[2].strip().split()[0])
        except ValueError:
            continue
        rows.append((t, r[1].strip(), clk))
    return rows


def bench(tag):
    fr = list(csv.DictReader(open(os.path.join(S, f"bench-{tag}.csv"))))
    ps = pstate(tag)
    pt = np.array([p[0] for p in ps])
    good = []
    for f in fr:
        e = float(f["epoch_ms"])
        w = float(f["wall_ms"])
        lo, hi = np.searchsorted(pt, e - w - 100), np.searchsorted(pt, e + 100)
        win = ps[lo:hi]
        ok = len(win) > 0 and all(p[1] == "P0" and p[2] >= float(os.environ.get("STW_CLK_MIN", "2500")) for p in win)
        good.append(ok)
    ms = np.array([float(f["gpu_ms"]) for f in fr])
    d = np.array([float(f["dist"]) for f in fr])
    b = np.array([int(f["band"]) for f in fr])
    g = np.array(good)
    clk = [p[2] for p in ps]
    out = {"tag": tag, "frames": len(fr), "frames_full_clock": int(g.sum()), "clock_median": float(np.median(clk)) if clk else None,
           "p50": float(np.percentile(ms[g], 50)) if g.any() else None, "p99": float(np.percentile(ms[g], 99)) if g.any() else None,
           "max": float(ms[g].max()) if g.any() else None, "bands": {}}
    for i, l in enumerate(LADDER):
        m = g & (b == i)
        if m.any():
            out["bands"][str(l)] = {"p50": float(np.percentile(ms[m], 50)), "p99": float(np.percentile(ms[m], 99)), "n": int(m.sum())}
    return out, d, ms, g


def main():
    a = sys.argv[1:]
    if a[0] == "bench":
        chart = None
        if "--chart" in a:
            i = a.index("--chart")
            chart = a[i + 1]
            a = a[:i] + a[i + 2:]
        series = []
        for tag in a[1:]:
            o, d, ms, g = bench(tag)
            print(json.dumps(o))
            series.append((tag, d, ms, g))
        if chart:
            import matplotlib
            matplotlib.use("Agg")
            import matplotlib.pyplot as plt
            fig, ax = plt.subplots(figsize=(9, 4.5), dpi=110)
            for tag, d, ms, g in series:
                ax.scatter(d[g], ms[g], s=4, label=tag)
            ax.set_xscale("log")
            ax.invert_xaxis()
            ax.set_xlabel("camera distance to target (m), 16 km to 0.3 m")
            ax.set_ylabel("forest pass GPU ms (1920x1080)")
            ax.axhline(10.0, color="#b33", lw=1, ls="--")
            ax.text(15000, 10.2, "whole-frame budget 10 ms", color="#b33", fontsize=8)
            ax.grid(alpha=0.3)
            ax.legend(fontsize=8)
            ax.set_title("S12 forest: GPU time along the approach (full-clock frames only)")
            fig.tight_layout()
            fig.savefig(chart)
    elif a[0] == "errors":
        import matplotlib
        matplotlib.use("Agg")
        import matplotlib.pyplot as plt
        rows = [json.loads(l) for l in open(a[1])]
        fig, axs = plt.subplots(1, 3, figsize=(13, 4), dpi=110)
        for key, ax, lab in [("mean_rel", axs[0], "mean luminance error (engine / reference - 1)"),
                             ("block16_mad", axs[1], "16x16 block mean |dY'| (8-bit levels)"),
                             ("dC", axs[2], "view coverage error C_eng - C_ref")]:
            for (sun, obs), mk in zip(sorted({(r["sun"], r["obs"]) for r in rows}), "osd^v<>"):
                rr = sorted([r for r in rows if r["sun"] == sun and r["obs"] == obs], key=lambda r: -r["dist"])
                x = [r["dist"] for r in rr]
                y = [(r["C_eng"] - r["C_ref"]) if key == "dC" else r[key] for r in rr]
                ax.plot(x, y, marker=mk, label=f"{sun} {obs}")
            ax.set_xscale("log")
            ax.invert_xaxis()
            ax.set_title(lab, fontsize=9)
            ax.grid(alpha=0.3)
            ax.set_xlabel("distance (m)")
        axs[0].axhspan(-0.03, 0.03, color="#7c7", alpha=0.2)
        axs[1].axhline(0.5, color="#b33", lw=1, ls="--")
        axs[0].legend(fontsize=7)
        fig.tight_layout()
        fig.savefig(a[2])
    elif a[0] == "errcmp":
        # errcmp <before.jsonl> <after.jsonl> <out.png>: mean luminance error per sun, before dashed, after solid
        import matplotlib
        matplotlib.use("Agg")
        import matplotlib.pyplot as plt
        fig, ax = plt.subplots(figsize=(8, 4.5), dpi=110)
        for f, ls, lab in [(a[1], "--", "S12b"), (a[2], "-", "S12c")]:
            rows = [json.loads(l) for l in open(f)]
            for sun, c in zip(["side60", "low20", "hot40"], ["#1b6", "#c62", "#36c"]):
                rr = sorted([r for r in rows if r["sun"] == sun and r["obs"] == "cam"], key=lambda r: -r["dist"])
                ax.plot([r["dist"] for r in rr], [100 * r["mean_rel"] for r in rr], ls=ls, color=c, marker="o", ms=3, label=f"{lab} {sun}")
        ax.axhspan(-3, 3, color="#7c7", alpha=0.2)
        ax.axhline(-10, color="#b33", lw=1, ls=":")
        ax.axhline(10, color="#b33", lw=1, ls=":")
        ax.set_xscale("log")
        ax.invert_xaxis()
        ax.set_xlabel("camera distance (m)")
        ax.set_ylabel("mean luminance error vs brute force (%)")
        ax.set_title("S12b vs S12c: mean luminance error per case (green: 3% gate)", fontsize=10)
        ax.grid(alpha=0.3)
        ax.legend(fontsize=7, ncol=2)
        fig.tight_layout()
        fig.savefig(a[3])


if __name__ == "__main__":
    main()
