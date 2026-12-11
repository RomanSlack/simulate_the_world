#!/usr/bin/env python3
"""S8b: score, shimmer and cost over the climb attempts, from experiments.jsonl.
Usage: make_charts.py <out.png>"""
import json, os, sys

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt

HERE = os.path.dirname(os.path.abspath(__file__))


def main():
    rows = [json.loads(l) for l in open(os.path.join(HERE, "experiments.jsonl")) if l.strip()]
    fig, axs = plt.subplots(1, 3, figsize=(15, 4.6))
    panels = [
        ("realism", ["score", "I", "I_sem", "I_lm"], "score (0-1, higher is better)"),
        ("shimmer", ["shimmer_1080p_mean"], "temporal 2nd-difference RMS, 1080p (lower is better)"),
        ("cost", ["main_ms_p99"], "main pass p99, ms, 1080p full clock (lower is better)"),
    ]
    colors = {"score": "#222", "I": "#2a6f97", "I_sem": "#7fb3d5", "I_lm": "#b5651d", "shimmer_1080p_mean": "#2a6f97", "main_ms_p99": "#2a6f97"}
    for ax, (title, keys, ylab) in zip(axs, panels):
        for k in keys:
            xs, ys, kept = [], [], []
            for i, r in enumerate(rows):
                sa = r.get("scores_after", {})
                if k in sa and isinstance(sa[k], (int, float)):
                    xs.append(i)
                    ys.append(sa[k])
                    kept.append(str(r.get("verdict", "")).startswith(("kept", "baseline")))
            if not xs:
                continue
            ax.plot(xs, ys, "-", color=colors[k], lw=1, alpha=0.5)
            ax.scatter([x for x, kp in zip(xs, kept) if kp], [y for y, kp in zip(ys, kept) if kp], color=colors[k], s=22, label=k + " (kept)")
            ax.scatter([x for x, kp in zip(xs, kept) if not kp], [y for y, kp in zip(ys, kept) if not kp], facecolor="white", edgecolor=colors[k], s=26, label=k + " (reverted or switch only)")
        if title == "shimmer":
            ax.axhline(9.015 / 5, color="#c0392b", ls="--", lw=1)
            ax.text(0, 9.015 / 5 + 0.15, "target: baseline / 5", color="#c0392b", fontsize=8)
        if title == "cost":
            ax.axhline(3.0, color="#c0392b", ls="--", lw=1)
            ax.text(0, 3.1, "target 3 ms", color="#c0392b", fontsize=8)
        ax.set_xticks(range(len(rows)))
        ax.set_xticklabels([r["id"].split(" ")[0] for r in rows], rotation=70, fontsize=7)
        ax.set_title(f"S8b {title} over attempts", fontsize=10)
        ax.set_ylabel(ylab, fontsize=8)
        ax.grid(alpha=0.3)
        ax.legend(fontsize=7)
    fig.tight_layout()
    fig.savefig(sys.argv[1], dpi=100)
    print(sys.argv[1])


if __name__ == "__main__":
    main()
