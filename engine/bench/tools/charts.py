#!/usr/bin/env python3
"""Gallery charts from bench runs (matplotlib).

  python3 bench/tools/charts.py timeline out/<run_id> OUT.png [STARVED_RUN_DIR]
      per-frame GPU and CPU time over the run with the sampled graphics clock and
      power state underneath, plus frame-time histograms (p99 marked). With a second
      run directory (an idle-detect run), its starved frames are drawn alongside.
  python3 bench/tools/charts.py bands out/<run_id> OUT.png
      per-segment and per-band p50/p99 for every path of a full run.
  python3 bench/tools/charts.py runs out/scorecards.jsonl OUT.png
      scorecard history: GPU p50/p99 and busy fraction of every quick/full run with perf.
  python3 bench/tools/charts.py noise out/scorecards.jsonl out/compares.jsonl OUT.png QUICK FULL AA INJ
      before/after noise: per-run GPU p50 of repeated quick and full runs, then the
      effects and CIs of A/A and injected-regression compares (comma-separated run-id
      substrings select the runs).
  python3 bench/tools/charts.py compare out/compares.jsonl RUN_ID OUT.png
      one compare run: block medians of both arms over time, per-pair ratios, verdict.
  python3 bench/tools/charts.py contact out/<run_id> OUT.jpg [WIDTH]
      contact.ppm downscaled to a JPG for the gallery.
"""
import json
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
from PIL import Image  # noqa: E402


def load_lines(p):
    return [json.loads(line) for line in open(p) if line.strip()]


