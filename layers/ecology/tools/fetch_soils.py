"""Fetch SSURGO/gNATSGO component and ecological-site tables for every map unit in the AOI
from NRCS Soil Data Access (public domain). One JSON per chunk of map unit keys, saved as it
arrives; reruns skip saved chunks.

    python -I layers/ecology/tools/fetch_soils.py
"""
import json
import sys
import time
from pathlib import Path

import numpy as np
import rasterio
import requests

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import DERIVED, ECO_RAW, record  # noqa: E402

SDA = "https://sdmdataaccess.sc.egov.usda.gov/Tabular/post.rest"
Q = """SELECT mu.mukey, mu.musym, mu.muname, l.areasymbol, c.cokey, c.compname, c.comppct_r, c.compkind,
 c.majcompflag, c.localphase, c.taxorder, c.drainagecl, c.geomdesc, c.elev_r, e.ecoclassid, e.ecoclassname,
 e.ecoclasstypename, e.ecoclassref
FROM mapunit mu
JOIN legend l ON l.lkey = mu.lkey
LEFT JOIN component c ON c.mukey = mu.mukey
LEFT JOIN coecoclass e ON e.cokey = c.cokey
WHERE mu.mukey IN ({keys})"""


def sda(q, tries=12):
    """SDA intermittently answers with an HTML message page; retry until it returns JSON."""
    for k in range(tries):
        r = requests.post(SDA, json={"query": q, "format": "JSON+COLUMNNAME"}, timeout=300)
        if r.ok and r.text.lstrip().startswith("{"):
            return r.json()
        time.sleep(2 + 2 * k)
    raise RuntimeError("SDA kept failing: " + r.text[:200])


def main():
    m = rasterio.open(DERIVED / "aoi" / "mukey.tif").read(1)
    keys = sorted(int(k) for k in np.unique(m) if k > 0)
    out = ECO_RAW / "sda"
    out.mkdir(parents=True, exist_ok=True)
    print(len(keys), "map units")
    for i in range(0, len(keys), 150):
        p = out / f"components_{i:05d}.json"
        if p.exists():
            continue
        q = Q.format(keys=",".join(str(k) for k in keys[i:i + 150]))
        d = sda(q)
        tmp = p.with_suffix(".part")
        tmp.write_text(json.dumps(d))
        tmp.replace(p)
        record(SDA, p, source="NRCS Soil Data Access (SSURGO/gNATSGO tables)", license_class="pd",
               query_mukeys=f"{keys[i]}..{keys[min(i + 149, len(keys) - 1)]}")
        print(p.name, len(d.get("Table", [])) - 1, "rows")

    # plants per component (coeplants: rangeprod = % of reference annual production, from the
    # ecological site's reference community) and forest site index by species (coforprod)
    for tab in ("coeplants", "coforprod"):
        for i in range(0, len(keys), 150):
            p = out / f"{tab}_{i:05d}.json"
            if p.exists():
                continue
            ks = ",".join(str(k) for k in keys[i:i + 150])
            d = sda(f"SELECT t.* FROM {tab} t JOIN component c ON c.cokey = t.cokey WHERE c.mukey IN ({ks})")
            tmp = p.with_suffix(".part")
            tmp.write_text(json.dumps(d))
            tmp.replace(p)
            record(SDA, p, source=f"NRCS Soil Data Access ({tab})", license_class="pd",
                   query_mukeys=f"{keys[i]}..{keys[min(i + 149, len(keys) - 1)]}")
            print(p.name, len(d.get("Table", [])) - 1, "rows")


if __name__ == "__main__":
    main()
