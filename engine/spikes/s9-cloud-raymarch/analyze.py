#!/usr/bin/env python3
"""S9 analysis: join per-frame GPU timings with the nvidia-smi power-state log,
keep frames rendered at full clock, summarize per segment, draw charts.

Usage: python3 analyze.py [tag ...]   (default: every bench-*.jsonl in ../../out/s9)
Writes summary-timing.json, chart-frametime-<tag>.png, and (if present)
summary-flicker.json, chart-flicker.png.
"""
import bisect, datetime, glob, json, os, statistics, sys

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../out/s9")
FULL_CLOCK_MHZ = 2500
SEGS = ["A orbit dive 10,000->400 km", "B limb at 400 km", "C descent k=0.46, 400->3 km",
        "D in cloud 447 m/s", "E in cloud 13.4 km/s", "F ground looking up"]
BUDGET = [1.5, 1.5, 1.5, 1.5, 1.5, 0.6]
COL = ["#2a6f97", "#61a5c2", "#468faf", "#b5651d", "#c0392b", "#6a994e"]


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
            rows.append((t, p[1], float(p[2].split()[0])))
        except ValueError:
            pass
    return rows


def pct(v, q):
    s = sorted(v)
    return s[round((len(s) - 1) * q)] if s else float("nan")


def timing(tag):
    frames = [json.loads(l) for l in open(os.path.join(OUT, f"bench-{tag}.jsonl"))]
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
    segs = {}
    for s in range(6):
        fs = [f for f in ok if f["seg"] == s]
        if not fs:
            continue
        c = [f["clouds_ms"] for f in fs]
        segs[SEGS[s]] = {
            "frames": len([f for f in frames if f["seg"] == s]), "full_clock": len(fs),
            "clouds_ms": {"p50": pct(c, .5), "p95": pct(c, .95), "p99": pct(c, .99), "max": max(c)},
            "march_p99": pct([f["march_ms"] for f in fs], .99),
            "recon_p99": pct([f["recon_ms"] for f in fs], .99),
            "comp_p99": pct([f["comp_ms"] for f in fs], .99),
            "bg_p50": pct([f["bg_ms"] for f in fs], .5),
            "budget": BUDGET[s], "pass": pct(c, .99) <= BUDGET[s],
            "worst_frame": max(fs, key=lambda f: f["clouds_ms"])["frame"],
        }
    return frames, ok, {
        "frames": len(frames), "full_clock_frames": len(ok),
        "clock_mhz_median_full": statistics.median([f["clock"] for f in ok]) if ok else 0,
        "segments": segs,
    }


def chart_timing(tag, frames, ok, s):
    fig, axs = plt.subplots(1, 2, figsize=(13, 4.6), gridspec_kw={"width_ratios": [2.2, 1]})
    ax = axs[0]
    for seg in range(6):
        fs = [f for f in ok if f["seg"] == seg]
        ax.plot([f["frame"] for f in fs], [f["clouds_ms"] for f in fs], ".", ms=2, color=COL[seg], label=SEGS[seg])
        if fs:
            x0, x1 = min(f["frame"] for f in fs), max(f["frame"] for f in fs)
            ax.hlines(BUDGET[seg], x0, x1, colors="#c0392b", linestyles="--", lw=1)
    ax.set_xlabel("frame along the path (100 FPS, 10 ms per frame)")
    ax.set_ylabel("clouds GPU ms (march + reconstruct + composite)")
    ax.set_title(f"S9 [{tag}]: clouds pass time per frame, 1080p, full-clock frames ({len(ok)}/{len(frames)})", fontsize=10)
    ax.legend(fontsize=7, loc="upper left", markerscale=4)
    ax.grid(alpha=0.3)
    ax = axs[1]
    names = [n for n in SEGS if n in s["segments"]]
    x = range(len(names))
    for k, (q, a) in enumerate([("p50", 0.45), ("p95", 0.7), ("p99", 1.0)]):
        ax.bar([i + (k - 1) * 0.26 for i in x], [s["segments"][n]["clouds_ms"][q] for n in names], 0.26,
               color=[COL[SEGS.index(n)] for n in names], alpha=a, label=q)
    for i, n in enumerate(names):
        ax.hlines(BUDGET[SEGS.index(n)], i - 0.45, i + 0.45, colors="#c0392b", lw=1.5)
    ax.set_xticks(list(x))
    ax.set_xticklabels([n.split(" ")[0] for n in names])
    ax.set_ylabel("ms (bars p50 / p95 / p99; red = budget)")
    ax.set_title("per segment", fontsize=10)
    ax.legend(fontsize=7)
    ax.grid(alpha=0.3, axis="y")
    fig.tight_layout()
    fig.savefig(os.path.join(OUT, f"chart-frametime-{tag}.png"), dpi=100)


