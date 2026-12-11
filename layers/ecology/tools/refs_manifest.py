"""Write bench/refs/public/ecology/plots.manifest.json: where the ecology plot reference sets live
(outside git), how to rebuild them, and their checksums.

    /data/stw/tools/venv-eco/bin/python -I layers/ecology/tools/refs_manifest.py
"""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import REPO, STW, sha256  # noqa: E402

REFS = STW / "refs" / "ecology"
OUT = REPO / "bench" / "refs" / "public" / "ecology" / "plots.manifest.json"


def main():
    files = {}
    for p in sorted(REFS.rglob("*.csv")):
        rel = str(p.relative_to(REFS))
        n = sum(1 for _ in open(p)) - 1
        split = rel.split("/")[0]
        entry = {"rows": n, "bytes": p.stat().st_size}
        if split == "public":
            entry["sha256"] = sha256(p)
        files[rel] = entry
    doc = {
        "id": "ecology_plots",
        "metrics": ["ecology/composition_bc_ratio", "ecology/size_ks_ratio"],
        "location": "$STW_DATA/refs/ecology/{public,heldout}/ (not in git)",
        "rebuild": "/data/stw/tools/venv-eco/bin/python -I layers/ecology/tools/build_tables.py (after the fetch_*.py and clip_rasters.py scripts)",
        "description": ("FIA plots (Utah DataMart, latest visit, forested) and BLM AIM plots (TerrADat + LMF, latest visit) in "
                        "(-113.6, 39.3, -110.5, 41.9) placed on LANDFIRE BpS; a plot counts for a community when at least 50% "
                        "of the 1-mile disc around it is that BpS (FIA coordinates are perturbed up to about 1 mile). "
                        "Per-community plot-to-plot baselines are in layers/ecology/data/plot_baselines.csv. Introduced "
                        "species are removed from the AIM relative cover and their share kept per plot (introduced_cover_share)."),
        "split": "held out = whole 0.25-degree cells selected by sha256 of the cell index (30%); held-out checksums are not published here",
        "licence": "US Government works (USDA Forest Service FIA, DOI BLM AIM), public domain",
        "files": files,
    }
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(doc, indent=1) + "\n")
    print(OUT)


if __name__ == "__main__":
    main()
