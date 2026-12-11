#!/usr/bin/env python3
"""S14 analysis: timing (joined with the nvidia-smi power-state log, full-clock frames only),
goniometer errors per level vs L0 (ADR 0010 gates), band and handoff tables, charts.

Usage: python3 analyze.py [timing TAG] [gonio [quick]] [bands [quick]] [handoff [quick]]
Writes out/s14/summary-*.json and chart-*.png.
"""
import bisect, datetime, json, math, os, statistics, sys

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt

OUT = os.environ.get("S14_OUT", os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../out/s14"))
FULL_CLOCK_MHZ = 2400
BANDS = [10000, 2000, 300, 50, 5, 0.3]


def pct(v, q):
    s = sorted(v)
    return s[round((len(s) - 1) * q)] if s else float("nan")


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
            rows.append((t, p[1], float(p[2].split()[0]), p[4] if len(p) > 4 else ""))
        except ValueError:
            pass
    return rows


def band_of(d):
    return min(BANDS, key=lambda b: abs(math.log(d / b)))


def timing(tag):
    rows = [json.loads(l) for l in open(os.path.join(OUT, f"bench-{tag}.jsonl"))]
    ps = load_pstate(os.path.join(OUT, f"pstate-{tag}.csv"))
    pt = [r[0] for r in ps]
    for f in rows:
        f["pstate"], f["clock"] = "?", 0.0
        if ps:
            i = min(bisect.bisect_left(pt, f["wall_ms"]), len(ps) - 1)
            j = max(i - 1, 0)
            k = i if abs(pt[i] - f["wall_ms"]) < abs(pt[j] - f["wall_ms"]) else j
            f["pstate"], f["clock"] = ps[k][1], ps[k][2]
    ok = [f for f in rows if f["pstate"] == "P0" and f["clock"] >= FULL_CLOCK_MHZ]
    summ = {"frames": len(rows), "full_clock": len(ok), "clock_median": statistics.median([f["clock"] for f in ok]) if ok else 0, "bands": {}}
    for est in ["primary", "direct", "path"]:
        for b in BANDS:
            sel = [f["ms"] for f in ok if f["est"] == est and band_of(f["dist"]) == b]
            if sel:
                summ["bands"][f"{est} {b} m"] = {"n": len(sel), "p50": pct(sel, .5), "p99": pct(sel, .99), "max": max(sel)}
        sel = [f["ms"] for f in ok if f["est"] == est]
        if sel:
            summ[f"{est} overall"] = {"p50": pct(sel, .5), "p99": pct(sel, .99), "max": max(sel)}
            worst = max((f for f in ok if f["est"] == est), key=lambda f: f["ms"])
            summ[f"{est} worst"] = {k: worst[k] for k in ["target", "sun", "dist", "ms", "plants"]}
    json.dump(summ, open(os.path.join(OUT, f"summary-timing-{tag}.json"), "w"), indent=1)
    fig, ax = plt.subplots(figsize=(9, 4.6))
    for est, col in [("primary", "#6a994e"), ("direct", "#2a6f97"), ("path", "#c0392b")]:
        for tgt, mk in [("sage", "o"), ("oak", "^")]:
            fs = [f for f in ok if f["est"] == est and f["target"] == tgt]
            ax.scatter([f["dist"] for f in fs], [f["ms"] for f in fs], s=6, marker=mk, color=col, alpha=.5, label=f"{est}, {tgt} target")
    ax.axhline(1.0, color="k", lw=.8, ls="--")
    ax.text(0.35, 1.05, "1.0 ms (trees-conifer slice, for scale)", fontsize=8)
    ax.set_xscale("log"); ax.set_yscale("log")
    ax.set_xlabel("camera distance to target (m)"); ax.set_ylabel("GPU ms, 1920x1080, 1 spp")
    ax.set_title(f"S14 shrub pass GPU time along the approach ({len(ok)}/{len(rows)} frames at full clock)")
    ax.invert_xaxis(); ax.legend(fontsize=7, markerscale=2); ax.grid(alpha=.3, which="both")
    fig.tight_layout(); fig.savefig(os.path.join(OUT, f"chart-timing-{tag}.png"), dpi=110)
    print(json.dumps(summ, indent=1))


def gonio(quick):
    g = json.load(open(os.path.join(OUT, "gonio-quick.json" if quick else "gonio.json")))
    summ = {}
    fig, axs = plt.subplots(1, 2, figsize=(12, 4.4))
    for ci, (com, levels) in enumerate(g.items()):
        ref = levels["L0"]
        s = {}
        for lv, rows in levels.items():
            if lv == "L0":
                continue
            rel = [(r["R_luma"] - q["R_luma"]) / q["R_luma"] for r, q in zip(rows, ref)]
            grid = [x for x, q in zip(rel, ref) if q["tag"] == "grid"]
            geo = lv != "L3"  # L3 is a surface material: C, T, J are carried from the L2 bake
            dc = [abs(r["C"] - q["C"]) for r, q in zip(rows, ref) if q["tag"] == "grid"] if geo else [0.0]
            dcr = [abs(r["C"] - q["C"]) / max(q["C"], 1e-3) for r, q in zip(rows, ref) if q["tag"] == "grid"] if geo else [0.0]
            cgate = [a <= 0.01 or b <= 0.05 for a, b in zip(dc, dcr)]
            # T(sun) = 1 - C at ring0 (view = sun direction); J at the hotspot = J at ring0
            t_err, j_err, hw = [], [], []
            for sz in sorted(set(r["sun"] for r in ref)):
                r0 = [r for r in rows if r["sun"] == sz and r["tag"] == "ring0"]
                q0 = [q for q in ref if q["sun"] == sz and q["tag"] == "ring0"]
                if r0 and q0 and geo:
                    t_err.append(abs((1 - r0[0]["C"]) - (1 - q0[0]["C"])))
                    j_err.append((r0[0]["J"] - q0[0]["J"]) / max(q0[0]["J"], 1e-4))
                def half_width(rr):
                    ring = sorted([(float(x["tag"][4:]), x["R_luma"]) for x in rr if x["sun"] == sz and x["tag"].startswith("ring") and float(x["tag"][4:]) >= 0])
                    if len(ring) < 3:
                        return None
                    peak, base = ring[0][1], ring[-1][1]
                    half = base + 0.5 * (peak - base)
                    for (o0, v0), (o1, v1) in zip(ring, ring[1:]):
                        if v1 <= half <= v0 and v0 != v1:
                            return o0 + (v0 - half) / (v0 - v1) * (o1 - o0)
                    return None
                a, b = half_width(rows), half_width(ref)
                if a is not None and b:
                    hw.append((a - b) / b)
            s[lv] = {
                "R_rel_mean_abs": statistics.mean(abs(x) for x in grid), "R_rel_worst": max(grid, key=abs),
                "R_rel_mean_signed": statistics.mean(grid),
                "C_abs_max": max(dc), "C_gate_pass_frac": sum(cgate) / len(cgate),
                "T_abs_max": max(t_err) if t_err else None,
                "J_hot_rel": j_err, "hotspot_halfwidth_rel": hw,
                "gate_R": statistics.mean(abs(x) for x in grid) <= 0.03 and max(abs(x) for x in grid) <= 0.08,
            }
        summ[com] = s
        ax = axs[ci]
        for lv, col in zip(levels, ["k", "#2a6f97", "#c0392b", "#6a994e"]):
            for sz in sorted(set(r["sun"] for r in ref)):
                ring = sorted([(float(x["tag"][4:]), x["R_luma"]) for x in levels[lv] if x["sun"] == sz and x["tag"].startswith("ring")])
                ax.plot([o for o, _ in ring], [v for _, v in ring], color=col, lw=1, alpha=.8, label=f"{lv}" if sz == ref[0]["sun"] else None)
        ax.set_title(f"{com}: R (luma) along the principal plane, hotspot at 0")
        ax.set_xlabel("view zenith minus sun zenith (deg)"); ax.set_ylabel("BRF (luma)"); ax.legend(fontsize=8); ax.grid(alpha=.3)
    fig.tight_layout(); fig.savefig(os.path.join(OUT, "chart-gonio.png"), dpi=110)
    json.dump(summ, open(os.path.join(OUT, "summary-gonio.json"), "w"), indent=1)
    print(json.dumps(summ, indent=1))


def bands(quick):
    b = json.load(open(os.path.join(OUT, "bands-quick.json" if quick else "bands.json")))
    for r in b:
        if "all" not in r:
            continue
        a = r["all"]
        print(f'{r["target"]:5} {r["sun"]:5} {r["dist"]:>7} m  all: mean {a["mean_diff"]:+.2f}  |d| {a["mean_abs"]:.2f}  p95 {a["p95_abs"]:.2f}  contrast {a["contrast_ratio"]:.3f}')
        for k, v in r["regions"].items():
            if v.get("n", 0) > 0:
                print(f'      {k:12} n {v["n"]:5}  mean {v["mean_diff"]:+.2f}  |d| {v["mean_abs"]:.2f}  p95 {v["p95_abs"]:.2f}  contrast {v["contrast_ratio"]:.3f}  luma {v["luma_ref"]:.1f}')


def handoff(quick):
    h = json.load(open(os.path.join(OUT, "handoff-quick.json" if quick else "handoff.json")))
    for r in h:
        s = r["step"]
        print(f'{r["target"]:5} {r["sun"]:5} {r["pair"]:6} at {r["dist"]:7.1f} m: step {s.get("mean_diff", float("nan")):+.2f} lv (|d| {s.get("mean_abs", 0):.2f}, p95 {s.get("p95_abs", 0):.2f}, contrast {s.get("contrast_ratio", 0):.3f}, n {s.get("n")}); pop {r["pop_frac"]:.2e} (noise floor {r["noise_floor_frac"]:.2e}), block p99 {r["pop_block_p99"]:.2f}')


if __name__ == "__main__":
    a = sys.argv[1:]
    q = "quick" in a
    if "timing" in a:
        timing(a[a.index("timing") + 1])
    if "gonio" in a:
        gonio(q)
    if "bands" in a:
        bands(q)
    if "handoff" in a:
        handoff(q)
