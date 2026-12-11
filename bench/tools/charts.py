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
    elif cmd == "contact":
        contact(sys.argv[2], sys.argv[3], int(sys.argv[4]) if len(sys.argv) > 4 else 1800)
