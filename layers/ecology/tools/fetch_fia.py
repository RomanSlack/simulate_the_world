"""Fetch USFS FIA DataMart tables for Utah (public domain; plot coordinates are perturbed up to
about 1 mile and some private plots swapped, so plots are only ever compared per community).

    python -I layers/ecology/tools/fetch_fia.py
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import ECO_RAW, fetch  # noqa: E402

BASE = "https://apps.fs.usda.gov/fia/datamart/CSV/"
FILES = ["UT_PLOT.csv", "UT_COND.csv", "UT_TREE.zip", "UT_SEEDLING.csv", "UT_P2VEG_SUBPLOT_SPP.csv",
         "ENTIRE_REF_SPECIES.csv", "REF_PLANT_DICTIONARY.csv"]


def main():
    for f in FILES:
        r = fetch(BASE + f, ECO_RAW / "fia" / f, source="USFS FIA DataMart", license_class="pd")
        print(r["path"], r["bytes"])


if __name__ == "__main__":
    main()
