"""Fetch BLM AIM terrestrial species indicators (TerrADat + LMF, public, US DOI BLM) in a box
around the AOI. One JSON per page of 2,000 records, saved as it arrives; reruns skip pages.

    python -I layers/ecology/tools/fetch_aim.py
"""
import json
import sys
import time
from pathlib import Path

import requests

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import ECO_RAW, record  # noqa: E402

SVC = ("https://services1.arcgis.com/KbxwQRRfWyEYLgp4/arcgis/rest/services/"
       "BLM_Natl_AIM_Terrestrial_Species_Indicators_Public/FeatureServer/6/query")
# Wasatch Front plus the Tooele, Rush and Cedar valleys: wide enough for plot-to-plot spread
# in the low-elevation communities, which have few BLM plots inside the AOI itself.
BOX = (-113.5, 39.8, -111.4, 41.3)
FIELDS = ("PrimaryKey,PlotID,Species,ScientificName,CurrentPLANTSCode,DateVisited,AH_SpeciesCover,"
          "AH_SpeciesCover_n,Hgt_Species_Avg,GrowthHabit,GrowthHabitSub,Duration,Nonnative,DBKey")


def main():
    out = ECO_RAW / "aim"
    out.mkdir(parents=True, exist_ok=True)
    off = 0
    while True:
        p = out / f"species_{off:06d}.json"
        if p.exists():
            n = len(json.loads(p.read_text())["features"])
        else:
            params = {"where": "1=1", "geometry": ",".join(map(str, BOX)), "geometryType": "esriGeometryEnvelope",
                      "inSR": 4326, "outSR": 4326, "spatialRel": "esriSpatialRelIntersects", "outFields": FIELDS,
                      "returnGeometry": "true", "orderByFields": "OBJECTID", "resultOffset": off,
                      "resultRecordCount": 2000, "f": "json"}
            for k in range(6):
                r = requests.get(SVC, params=params, timeout=300)
                if r.ok and "features" in r.json():
                    break
                time.sleep(5 * (k + 1))
            d = r.json()
            tmp = p.with_suffix(".part")
            tmp.write_text(json.dumps(d))
            tmp.replace(p)
            record(SVC, p, source="BLM AIM Terrestrial Species Indicators (public)", license_class="pd",
                   box=list(BOX), offset=off)
            n = len(d["features"])
            print(p.name, n)
        if n < 2000:
            break
        off += 2000


if __name__ == "__main__":
    main()
