"""Print the headline numbers of the ecology-0003 tables (for the README, journal and report).

    /data/stw/tools/venv-eco/bin/python -I layers/ecology/tools/summary.py
"""
import json
import sys
from pathlib import Path

import pandas as pd

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import TABLES  # noqa: E402

c = pd.read_csv(TABLES / "communities.csv")
g = c.groupby("name").agg(km2=("aoi_km2", "sum"), models=("model_code", "count")).sort_values("km2", ascending=False)
print(g.head(32).round(1).to_string())
s = pd.read_csv(TABLES / "succession.csv")
for m in ["10804_6_12_15_16_17_18_23_24_25", "11261_16_23_24", "11070_17", "10110_16_23_24",
          "11530_6_10_12_13_17_18_19_21", "10120_16_27"]:
    print(s[s.model_code == m][["model_code", "class", "label", "ref_pct", "upper_lifeform", "cover_min_pct",
                                "cover_max_pct", "height_min_m", "height_max_m", "age_start_yr", "age_end_yr"]].to_string(header=False))
mf = json.loads((TABLES / "manifest.json").read_text())
print(json.dumps({k: mf[k] for k in ("metrics", "plots", "species_dropped_from_composition")}, indent=1)[:2500])
comp = pd.read_csv(TABLES / "composition.csv")
print("composition rows (git)", len(comp), "species", comp.symbol.nunique(), comp.status.value_counts().to_dict())
print("unresolved", c[~c.resolved][["model_code", "name", "aoi_km2"]].to_string())
for f in sorted(TABLES.iterdir()):
    print(f.name, f.stat().st_size)
