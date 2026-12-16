"""Measure the real on-disk size of global Copernicus GLO-30 by listing the public AWS bucket.

Anonymous S3 ListObjectsV2, 1000 keys per page. Each page is appended to a
.jsonl as soon as it arrives; a rerun resumes from the last continuation token.
"""
import json
import os
import re
from pathlib import Path

import requests

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
OUT = STW / "spikes/s4/copernicus_glo30_listing.jsonl"
BUCKET = "https://copernicus-dem-30m.s3.amazonaws.com/"


def main():
    OUT.parent.mkdir(parents=True, exist_ok=True)
    token, done = None, False
    if OUT.exists():
        lines = OUT.read_text().splitlines()
        if lines:
            last = json.loads(lines[-1])
            token, done = last["next"], last["next"] is None
    while not done:
        params = {"list-type": "2", "max-keys": "1000"}
        if token:
            params["continuation-token"] = token
        t = requests.get(BUCKET, params=params, timeout=60).text
        keys = re.findall(r"<Key>(.*?)</Key>", t)
        sizes = [int(s) for s in re.findall(r"<Size>(\d+)</Size>", t)]
        m = re.search(r"<NextContinuationToken>(.*?)</NextContinuationToken>", t)
        token = m.group(1) if m else None
        dem = [(k, s) for k, s in zip(keys, sizes) if k.endswith("_DEM.tif")]
        with open(OUT, "a") as f:
            f.write(json.dumps({"n_dem": len(dem), "dem_bytes": sum(s for _, s in dem),
                                "all_bytes": sum(sizes), "n_keys": len(keys), "next": token}) + "\n")
        done = token is None
    rows = [json.loads(l) for l in OUT.read_text().splitlines()]
    n = sum(r["n_dem"] for r in rows)
    b = sum(r["dem_bytes"] for r in rows)
    a = sum(r["all_bytes"] for r in rows)
    print(f"GLO-30 DEM tiles: {n}, DEM bytes {b/1e9:.1f} GB, all objects {a/1e9:.1f} GB")


if __name__ == "__main__":
    main()
