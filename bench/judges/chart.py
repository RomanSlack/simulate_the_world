#!/usr/bin/env python3
"""Metric agreement chart from calibrate.py analyze output (results/summary.json)."""
import argparse
import json
import os

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402

ROWS = [  # (key in summary, label, family)
    ("fr_ssim", "1-SSIM", "full-ref"), ("fr_ms_ssim", "1-MS-SSIM", "full-ref"),
    ("fr_lpips_alex", "LPIPS alex", "full-ref"), ("fr_lpips_vgg", "LPIPS vgg", "full-ref"),
    ("fr_dists", "DISTS", "full-ref"), ("fr_flip", "FLIP", "full-ref"),
    ("nr_brisque", "BRISQUE", "no-ref IQA"), ("nr_niqe", "NIQE", "no-ref IQA"), ("nr_musiq", "MUSIQ", "no-ref IQA"),
    ("nr_clipiqa", "CLIP-IQA", "no-ref IQA"), ("nr_topiq_nr", "TOPIQ-NR", "no-ref IQA"),
    ("stats_z", "image stats z", "per-image vs photo set"), ("psd_slope_err", "PSD slope error", "per-image vs photo set"),
    ("knn_clip", "kNN CLIP", "per-image vs photo set"), ("knn_dino", "kNN DINOv2", "per-image vs photo set"),
    ("knn_siglip", "kNN SigLIP", "per-image vs photo set"), ("knn_inception", "kNN Inception", "per-image vs photo set"),
    ("probe_dino", "probe DINOv2 (C2ST)", "per-image vs photo set"), ("probe_clip", "probe CLIP (C2ST)", "per-image vs photo set"),
    ("set_cmmd_clip", "CMMD (CLIP)", "set"), ("set_kid_dino", "KID DINOv2", "set"),
    ("set_kid_siglip", "KID SigLIP", "set"), ("set_kid_inception", "KID Inception", "set"),
    ("set_stats_meanz", "stats mean-z", "set"),
]
COLS = [("degraded", "degradation\nladders\n(tau / rho)"),
        ("render", "judge-confirmed\nrender steps\n(img: 2p-1;\nset: sigma/3)"),
        ("auc", "real vs render\nAUC (0.5 = chance,\nmapped to -1..1)"), ("game", "PGD CLIP+DINO\ngap closed\n(lower = safer)")]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default="/data/stw/bench/judges/calib")
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    s = json.load(open(os.path.join(a.root, "results", "summary.json")))
    M, cost = s["metrics"], s.get("cost_ms_per_image", {})
    rows = [r for r in ROWS if r[0] in M]
    val = np.full((len(rows), len(COLS)), np.nan)
    for i, (k, _, _) in enumerate(rows):
        m = M[k]
        val[i, 0] = m.get("tau_degraded_mean", m.get("rho_degraded_mean", np.nan))
        if "step_q4_over_q3" in m:  # q4 over q3 and q2 over q1, the steps the blind VLM confirmed
            val[i, 1] = m["step_q4_over_q3"] + m["step_q2_over_q1"] - 1
        elif m.get("q3_to_q4_over_noise") is not None:
            val[i, 1] = m["q3_to_q4_over_noise"] / 3
        if "auc_real_vs_render" in m:
            val[i, 2] = 2 * m["auc_real_vs_render"] - 1
        g = m.get("game_pgd_clipdino")
        if g is not None:
            val[i, 3] = g
    fig, (ax, bx) = plt.subplots(1, 2, figsize=(11, 8.5), gridspec_kw={"width_ratios": [3.2, 1.3]}, dpi=100)
    cmap = plt.get_cmap("RdBu").copy()
    cmap.set_bad("#e8e8e8")
    colour = val.copy()
    colour[:, 3] = -val[:, 3]  # gaming: closing the gap is bad, so it is drawn red
    ax.imshow(np.ma.masked_invalid(np.clip(colour, -1, 1)), cmap=cmap, vmin=-1, vmax=1, aspect="auto")
    for i in range(len(rows)):
        for j in range(len(COLS)):
            if np.isfinite(val[i, j]):
                ax.text(j, i, f"{val[i, j]:+.2f}", ha="center", va="center", fontsize=8.5,
                        color="white" if abs(colour[i, j]) > 0.6 else "black")
            else:
                ax.text(j, i, "n/a", ha="center", va="center", fontsize=7, color="#888")
    ax.set_xticks(range(len(COLS)), [c[1] for c in COLS], fontsize=8)
    ax.xaxis.tick_top()
    ax.set_yticks(range(len(rows)), [f"{r[1]}  [{r[2]}]" for r in rows], fontsize=8)
    for i in range(1, len(rows)):
        if rows[i][2] != rows[i - 1][2]:
            ax.axhline(i - 0.5, color="k", lw=0.8)
    ax.set_title("Agreement with known realism order (+1 = perfect; blue good, red bad)\n"
                 "last column: fraction of the q3-to-photo gap 'closed' by a 4/255 PGD attack (red = gameable)",
                 fontsize=9, pad=70)
    def cost_key(k):
        if k.startswith("fr_"):
            return k
        if k.startswith("nr_"):
            return k[3:]
        if k.startswith(("stats", "psd", "set_stats")):
            return "stats"
        return k.split("_")[-1]  # knn_dino, probe_clip, set_cmmd_clip, set_kid_siglip -> backbone
    ck = [cost.get(cost_key(r[0]), np.nan) for r in rows]
    bx.barh(range(len(rows)), ck, color=["#4477aa" if "set" in r[2] or "photo set" in r[2] else "#aa7744" for r in rows])
    bx.set_xscale("log")
    bx.set_ylim(len(rows) - 0.5, -0.5)
    bx.set_yticks([])
    bx.set_xlabel("ms per 768x512 image, upper bound\n(4070 SUPER shared, CPU loaded;\nembedding shared by kNN, probe, set)", fontsize=7.5)
    bx.set_title("cost", fontsize=9, pad=70)
    for i, c in enumerate(ck):
        if np.isfinite(c):
            bx.text(c * 1.1, i, f"{c:.1f}", va="center", fontsize=7)
    fig.text(0.01, 0.005, f"calibration: {s['n_real']} CC/PD Wasatch photos (ref half {s['n_A']}, test half {s['n_B']}), "
             "7 degradation ladders x 3 levels, 32 DEM renders x 4 quality levels; bench/judges, research 06",
             fontsize=7, color="#555")
    fig.tight_layout()
    fig.savefig(a.out, dpi=100)
    print("wrote", a.out, os.path.getsize(a.out) // 1024, "KB")


if __name__ == "__main__":
    main()
