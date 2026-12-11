"""Fetch LANDFIRE BpS model tables (ecology-0003). The 2 GB CONUS BpS raster zip is fetched with
curl -C - (resumable) into $STW_DATA/raw/landfire/lf2016_bps/ and recorded by `record_bps_zip`.

    python -I layers/ecology/tools/fetch_landfire.py
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import RAW, fetch, record, _recorded, STW  # noqa: E402

LF = "https://landfire.gov/"
FILES = {
    "data-downloads/zip/LANDFIRE_CONUS_Reference_Condition_Table_August_2020.zip": "refcon_conus_aug2020.zip",
    "data-downloads/documents/LF_CONUS_SuccessionClassMappingRules_09262023_2.xls": "sclass_rules_conus_20230926.xls",
    "data-downloads/documents/Succession_Class_Mapping_Rules_Readme_2019.pdf": "sclass_rules_readme_2019.pdf",
    "data-downloads/zip/LANDFIRE_BpS-model-description_metadata_02Nov2024.zip": "bps_description_metadata_20241102.zip",
    "data-downloads/zip/LANDFIRE_CONUS-HI_BpS_Descriptions_Jan2023.zip": "bps_descriptions_conus_hi_jan2023.zip",
    "sites/default/files/CSV/LF2016/LF16_BPS.csv": "LF16_BPS.csv",
    "sites/default/files/metadata/lf2016/CONUS/LC16_BPS_200.xml": "LC16_BPS_200.xml",
}


def main():
    d = RAW / "landfire" / "models"
    for rel, name in FILES.items():
        r = fetch(LF + rel, d / name, source="LANDFIRE", license_class="pd")
        print(r["path"], r["bytes"])
    z = RAW / "landfire" / "lf2016_bps" / "LF2016_BPS_CONUS.zip"
    if z.exists() and str(z).replace(str(STW), "$STW_DATA") not in _recorded():
        print(record(LF + "data-downloads/CONUS_LF2016/LF2016_BPS_CONUS.zip", z, source="LANDFIRE", license_class="pd"))


if __name__ == "__main__":
    main()
