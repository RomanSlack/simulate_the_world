"""ecology-0005: community id table for the engine (layers/ecology/data/community_ids.csv).

One row per community the field can return. `id` is the u16 that `stw-ecology` returns in
`CommunityState.ids`; it is the row index of communities.csv, so it never depends on the field
build. Two ids are reserved: 0xFFFE water (BpS 11, Open Water; drawn by the water layers) and
0xFFFF no data.

Cover columns are the expected cover per stratum in Q16 (65536 = the whole ground), the
landscape expectation over the model's succession classes weighted by their reference
percentages (succession.csv): each class contributes the midpoint of its upper-lifeform cover
range to the stratum of that lifeform; mixed lifeforms ("Shrub/Tree") split it evenly; a shrub
class whose minimum height is at least 2 m counts as TallShrub. Only the upper layer is in the
BpS tables, so understory, litter, crust, bare soil and rock are 0 here (the remainder is
ground not yet partitioned). This is a placeholder until ecology-0007 assigns a succession class
per cell and ecology-0006/0008 split the lower strata.

Usage: python3 -I community_table.py   (stdlib only, writes the CSV next to the other tables)
"""
import csv
from pathlib import Path

DATA = Path(__file__).resolve().parents[1] / "data"
STRATA = ["tree", "tall_shrub", "shrub", "herb", "litter", "crust", "bare_soil", "rock"]


def num(s, default=0.0):
    try:
        return float(s)
    except ValueError:
        return default


def main():
    comms = list(csv.DictReader(open(DATA / "communities.csv", newline="")))
    succ = list(csv.DictReader(open(DATA / "succession.csv", newline="")))
    by_model = {}
    for r in succ:
        by_model.setdefault(r["model_code"], []).append(r)
    rows = []
    for idx, c in enumerate(comms):
        cover = [0.0] * 8
        classes = by_model.get(c["model_code"], [])
        total = sum(num(r["ref_pct"]) for r in classes)
        if c["nonvegetated"] != "True" and total > 0:
            for r in classes:
                share = num(r["ref_pct"]) / total
                mid = 0.5 * (num(r["cover_min_pct"]) + num(r["cover_max_pct"])) / 100.0
                forms = [f for f in r["upper_lifeform"].split("/") if f]
                for f in forms:
                    if f == "Tree":
                        s = 0
                    elif f == "Shrub":
                        s = 1 if num(r["height_min_m"]) >= 2.0 else 2
                    elif f == "Herb":
                        s = 3
                    else:
                        continue
                    cover[s] += share * mid / len(forms)
        tot = sum(cover)
        if tot > 1.0:
            cover = [x / tot for x in cover]
        q = [min(65535, round(x * 65536)) for x in cover]
        rows.append([idx, c["model_code"], c["bps_code"], c["values"], c["name"], c["nonvegetated"]] + q)
    out = DATA / "community_ids.csv"
    with open(out, "w", newline="") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(["id", "model_code", "bps_code", "raster_values", "name", "nonvegetated"]
                   + [f"cover_{s}_q16" for s in STRATA])
        w.writerows(rows)
    print(f"wrote {out} ({len(rows)} communities)")


if __name__ == "__main__":
    main()
