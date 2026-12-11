"""S10b speed step: quality side of one experiment, plus the experiments.jsonl line.

For renderer options ARGS (e.g. --opt 3):
  1. score views (4 per site, 1024x576) under the shared GPU lock, scored on the
     dev and held-out splits (py/score.py);
  2. consistency (tail 3, 512x288, 9 descent distances) per site: mean |bias| and
     worst |bias| over 10 m to 3 cm, mean block p95 (S10 README method);
  3. timing from out/s10/profile_<site>_<TAG>.json (written by ./prof.sh TAG under
     the exclusive lock): per site the 960x540 single-pass ms at 9 descent
     distances, mean and max, and the per-pass split;
  4. appends one line to experiments.jsonl with the given verdict.

Usage (from spikes/s10-ground-surface):
  python3 -I py/speed_step.py TAG "hypothesis" --verdict keep|revert|baseline [--skip-quality] [-- renderer args]
"""

import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
SPIKE = os.path.dirname(HERE)
REPO = os.path.abspath(os.path.join(SPIKE, "..", ".."))
BIN = os.environ.get("S10_BIN", "/data/stw/cargo-target/ground2/release/s10-ground-surface")
LOG = os.path.join(SPIKE, "experiments.jsonl")
OUT = os.path.join(REPO, "out", "s10")
SITES = ["talus", "oak", "fan"]
LOCK = os.path.join(REPO, "tools", "gpu-lock")


