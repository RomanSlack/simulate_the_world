#!/usr/bin/env python3
"""S8 analysis: join per-frame GPU timings with the nvidia-smi power-state log,
keep frames rendered at full clock, print a summary and draw the charts.

Usage: python3 analyze.py [out_dir]   (default ../../out/s8)
Writes summary.json, chart-cost.png, chart-handoff.png, chart-pop.png there.
"""
import bisect, datetime, json, math, os, statistics, sys

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt

OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "../../out/s8")
FULL_CLOCK_MHZ = 2500


def load_pstate(path):
    rows = []
    if not os.path.exists(path):
        return rows
    for line in open(path):
        p = [x.strip() for x in line.split(",")]
        if len(p) < 4:
            continue
        try:
            t = datetime.datetime.strptime(p[0], "%Y/%m/%d %H:%M:%S.%f").timestamp() * 1e3
            rows.append((t, p[1], float(p[2].split()[0]), float(p[4].split()[0]) if len(p) > 4 else 0.0))
        except ValueError:
            pass
    return rows


def pct(v, q):
    s = sorted(v)
    return s[round((len(s) - 1) * q)] if s else float("nan")


def run(tag):
    path = os.path.join(OUT, f"zoom-{tag}.jsonl")
    if not os.path.exists(path):
        return None
    frames = [json.loads(l) for l in open(path)]
    ps = load_pstate(os.path.join(OUT, f"pstate-{tag}.csv"))
    pt = [r[0] for r in ps]
    for f in frames:
        f["pstate"], f["clock"] = "?", 0.0
        if ps:
            i = min(bisect.bisect_left(pt, f["wall_ms"]), len(ps) - 1)
            j = max(i - 1, 0)
            k = i if abs(pt[i] - f["wall_ms"]) < abs(pt[j] - f["wall_ms"]) else j
            f["pstate"], f["clock"] = ps[k][1], ps[k][2]
    ok = [f for f in frames if f["pstate"] == "P0" and f["clock"] >= FULL_CLOCK_MHZ]
    tot = [f["total_ms"] for f in ok]
    dec = {}
    for f in ok:
        dec.setdefault(round(-math.log10(f["dist_m"])), []).append(f["total_ms"])
    s = {
        "frames": len(frames),
        "full_clock_frames": len(ok),
        "clock_mhz_median": statistics.median([f["clock"] for f in frames]) if frames else 0,
        "gpu_total_ms": {"p50": pct(tot, 0.5), "p95": pct(tot, 0.95), "p99": pct(tot, 0.99), "max": max(tot) if tot else None},
        "gpu_main_ms_p99": pct([f["main_ms"] for f in ok], 0.99),
        "gpu_post_ms_p99": pct([f["post_ms"] for f in ok], 0.99),
        "per_decade_p50_max": {f"1e-{k} m": [pct(v, 0.5), max(v)] for k, v in sorted(dec.items())},
    }
    return frames, ok, s


def main():
    summary = {}
    runs = {}
    for tag in ["base", "norelief", "micro", "video"]:
        r = run(tag)
        if r:
            runs[tag] = r
            summary[tag] = r[2]
    # cost chart
    fig, ax = plt.subplots(figsize=(9, 4.6))
    colors = {"base": "#2a6f97", "norelief": "#999999", "micro": "#b5651d"}
    labels = {"base": "relief below 40 mm (default)", "norelief": "shading only (no relief)", "micro": "relief + microscope look"}
    for tag in ["norelief", "base", "micro"]:
        if tag in runs:
            ok = runs[tag][1]
            ax.plot([f["dist_m"] for f in ok], [f["total_ms"] for f in ok], ".", ms=2.5, color=colors[tag], label=labels[tag])
    ax.axhline(10.0, color="#c0392b", lw=1, ls="--")
    ax.text(0.9, 10.2, "whole-frame budget 10 ms", color="#c0392b", fontsize=8, ha="right")
    ax.axvline(0.04, color="#555", lw=0.8, ls=":")
    ax.text(0.041, ax.get_ylim()[1] * 0.92, "handoff 40 mm", fontsize=8, color="#555")
    ax.set_xscale("log")
    ax.invert_xaxis()
    ax.set_xlabel("camera distance to the target stoma (m)")
    ax.set_ylabel("GPU ms per frame (1920x1080)")
    ax.set_title("S8: GPU time along the 1 m to 10 um zoom (full-clock frames only)")
    ax.legend(fontsize=8, loc="upper left")
    ax.grid(alpha=0.3)
    fig.tight_layout()
    fig.savefig(os.path.join(OUT, "chart-cost.png"), dpi=110)

    # handoff chart
    hp = os.path.join(OUT, "handoff-handoff.json")
    if os.path.exists(hp):
        h = json.load(open(hp))
        summary["handoff"] = h
        d = [x["d_mm"] for x in h]
        fig, ax = plt.subplots(figsize=(9, 4.2))
        ax.plot(d, [x["switch_mad_lowpass"] for x in h], "o-", color="#2a6f97", label="switch shading -> relief, same frame (low-pass)")
        ax.plot(d, [x["motion_mad_lowpass_shaded"] for x in h], "s--", color="#999", label="one frame of camera motion (low-pass)")
        ax.plot(d, [x["switch_mad"] for x in h], "o:", color="#2a6f97", alpha=0.5, label="switch, per pixel")
        ax.plot(d, [x["motion_mad_shaded"] for x in h], "s:", color="#999", alpha=0.5, label="motion, per pixel")
        ax.set_xscale("log")
        ax.set_yscale("log")
        ax.invert_xaxis()
        ax.set_xlabel("camera distance where the switch happens (mm)")
        ax.set_ylabel("mean abs. difference (0-255)")
        ax.set_title("S8: how visible is the shading -> relief handoff?")
        ax.legend(fontsize=8)
        ax.grid(alpha=0.3, which="both")
        fig.tight_layout()
        fig.savefig(os.path.join(OUT, "chart-handoff.png"), dpi=110)

    # frame-to-frame change along the video run
    if "video" in runs:
        fr = [f for f in runs["video"][0] if "mad_prev" in f]
        fig, ax = plt.subplots(figsize=(9, 3.6))
        ax.plot([f["dist_m"] for f in fr], [f["mad_prev"] for f in fr], "-", lw=0.8, color="#2a6f97")
        ax.axvline(0.04, color="#555", lw=0.8, ls=":")
        ax.set_xscale("log")
        ax.invert_xaxis()
        ax.set_xlabel("camera distance (m)")
        ax.set_ylabel("change vs previous frame (MAD)")
        ax.set_title("S8: frame-to-frame change along the zoom (a pop would be a spike)")
        ax.grid(alpha=0.3)
        fig.tight_layout()
        fig.savefig(os.path.join(OUT, "chart-pop.png"), dpi=110)
        i = min(range(len(fr)), key=lambda k: abs(math.log10(fr[k]["dist_m"] / 0.04)))
        win = [f["mad_prev"] for f in fr[max(i - 30, 0): i + 30]]
        summary["video_pop"] = {
            "mad_prev_at_handoff": fr[i]["mad_prev"], "mad_prev_window_median": statistics.median(win),
            "mad_prev_max": max(f["mad_prev"] for f in fr),
            "max_at_dist_m": max(fr, key=lambda f: f["mad_prev"])["dist_m"],
        }
    json.dump(summary, open(os.path.join(OUT, "summary.json"), "w"), indent=1)
    print(json.dumps({k: v for k, v in summary.items() if k != "handoff"}, indent=1))


if __name__ == "__main__":
    main()
