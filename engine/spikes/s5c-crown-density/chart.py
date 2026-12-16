"""Charts for the gallery: python chart.py <out.png>
Left: tune and holdout score per logged attempt (experiments.jsonl, seed set 1 only).
Right: gap fraction by crown third for the S5b start and the S5c final vs the reference
medians (tune and holdout photos)."""

import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

HERE = Path(__file__).parent
rows = [json.loads(line) for line in (HERE / "experiments.jsonl").read_text().splitlines() if line.strip()]
rows = [r for r in rows if r.get("seeds", "1") == "1" and r["verdict"] != "noise"]
final_tag = sys.argv[2] if len(sys.argv) > 2 else None

fig, (a, b) = plt.subplots(1, 2, figsize=(13, 4.8), gridspec_kw={"width_ratios": [2.2, 1]})
x = range(len(rows))
a.plot(x, [r["score_tune"] for r in rows], "o-", color="#1f5f8b", label="tune (8 photos)")
a.plot(x, [r["score_holdout"] for r in rows], "s--", color="#c8553d", label="held out (6 photos)")
for i, r in enumerate(rows):
    if r["verdict"] in ("kept", "baseline", "reference"):
        a.axvspan(i - 0.4, i + 0.4, color="#9bc49b" if r["verdict"] == "kept" else "#dddddd", alpha=0.35, lw=0)
a.set_xticks(list(x))
a.set_xticklabels([r["tag"] for r in rows], rotation=55, ha="right", fontsize=8)
a.set_ylabel("tree realism score (0 to 100)")
a.set_title("S5c climb: every attempt (green = kept)")
a.legend(loc="lower right", fontsize=9)
a.grid(axis="y", alpha=0.3)

refs = json.loads((HERE / "out" / "measure" / "e01-s5b-final" / "score.json").read_text())
thirds = ["gap_lower", "gap_mid", "gap_upper"]
xs = [0, 1, 2]
tune_ref = [refs["tune"]["metrics"][k]["ref_median"] for k in thirds]
hold_ref = [refs["holdout"]["metrics"][k]["ref_median"] for k in thirds]
start = [refs["tune"]["metrics"][k]["value"] for k in thirds]
b.plot(xs, start, "o-", color="#888888", label="S5b final (start)")
if final_tag:
    fin = json.loads((HERE / "out" / "measure" / final_tag / "score.json").read_text())
    b.plot(xs, [fin["tune"]["metrics"][k]["value"] for k in thirds], "o-", color="#1f5f8b", label=f"S5c final ({final_tag})")
b.plot(xs, tune_ref, "k^:", label="photos, tune median")
b.plot(xs, hold_ref, "kv:", mfc="white", label="photos, held-out median")
b.set_xticks(xs)
b.set_xticklabels(["lower third", "middle third", "upper third"])
b.set_ylim(0, 0.75)
b.set_ylabel("gap fraction inside the crown outline")
b.set_title("Side-view crown gap fraction")
b.legend(fontsize=8, loc="lower right")
b.grid(axis="y", alpha=0.3)
fig.tight_layout()
fig.savefig(sys.argv[1], dpi=110)
print("wrote", sys.argv[1])
