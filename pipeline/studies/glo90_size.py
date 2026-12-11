"""Measure the on-disk size of global Copernicus GLO-90 by listing the public AWS bucket
(same method as spikes/s4-earth-data/global_size.py for GLO-30). Each page of 1000 keys is
appended to a .jsonl as it arrives; a rerun resumes from the last continuation token."""
import json
import re

import requests

from common import WORK

OUT = WORK / "copernicus_glo90_listing.jsonl"
BUCKET = "https://copernicus-dem-90m.s3.amazonaws.com/"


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
    rows = [json.loads(line) for line in OUT.read_text().splitlines()]
    n = sum(r["n_dem"] for r in rows)
    b = sum(r["dem_bytes"] for r in rows)
    a = sum(r["all_bytes"] for r in rows)
    print(f"GLO-90 DEM tiles: {n}, DEM bytes {b/1e9:.2f} GB, all objects {a/1e9:.2f} GB")


if __name__ == "__main__":
    main()
