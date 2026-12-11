"""Count succession classes whose stand-age row could not be matched by label (ecology-0003 check).

    /data/stw/tools/venv-eco/bin/python -I layers/ecology/tools/check_ages.py
"""
import sys
from pathlib import Path

import pandas as pd

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bps_docs  # noqa: E402
from common import TABLES  # noqa: E402

s = pd.read_csv(TABLES / "succession.csv")
n = t = 0
for m in s.model_code.unique():
    try:
        d = bps_docs.parse(m)
    except KeyError:
        continue
    for k, c in d["classes"].items():
        t += 1
        if not c.get("age_label_match", False):
            n += 1
            print(m, k, c["label"], c.get("age_label"), c.get("age_start_yr"), c.get("age_end_yr"))
print("unmatched", n, "of", t)
