"""S10 timing analysis: join per-frame GPU timings (frames_<site>_<tag>.jsonl)
with the nvidia-smi power-state log (pstate-<site>-<tag>.csv), keep frames
rendered at P0 and >= 2,500 MHz, summarise per site and per distance decade,
and draw the cost chart.

Usage: python3 -I analyze.py TAG [TAG2 ...]   -> out/s10/timing_<TAG>.json, chart
"""

import bisect
import datetime
import json
import math
import os
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "out", "s10")
FULL = float(os.environ.get("S10_FULL_MHZ", "2500"))  # L40S pod: set from its own clock log
SITES = ["talus", "oak", "fan"]


def pstates(path):
    rows = []
    if not os.path.exists(path):
        return rows
    for line in open(path):
        p = [x.strip() for x in line.split(",")]
        try:
            t = datetime.datetime.strptime(p[0], "%Y/%m/%d %H:%M:%S.%f").timestamp() * 1e3
            rows.append((t, p[1], float(p[2].split()[0])))
        except (ValueError, IndexError):
            pass
    return rows


def pct(v, q):
    s = sorted(v)
    if not s:
        return float("nan")
    return s[min(len(s) - 1, max(0, math.ceil(q * len(s)) - 1))]


def run(site, tag):
    fp = os.path.join(OUT, f"frames_{site}_{tag}.jsonl")
    if not os.path.exists(fp):
        return None
    fr = [json.loads(l) for l in open(fp)]
    ps = pstates(os.path.join(OUT, f"pstate-{site}-{tag}.csv"))
    pt = [r[0] for r in ps]
    for f in fr:
        f["pstate"], f["clock"] = "?", 0.0
        if ps:
            i = min(bisect.bisect_left(pt, f["wall_ms"]), len(ps) - 1)
            f["pstate"], f["clock"] = ps[i][1], ps[i][2]
    ok = [f for f in fr if f["pstate"] == "P0" and f["clock"] >= FULL]
    ms = [f["ms"] for f in ok]
    dec = {}
    for f in ok:
        dec.setdefault(int(math.floor(-math.log10(f["dist"]) + 1e-9)), []).append(f["ms"])
    clocks = sorted(f["clock"] for f in fr)
    return fr, ok, {
        "frames": len(fr),
        "full_clock_frames": len(ok),
        "clock_mhz_median": clocks[len(clocks) // 2] if clocks else 0,
        "gpu_ms": {"p50": pct(ms, 0.5), "p95": pct(ms, 0.95), "p99": pct(ms, 0.99), "max": max(ms) if ms else None},
        "per_decade_p50_max": {f"{10.0 ** -k:g} m": [pct(v, 0.5), max(v)] for k, v in sorted(dec.items())},
    }


def main():
    tags = sys.argv[1:] or ["base"]
    allsum = {}
    fig, ax = plt.subplots(figsize=(9, 4.6))
    colors = {"talus": "#6b6b6b", "oak": "#9c6b30", "fan": "#2a6f97"}
    styles = ["-", "--", ":"]
    for ti, tag in enumerate(tags):
        for site in SITES:
            r = run(site, tag)
            if not r:
                continue
            fr, ok, s = r
            allsum.setdefault(tag, {})[site] = s
            print(f"{tag:10s} {site:6s} frames {s['frames']} full-clock {s['full_clock_frames']} (median {s['clock_mhz_median']:.0f} MHz)  p50 {s['gpu_ms']['p50']:.2f}  p99 {s['gpu_ms']['p99']:.2f}  max {s['gpu_ms']['max']:.2f} ms")
            ax.plot([f["dist"] for f in ok], [f["ms"] for f in ok], styles[ti % 3], color=colors[site], lw=1.2, label=f"{site} ({tag})")
    ax.set_xscale("log")
    ax.invert_xaxis()
    ax.set_xlabel("camera distance to ground (m)")
    ax.set_ylabel("GPU ms per 1080p frame (full clock only)")
    ax.axhline(10.0, color="#c0392b", lw=0.8)
    ax.text(9, 10.2, "whole-frame budget 10 ms", color="#c0392b", fontsize=8)
    ax.grid(alpha=0.3, which="both")
    ax.legend(fontsize=8)
    ax.set_title("S10 ground: GPU cost along the 10 m to 1 mm descent")
    fig.tight_layout()
    name = "_".join(tags)
    fig.savefig(os.path.join(OUT, f"chart_cost_{name}.png"), dpi=110)
    with open(os.path.join(OUT, f"timing_{name}.json"), "w") as f:
        json.dump(allsum, f, indent=1)


if __name__ == "__main__":
    main()