def flicker():
    p = os.path.join(OUT, "flicker.jsonl")
    if not os.path.exists(p):
        return None
    fr = [json.loads(l) for l in open(p)]
    out = {}
    for seg in range(2, 6):
        fs = [f for f in fr if f["seg"] == seg]
        if not fs:
            continue
        fl = [f for f in fs if "flick_temporal" in f]
        exc = [f["flick_temporal"] - f["flick_ref"] for f in fl]
        exn = [f["flick_noreuse"] - f["flick_ref"] for f in fl]
        out[SEGS[seg]] = {
            "frames": len(fs),
            "err_temporal_vs_ref": {"p50": pct([f["err_temporal"] for f in fs], .5), "p95": pct([f["err_temporal"] for f in fs], .95)},
            "err_noreuse_vs_ref": {"p50": pct([f["err_noreuse"] for f in fs], .5), "p95": pct([f["err_noreuse"] for f in fs], .95)},
            "frame_to_frame_ref": {"mean": statistics.mean([f["flick_ref"] for f in fl]), "p95": pct([f["flick_ref"] for f in fl], .95)},
            "frame_to_frame_temporal": {"mean": statistics.mean([f["flick_temporal"] for f in fl]), "p95": pct([f["flick_temporal"] for f in fl], .95)},
            "frame_to_frame_noreuse": {"mean": statistics.mean([f["flick_noreuse"] for f in fl]), "p95": pct([f["flick_noreuse"] for f in fl], .95)},
            "excess_flicker_temporal": {"mean": statistics.mean(exc), "p95": pct(exc, .95)},
            "excess_flicker_noreuse": {"mean": statistics.mean(exn), "p95": pct(exn, .95)},
            "mean_luma_ref": statistics.mean([f["mean_luma_ref"] for f in fs]),
        }
    fig, axs = plt.subplots(2, 1, figsize=(12, 6), sharex=True)
    x = [f["frame"] for f in fr]
    axs[0].plot(x, [f["err_noreuse"] for f in fr], ".", ms=2, color="#999", label="no reuse (1 march per frame)")
    axs[0].plot(x, [f["err_temporal"] for f in fr], ".", ms=2, color="#2a6f97", label="temporal reuse (spec scheme)")
    axs[0].set_ylabel("mean |luma - converged| (0-255)")
    axs[0].legend(fontsize=8)
    axs[0].grid(alpha=0.3)
    fl = [f for f in fr if "flick_temporal" in f]
    axs[1].plot([f["frame"] for f in fl], [f["flick_noreuse"] for f in fl], "-", lw=0.6, color="#999", label="no reuse")
    axs[1].plot([f["frame"] for f in fl], [f["flick_temporal"] for f in fl], "-", lw=0.8, color="#2a6f97", label="temporal reuse")
    axs[1].plot([f["frame"] for f in fl], [f["flick_ref"] for f in fl], "-", lw=0.8, color="#c0392b", label="converged reference (motion only)")
    axs[1].set_ylabel("frame-to-frame mean |d luma|")
    axs[1].set_xlabel("frame (segments C below 12 km, D 447 m/s, E 13.4 km/s, F ground)")
    axs[1].legend(fontsize=8)
    axs[1].grid(alpha=0.3)
    segstart = {}
    for f in fr:
        segstart.setdefault(f["seg"], f["frame"])
    for seg, x0 in segstart.items():
        for a in axs:
            a.axvline(x0, color="#555", lw=0.6, ls=":")
        axs[0].text(x0 + 3, axs[0].get_ylim()[1] * 0.9, SEGS[seg].split(" ")[0], fontsize=8)
    axs[0].set_title("S9: temporal error and flicker vs a converged history-free reference (1080p output luma)", fontsize=10)
    fig.tight_layout()
    fig.savefig(os.path.join(OUT, "chart-flicker.png"), dpi=100)
    return out


def main():
    tags = sys.argv[1:] or [os.path.basename(p)[6:-6] for p in sorted(glob.glob(os.path.join(OUT, "bench-*.jsonl")))]
    summary = {}
    for tag in tags:
        frames, ok, s = timing(tag)
        summary[tag] = s
        chart_timing(tag, frames, ok, s)
    old = {}
    sp = os.path.join(OUT, "summary-timing.json")
    if os.path.exists(sp):
        old = json.load(open(sp))
    old.update(summary)
    json.dump(old, open(sp, "w"), indent=1)
    quick = [t for t in tags if t.endswith("-q")]
    if len(quick) > 1:
        fig, ax = plt.subplots(figsize=(12, 4.4))
        w = 0.8 / len(quick)
        for k, t in enumerate(quick):
            segs = summary[t]["segments"]
            ax.bar([i + (k - len(quick) / 2 + 0.5) * w for i in range(6)], [segs[n]["clouds_ms"]["p99"] if n in segs else 0 for n in SEGS], w, label=t[:-2])
        for i in range(6):
            ax.hlines(BUDGET[i], i - 0.45, i + 0.45, colors="#c0392b", lw=1.5)
        ax.set_xticks(range(6))
        ax.set_xticklabels([n.replace(" ", "\n", 1) for n in SEGS], fontsize=8)
        ax.set_ylabel("clouds GPU ms p99 (quick mode, every 4th frame)")
        ax.set_title("S9: fallback configurations, p99 per segment; red = budget", fontsize=10)
        ax.legend(fontsize=8, ncol=4)
        ax.grid(alpha=0.3, axis="y")
        fig.tight_layout()
        fig.savefig(os.path.join(OUT, "chart-fallbacks.png"), dpi=100)
    for tag, s in summary.items():
        print(f"== {tag}: {s['full_clock_frames']}/{s['frames']} full-clock frames, median {s['clock_mhz_median_full']} MHz")
        for n, v in s["segments"].items():
            c = v["clouds_ms"]
            print(f"  {n:32s} p50 {c['p50']:.3f} p95 {c['p95']:.3f} p99 {c['p99']:.3f} max {c['max']:.3f}  "
                  f"(march p99 {v['march_p99']:.3f}, recon {v['recon_p99']:.3f}, comp {v['comp_p99']:.3f})  "
                  f"budget {v['budget']} {'PASS' if v['pass'] else 'FAIL'}  [{v['full_clock']}/{v['frames']}]")
    f = flicker()
    if f:
        json.dump(f, open(os.path.join(OUT, "summary-flicker.json"), "w"), indent=1)
        print(json.dumps(f, indent=1))


if __name__ == "__main__":
    main()
