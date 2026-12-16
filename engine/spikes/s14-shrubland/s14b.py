#!/usr/bin/env python3
"""S14b analysis: L2 goniometer vs L1 and L0 (R luma over the ADR grid, hotspot ring R and J),
and band summaries. Usage: python3 s14b.py gonio DIR [DIR2 ...] | bands DIR [DIR2 ...]
Each DIR holds gonio-quick.json / gonio.json and bands-quick.json / bands.json."""
import json, os, sys


def load(d, name):
    for f in (name + ".json", name + "-quick.json"):
        p = os.path.join(d, f)
        if os.path.exists(p):
            return json.load(open(p)), f
    return None, None


def gonio(d, lvl=os.environ.get("LVL", "L2")):
    g, f = load(d, "gonio")
    out = {}
    for com, levels in g.items():
        if lvl not in levels:
            continue
        for refl in ("L1", "L0"):
            if refl not in levels:
                continue
            ref = {(r["sun"], r["view"], r["az"], r["tag"]): r for r in levels[refl]}
            grid, ringR, ringJ, peak = [], [], [], []
            for r in levels[lvl]:
                k = (r["sun"], r["view"], r["az"], r["tag"])
                if k not in ref:
                    continue
                q = ref[k]
                e = r["R_luma"] / q["R_luma"] - 1
                if r["tag"] == "grid":
                    grid.append((e, r["sun"], r["view"], r["az"]))
                else:
                    ringR.append(e)
                    if q["J"] > 1e-4:
                        ringJ.append(r["J"] / q["J"] - 1)
                    if r["tag"] == "ring0":
                        peak.append((r["sun"], e, r["J"] / max(q["J"], 1e-9) - 1, q["J"]))
            mean = sum(abs(x[0]) for x in grid) / max(len(grid), 1)
            worst = max(grid, key=lambda x: abs(x[0])) if grid else None
            out[(com, refl)] = dict(mean=mean, worst=worst, ringR=(min(ringR), max(ringR)) if ringR else None, ringJ=(min(ringJ), max(ringJ)) if ringJ else None, peak=peak)
            print(f"{com:5s} {lvl} vs {refl}: R mean {100*mean:5.1f}%  worst {100*worst[0]:+6.1f}% (sun {worst[1]}, view {worst[2]}, az {worst[3]})", end="")
            if ringR:
                print(f"  ring R {100*min(ringR):+.1f}..{100*max(ringR):+.1f}%  J {100*min(ringJ):+.1f}..{100*max(ringJ):+.1f}%" if ringJ else "")
            pk = "  ".join(f"sun{s:.0f}: R {100*e:+.1f}% J {100*j:+.1f}% (J ref {jr:.4f})" for s, e, j, jr in peak)
            print(f"      hotspot peak: {pk}")
    return out


def ring_curves(d, com, levels=("L0", "L1", "L2")):
    g, _ = load(d, "gonio")
    res = {}
    for lv in levels:
        if lv not in g[com]:
            continue
        rows = [r for r in g[com][lv] if r["tag"].startswith("ring")]
        res[lv] = sorted((r["sun"], r["view"] - r["sun"], r["R_luma"], r["J"]) for r in rows)
    return res


def bands(d):
    b, f = load(d, "bands")
    for r in sorted(b, key=lambda r: (r["target"], r["sun"], r["dist"])):
        if "all" not in r:
            continue
        a = r["all"]
        regs = " ".join(f"{k}:{v['mean_diff']:+.2f}" for k, v in r["regions"].items() if v.get("n", 0) > 0)
        print(f"{r['target']:4s} {r['sun']:4s} {r['dist']:6.0f} m: mean {a['mean_diff']:+.2f} abs {a['mean_abs']:.2f} contrast {a['contrast_ratio']:.3f}   {regs}")


if __name__ == "__main__":
    cmd = sys.argv[1]
    for d in sys.argv[2:]:
        print("==", d)
        if cmd == "gonio":
            gonio(d)
        elif cmd == "bands":
            bands(d)
        elif cmd == "grid":
            g, _ = load(d, "gonio")
            for com in ("sage", "oak"):
                if "L2" not in g.get(com, {}):
                    continue
                L1 = {(r["sun"], r["view"], r["az"], r["tag"]): r for r in g[com]["L1"]}
                for r in g[com]["L2"]:
                    if r["tag"] != "grid":
                        continue
                    q = L1[(r["sun"], r["view"], r["az"], r["tag"])]
                    print(f"  {com} sun {r['sun']:.0f} view {r['view']:.0f} az {r['az']:.0f}: R {100*(r['R_luma']/q['R_luma']-1):+6.1f}%  C L2 {r['C']:.3f} L1 {q['C']:.3f}  J L2 {r['J']:.4f} L1 {q['J']:.4f}")
        elif cmd == "ring":
            for com in ("sage", "oak"):
                for lv, rows in ring_curves(d, com).items():
                    print(com, lv, " ".join(f"{s:.0f}/{o:+.0f}:{R:.4f}/{J:.4f}" for s, o, R, J in rows))
