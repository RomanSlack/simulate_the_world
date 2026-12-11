"""S10b: table of profile runs (out/s10/profile_<site>_<tag>.json, written by ./prof.sh).

Per tag and site: frame ms (production path) mean and max over the 9 descent
distances, and the per-pass maximum. Usage: python3 -I py/prof_table.py TAG [TAG ...]
"""

import json
import os
import sys

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "out", "s10")
SITES = ["talus", "oak", "fan"]


def main():
    for tag in sys.argv[1:]:
        cells = []
        for site in SITES:
            f = os.path.join(OUT, f"profile_{site}_{tag}.json")
            if not os.path.exists(f):
                cells.append(f"{site}: -")
                continue
            pr = json.load(open(f))
            fr = [r["mono_ms"] for r in pr["rows"]]
            pm = {k[2:]: max(r["pass_ms"][k] for r in pr["rows"]) for k in pr["rows"][0]["pass_ms"]}
            top = sorted(pm.items(), key=lambda kv: -kv[1])[:3]
            cells.append(f"{site}: {sum(fr) / len(fr):7.2f} / {max(fr):7.2f} ms ({', '.join(f'{k} {v:.2f}' for k, v in top)})")
        print(f"{tag:16s} " + " | ".join(cells))


if __name__ == "__main__":
    main()
