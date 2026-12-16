"""Print a scorecard JSON (score.py --out) as a compact table; with two files, before -> after."""
import json
import sys

KEYS = ["cf", "veil", "contrast", "edge_km", "d50_km", "n_per_1e4", "psd_slope"]


def f(x):
    return "-" if x is None else f"{x:.3g}"


runs = [json.load(open(p)) for p in sys.argv[1:]]
print("view    " + "  ".join(f"{k:>18}" for k in KEYS) + "   blk_r")
for i, v in enumerate(runs[-1]["views"]):
    cells = []
    for k in KEYS:
        e = " -> ".join(f(r["views"][i][k]["engine"]) for r in runs)
        cells.append(f"{e}/{f(v[k]['ref'])}".rjust(18))
    print(f"{v['alt_km']:>5g}km " + "  ".join(cells) + "   " + " -> ".join(f(r["views"][i]["cf_blk_r"]) for r in runs))
print("cross-scale (coarse vs finer averaged): bias, mean |d|, IoU")
for i, x in enumerate(runs[-1]["cross_scale"]):
    if x:
        print(f"  {x['pair_km'][0]:g} vs {x['pair_km'][1]:g} km: " + "  ".join(
            " -> ".join(f(r["cross_scale"][i][k]) for r in runs) for k in ["xs_bias", "xs_dmean", "xs_iou"]))