def quality(tag, extra, cons_on=True):
    for site in SITES:
        subprocess.run([LOCK, "--shared", BIN, "views", "--site", site, "--tag", tag, "--w", "1024", "--h", "576", *extra],
                       cwd=SPIKE, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    sc = {}
    for split in ["dev", "heldout"]:
        subprocess.run([sys.executable, "-I", os.path.join(HERE, "score.py"), "--tag", tag, "--split", split], check=True,
                       stdout=subprocess.DEVNULL)
        sc[split] = json.load(open(os.path.join(OUT, f"score_{tag}_{split}.json")))
    cons = {}
    for site in (SITES if cons_on else []):
        subprocess.run([LOCK, "--shared", BIN, "consistency", "--site", site, "--tail", "3", "--w", "512", "--h", "288",
                        "--tag", f"{tag}-tail3", *extra], cwd=SPIKE, check=True, stdout=subprocess.DEVNULL,
                       stderr=subprocess.DEVNULL)
        cons[site] = json.load(open(os.path.join(OUT, f"consistency_{site}_{tag}-tail3.json")))["rows"]
        # self-consistency: the same renderer (same options) at 4x resolution as reference
        subprocess.run([LOCK, "--shared", BIN, "consistency", "--site", site, "--tail", "3", "--w", "512", "--h", "288",
                        "--refres", "4", "--tag", f"{tag}-self3", *extra], cwd=SPIKE, check=True, stdout=subprocess.DEVNULL,
                       stderr=subprocess.DEVNULL)
        cons[site + "-self"] = json.load(open(os.path.join(OUT, f"consistency_{site}_{tag}-self3.json")))["rows"]
    # image difference to the S10 renderer (views of tag p00-base, opt 0): 8-bit luma
    import numpy as np
    from PIL import Image
    diffs = []
    for site in SITES:
        for v in ["near", "near2", "close", "close2"]:
            a = os.path.join(OUT, "views", tag, f"{site}_{v}.png")
            r = os.path.join(OUT, "views", "p00-base", f"{site}_{v}.png")
            if os.path.exists(a) and os.path.exists(r) and tag != "p00-base":
                la = np.asarray(Image.open(a).convert("L")).astype(float)
                lr = np.asarray(Image.open(r).convert("L")).astype(float)
                diffs.append(np.abs(la - lr))
    imgdiff = None
    if diffs:
        d = np.stack(diffs)
        mse = float((d ** 2).mean())
        imgdiff = {"mean_abs_luma": round(float(d.mean()), 3), "psnr_db": round(10 * np.log10(255.0 ** 2 / max(mse, 1e-9)), 2),
                   "frac_px_over_8": round(float((d > 8).mean()), 5)}
    res = {
        "realism_dev": round(sc["dev"]["realism_score"], 4),
        "realism_heldout": round(sc["heldout"]["realism_score"], 4),
        "mean_D_dev": round(sc["dev"]["mean_D"], 4),
        "D_heldout": {k: round(v["D"], 3) for k, v in sc["heldout"]["sites"].items()},
        "img_diff_vs_base": imgdiff,
    }
    if not cons_on:
        return res
    b = [abs(r["bias"]) for s in SITES for r in cons[s][:6]]
    p = [r["abs_p95"] for s in SITES for r in cons[s][:6]]
    bs = [abs(r["bias"]) for s in SITES for r in cons[s + "-self"][:6]]
    ps = [r["abs_p95"] for s in SITES for r in cons[s + "-self"][:6]]
    res.update({"cons_self_mean_abs_bias": round(sum(bs) / len(bs), 3), "cons_self_worst_abs_bias": round(max(bs), 2),
                "cons_self_block_p95_mean": round(sum(ps) / len(ps), 2),
                "cons_self_bias_by_site": {s: [round(r["bias"], 2) for r in cons[s + "-self"]] for s in SITES}})
    return {**res,
        "realism_dev": round(sc["dev"]["realism_score"], 4),
        "realism_heldout": round(sc["heldout"]["realism_score"], 4),
        "mean_D_dev": round(sc["dev"]["mean_D"], 4),
        "D_heldout": {k: round(v["D"], 3) for k, v in sc["heldout"]["sites"].items()},
        "cons_mean_abs_bias": round(sum(b) / len(b), 3),
        "cons_worst_abs_bias": round(max(b), 2),
        "cons_block_p95_mean": round(sum(p) / len(p), 2),
        "cons_bias_by_site": {s: [round(r["bias"], 2) for r in cons[s]] for s in SITES},
        "img_diff_vs_base": imgdiff,
    }


def timing(tag):
    t = {}
    for site in SITES:
        f = os.path.join(OUT, f"profile_{site}_{tag}.json")
        if not os.path.exists(f):
            continue
        pr = json.load(open(f))
        mono = [r["mono_ms"] for r in pr["rows"]]
        passes = {k: round(max(r["pass_ms"][k] for r in pr["rows"]), 3) for k in pr["rows"][0]["pass_ms"]}
        t[site] = {"res": f"{pr['w']}x{pr['h']}", "mono_ms_mean": round(sum(mono) / len(mono), 3), "mono_ms_max": round(max(mono), 3),
                   "pass_ms_max": passes, "split_equals_mono": pr["split_equals_mono"]}
    return t


def main():
    argv = sys.argv[1:]
    extra = []
    if "--" in argv:
        i = argv.index("--")
        argv, extra = argv[:i], argv[i + 1:]
    tag, hyp = argv[0], argv[1]
    verdict = argv[argv.index("--verdict") + 1] if "--verdict" in argv else None
    cache = os.path.join(OUT, f"step_{tag}.json")
    if os.path.exists(cache) and "--redo" not in argv:
        row = json.load(open(cache))
        row["hypothesis"] = hyp
        row["timing_quick"] = timing(tag)
    else:
        # (on the cloud pod the worktree has no .git: tools/remote callers pass S10_COMMIT)
        commit = os.environ.get("S10_COMMIT") or subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=REPO, capture_output=True, text=True).stdout.strip()
        row = {"step": tag, "task": "spikes-s10b", "commit": commit, "hypothesis": hyp, "args": extra, "timing_quick": timing(tag)}
        if "--skip-quality" not in argv:
            row.update(quality(tag, extra, "--no-cons" not in argv))
        row["load_avg"] = open("/proc/loadavg").read().split()[:3]
    json.dump(row, open(cache, "w"), indent=1)
    print(json.dumps(row, indent=1))
    if verdict:
        row["verdict"] = verdict
        with open(LOG, "a") as f:
            f.write(json.dumps(row) + "\n")
        print(f"logged {tag}: {verdict}")


if __name__ == "__main__":
    main()