def pct(v, q):
    v = sorted(v)
    if not v:
        return float("nan")
    k = max(1, min(len(v), -int(-q * len(v) // 1)))
    return v[k - 1]


def timeline(run, out, starved=None):
    fr = load_lines(run + "/frames.jsonl")
    smp = load_lines(run + "/gpu_samples.jsonl")
    card = json.load(open(run + "/scorecard.json"))
    fig, ax = plt.subplots(2, 2, figsize=(12, 6.5), gridspec_kw={"height_ratios": [2, 1], "width_ratios": [3, 1]})
    t = [f["t_submit_s"] for f in fr]
    ax[0, 0].plot(t, [f["cpu_ms"] for f in fr], ".", ms=1.5, color="#c77c1e", label="CPU ms (update + record + submit)")
    ax[0, 0].plot(t, [f["gpu_ms"] for f in fr], ".", ms=1.5, color="#2b6cb0", label="GPU ms (frame, ballast excluded)")
    ax[0, 0].plot(t, [f["gpu_total_ms"] for f in fr], ".", ms=1, color="#9ab", label="GPU ms incl. ballast")
    if starved:
        sf = load_lines(starved + "/frames.jsonl")
        st = [f for f in sf if f["block"] != "starve0"][:300]
        if st:
            t0 = st[0]["t_submit_s"]
            off = max(t) + 0.5
            ax[0, 0].plot([off + f["t_submit_s"] - t0 for f in st], [f["gpu_ms"] for f in st], ".", ms=1.5, color="#c53030",
                          label="GPU ms, starved run (CPU sleeps 5 ms/frame)")
    ax[0, 0].axhline(10.0, color="k", lw=0.8, ls="--")
    ax[0, 0].text(t[0], 10.2, "10 ms gate", fontsize=8)
    ax[0, 0].set_yscale("log")
    ax[0, 0].set_ylabel("ms per frame")
    ax[0, 0].legend(fontsize=7, loc="upper left", markerscale=6)
    path = next(iter((card.get("perf") or {}).get("paths", {}) or {"?": None}))
    ax[0, 0].set_title(f"{card['bench']['mode']} --layer {card['task']['layer']}: {path} ({card['run_id'][:20]})", fontsize=9)
    # Clock underneath.
    ts = [s["t"] for s in smp]
    ax[1, 0].plot(ts, [s["gr_mhz"] for s in smp], color="#2f855a", lw=1)
    for s in smp:
        if s["pstate"] != "P0" or s["gr_mhz"] < 2500:
            ax[1, 0].axvspan(s["t"] - 0.05, s["t"] + 0.05, color="#c53030", alpha=0.25, lw=0)
    ax[1, 0].axhline(2500, color="k", lw=0.8, ls="--")
    ax[1, 0].set_ylabel("graphics clock MHz")
    ax[1, 0].set_xlabel("seconds since sampler start (blue band: measured frames; red: sample not P0 at >= 2,500 MHz)")
    xmax = max(ts[-1] if ts else 0, ax[0, 0].get_xlim()[1])
    ax[0, 0].set_xlim(0, xmax)
    ax[1, 0].set_xlim(0, xmax)
    for a in (ax[0, 0], ax[1, 0]):
        a.axvspan(min(t), max(t), color="#2b6cb0", alpha=0.06, lw=0)
    # Histograms.
    for key, col in (("gpu_ms", "#2b6cb0"), ("cpu_ms", "#c77c1e")):
        v = [f[key] for f in fr]
        ax[0, 1].hist(v, bins=80, color=col, alpha=0.6, label=f"{key} p99 {pct(v, .99):.2f}")
        ax[0, 1].axvline(pct(v, 0.99), color=col, lw=1)
    ax[0, 1].set_xscale("log")
    ax[0, 1].set_yscale("log")
    ax[0, 1].legend(fontsize=7)
    ax[0, 1].set_xlabel("ms")
    c = card["conditions"]
    txt = (f"clock_ok {c['clock'].get('clock_ok') if c['clock'] else None}\n"
           f"busy {c['gpu_busy_frac']}\nload {c['loadavg_1m']['start']:.0f} -> {c['loadavg_1m']['end']:.0f}"
           f" (cpu_valid {c['cpu_valid']})\ninvalid {card['invalid_reasons']}\nwall {card['bench']['wall_s']} s")
    ax[1, 1].axis("off")
    ax[1, 1].text(0, 0.5, txt, fontsize=8, va="center", family="monospace")
    fig.tight_layout()
    fig.savefig(out, dpi=90)


def bands(run, out):
    card = json.load(open(run + "/scorecard.json"))
    paths = card["perf"]["paths"]
    fig, axes = plt.subplots(1, len(paths), figsize=(6 * len(paths), 4), squeeze=False)
    for ax, (name, p) in zip(axes[0], paths.items()):
        groups = [(k, v) for k, v in p["segments"].items()] + [(k, v) for k, v in p["bands"].items()]
        labels = [k for k, _ in groups]
        x = range(len(groups))
        for off, (key, col) in enumerate((("gpu_ms", "#2b6cb0"), ("cpu_ms", "#c77c1e"))):
            ax.bar([i + off * 0.4 - 0.2 for i in x], [v[key]["p99"] for _, v in groups], 0.4, color=col, label=f"{key} p99")
            ax.plot([i + off * 0.4 - 0.2 for i in x], [v[key]["p50"] for _, v in groups], "k_", ms=12)
        ax.axhline(10.0, color="k", ls="--", lw=0.8)
        ax.set_xticks(list(x), labels, rotation=30, fontsize=8)
        ax.set_yscale("log")
        ax.set_ylabel("ms (bar p99, tick p50)")
        ax.set_title(f"{name} ({p['terrain_source']})", fontsize=9)
        ax.legend(fontsize=7)
    fig.tight_layout()
    fig.savefig(out, dpi=90)


def runs(path, out):
    cards = [c for c in load_lines(path) if c.get("perf") and c["bench"]["mode"] in ("quick", "full")]
    fig, ax = plt.subplots(2, 1, figsize=(12, 6), sharex=True, gridspec_kw={"height_ratios": [2, 1]})
    for i, c in enumerate(cards):
        b = c["conditions"].get("ballast_ms_target")
        col = {1.5: "#2b6cb0", 3.0: "#c77c1e"}.get(b, "#555")
        for name, p in c["perf"]["paths"].items():
            mk = "o" if name.startswith("stress") else "s"
            ax[0].plot(i, p["gpu_ms"]["p50"], mk, color=col, ms=5)
            ax[0].plot(i, p["gpu_ms"]["p99"], mk, color=col, ms=5, mfc="none")
        busy = c["conditions"]["gpu_busy_frac"]
        ax[1].plot([i] * len(busy), busy, "_", color=col, ms=10)
        if c["invalid_reasons"]:
            ax[0].annotate(",".join(c["invalid_reasons"]), (i, 0.5), rotation=90, fontsize=6, color="#c53030")
    ax[0].set_ylabel("GPU ms (filled p50, open p99)")
    ax[0].set_title("bench scorecards, stress (circles) and dive (squares); blue ballast 1.5 ms, orange 3.0 ms", fontsize=9)
    ax[0].set_ylim(0, None)
    ax[1].axhline(0.9, color="#c53030", lw=0.8, ls="--")
    ax[1].set_ylabel("GPU busy per block")
    ax[1].set_xlabel("run (oldest first)")
    fig.tight_layout()
    fig.savefig(out, dpi=90)


def _match(run_id, prefixes):
    return any(p in run_id for p in prefixes)


def noise(scorecards, compares, out, quick_ids, full_ids, aa_ids, inj_ids):
    """Before: per-run stress GPU p50 of repeated quick and full runs (relative to their
    median). After: A/A and injected-regression `bench compare` effects with 95% CIs."""
    cards = load_lines(scorecards)
    cmps = load_lines(compares)
    fig, ax = plt.subplots(1, 2, figsize=(13, 4.8), gridspec_kw={"width_ratios": [1, 1.6]})
    for x, (label, ids, col) in enumerate((("quick (2 x 1,000 frames)", quick_ids, "#c77c1e"), ("full (stress segment)", full_ids, "#2b6cb0"))):
        v, ok = [], []
        for c in cards:
            if c["bench"]["mode"] in ("quick", "full") and c.get("perf") and _match(c["run_id"], ids):
                s = c["perf"]["paths"]["stress-1000mph-100m"]
                v.append(s["segments"].get("stress", s)["gpu_ms"]["p50"])
                # Filled: clocks fine (other agents' GPU work may still have overlapped).
                ok.append("clock_not_ok" not in c["invalid_reasons"] and "clock_never_warm" not in c["invalid_reasons"])
        if not v:
            continue
        m = sorted(v)[len(v) // 2]
        rel = [100 * (a / m - 1) for a in v]
        for i, (r, k) in enumerate(zip(rel, ok)):
            ax[0].plot(x + 0.04 * (i - len(v) / 2), r, "o", color=col, ms=6, mfc=col if k else "none")
        ax[0].text(x + 0.25, max(rel) - 0.5, f"{len(v)} runs\nspread {max(rel) - min(rel):.1f}%", ha="left", va="top", fontsize=8)
    ax[0].set_xticks([0, 1], ["quick", "full"])
    ax[0].axhline(0, color="k", lw=0.6)
    ax[0].set_xlim(-0.6, 1.6)
    ax[0].set_ylabel("run GPU p50 vs median of runs (%)")
    ax[0].set_title("before: separate runs of the same build (open: clock not ok)", fontsize=9)
    rows = [(c, "A/A") for c in cmps if _match(c["run_id"], aa_ids)] + [(c, "inj") for c in cmps if _match(c["run_id"], inj_ids)]
    for i, (c, kind) in enumerate(rows):
        m = c["metrics"]["gpu_ms p50"]
        e, lo, hi = 100 * m["effect"], 100 * m["ci95"][0], 100 * m["ci95"][1]
        col = {"worse": "#c53030", "better": "#2f855a", "same": "#2b6cb0"}.get(c["verdict"], "#888")
        ax[1].errorbar(i, e, yerr=[[e - lo], [hi - e]], fmt="o", color=col, ms=4, capsize=2)
    # The shipped threshold (the latest run's); earlier runs may have used another.
    thr = 100 * rows[-1][0]["metrics"]["gpu_ms p50"]["threshold"] if rows else 2.0
    ax[1].axhspan(-thr, thr, color="#2b6cb0", alpha=0.08)
    ax[1].axhline(0, color="k", lw=0.6)
    n_aa = sum(1 for _, k in rows if k == "A/A")
    if 0 < n_aa < len(rows):
        ax[1].axvline(n_aa - 0.5, color="k", lw=0.6, ls=":")
        ax[1].set_yscale("symlog", linthresh=2)
    ax[1].set_xlabel(f"compare run: {n_aa} A/A (same build twice), then {len(rows) - n_aa} with an injected 0.3 ms pass in B")
    ax[1].set_ylabel("GPU p50 effect B vs A (%), 95% CI")
    ax[1].set_title("after: bench compare (blue same, red worse, grey unknown; band = threshold)", fontsize=9)
    fig.tight_layout()
    fig.savefig(out, dpi=90)


def compare(compares, run_prefix, out):
    """One `bench compare` run: per-block GPU median of each arm in time order, and the
    per-pair ratio with the effect and its CI."""
    c = [x for x in load_lines(compares) if run_prefix in x["run_id"]][-1]
    fig, ax = plt.subplots(1, 2, figsize=(13, 4.5), gridspec_kw={"width_ratios": [2, 1]})
    for i, (lab, col) in enumerate((("A", "#2b6cb0"), ("B", "#c53030"))):
        t = [p[i]["t"][0] for p in c["pairs"]]
        g = [p[i]["gpu_p50"] for p in c["pairs"]]
        ax[0].plot(t, g, "o-", color=col, ms=5, lw=0.8, label=f"{lab}: {c['arms'][i]['spec']}")
        ax2 = ax[0]
        clk = [p[i]["gr_mhz_p50"] for p in c["pairs"]]
        for tt, gg, kk in zip(t, g, clk):
            ax2.annotate(f"{kk:.0f}", (tt, gg), fontsize=5, color="#555", xytext=(0, 4), textcoords="offset points", ha="center")
    ax[0].set_xlabel("seconds since start (labels: graphics clock MHz per block)")
    ax[0].set_ylabel("block median GPU ms")
    ax[0].legend(fontsize=7)
    d = c["design"]
    ax[0].set_title(f"bench compare, {d['pairs']} pairs x {d['frames_per_block']} frames, order AB/BA alternating", fontsize=9)
    r = [100 * (p[1]["gpu_p50"] / p[0]["gpu_p50"] - 1) for p in c["pairs"]]
    ax[1].plot(range(len(r)), r, "o", color="#555")
    m = c["metrics"]["gpu_ms p50"]
    e, lo, hi = 100 * m["effect"], 100 * m["ci95"][0], 100 * m["ci95"][1]
    ax[1].axhspan(lo, hi, color="#c53030", alpha=0.15)
    ax[1].axhline(e, color="#c53030")
    ax[1].axhline(0, color="k", lw=0.6)
    ax[1].set_xlabel("pair")
    ax[1].set_ylabel("B / A - 1 (%)")
    ax[1].set_title(f"effect {e:+.2f}% [{lo:+.2f}, {hi:+.2f}], p(WSR) {m['p_wsr']:.4f}: {c['verdict']}", fontsize=9)
    fig.tight_layout()
    fig.savefig(out, dpi=90)


def contact(run, out, width=1800):
    im = Image.open(run + "/contact.ppm")
    h = int(im.height * width / im.width)
    im.resize((width, h), Image.LANCZOS).save(out, quality=82)


if __name__ == "__main__":
    cmd = sys.argv[1]
    if cmd == "timeline":
        timeline(sys.argv[2], sys.argv[3], sys.argv[4] if len(sys.argv) > 4 else None)
    elif cmd == "bands":
        bands(sys.argv[2], sys.argv[3])
    elif cmd == "runs":
        runs(sys.argv[2], sys.argv[3])
    elif cmd == "noise":
        # noise SCORECARDS COMPARES OUT QUICK_IDS FULL_IDS AA_IDS INJ_IDS (comma-separated run-id substrings)
        a = sys.argv
        noise(a[2], a[3], a[4], *[x.split(",") if x else [] for x in a[5:9]])
    elif cmd == "compare":
        compare(sys.argv[2], sys.argv[3], sys.argv[4])
    elif cmd == "contact":
        contact(sys.argv[2], sys.argv[3], int(sys.argv[4]) if len(sys.argv) > 4 else 1800)
