"""One climb step: render the 4 score views per site under TAG, score on the dev
split, compare with the best kept step, append one line to experiments.jsonl.

Usage (from spikes/s10-ground-surface):
  python3 -I py/climb.py TAG "hypothesis" [--keep|--revert] [-- extra renderer args]
Without --keep/--revert the verdict is automatic: keep if mean D (dev) drops by
more than 0.01 (about the run-to-run spread of the statistics on a new seed).
"""

import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
SPIKE = os.path.dirname(HERE)
REPO = os.path.abspath(os.path.join(SPIKE, "..", ".."))
BIN = os.environ.get("S10_BIN", "/data/stw/spikes/s10/target/release/s10-ground-surface")
LOG = os.path.join(SPIKE, "experiments.jsonl")


def main():
    argv = sys.argv[1:]
    extra = []
    if "--" in argv:
        i = argv.index("--")
        argv, extra = argv[:i], argv[i + 1:]
    tag, hyp = argv[0], argv[1]
    forced = "keep" if "--keep" in argv else "revert" if "--revert" in argv else None
    for site in ["talus", "oak", "fan"]:
        subprocess.run([os.path.join(REPO, "tools", "gpu-lock"), "--shared", BIN, "views", "--site", site, "--tag", tag,
                        "--w", "1024", "--h", "576", *extra], cwd=SPIKE, check=True, stdout=subprocess.DEVNULL)
    subprocess.run([sys.executable, "-I", os.path.join(HERE, "score.py"), "--tag", tag], check=True)
    sc = json.load(open(os.path.join(REPO, "out", "s10", f"score_{tag}_dev.json")))
    best = None
    if os.path.exists(LOG):
        for line in open(LOG):
            e = json.loads(line)
            if e.get("verdict") == "keep" and e.get("mean_D") is not None:
                best = e
    commit = subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=REPO, capture_output=True, text=True).stdout.strip()
    if forced:
        verdict = forced
    elif best is None:
        verdict = "keep"
    else:
        verdict = "keep" if sc["mean_D"] < best["mean_D"] - 0.01 else "revert"
    row = {
        "step": tag,
        "commit": commit,
        "hypothesis": hyp,
        "args": extra,
        "realism_score": round(sc["realism_score"], 4),
        "mean_D": round(sc["mean_D"], 4),
        "D": {k: round(v["D"], 3) for k, v in sc["sites"].items()},
        "terms": {k: {t: round(x, 2) for t, x in v["terms"].items()} for k, v in sc["sites"].items()},
        "vs_best": None if best is None else {"step": best["step"], "mean_D": best["mean_D"]},
        "verdict": verdict,
    }
    with open(LOG, "a") as f:
        f.write(json.dumps(row) + "\n")
    print(json.dumps({k: row[k] for k in ["step", "realism_score", "mean_D", "D", "verdict"]}))


if __name__ == "__main__":
    main()
