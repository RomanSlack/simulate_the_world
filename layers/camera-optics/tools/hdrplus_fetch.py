#!/usr/bin/env python3
"""Fetch the HDR+ burst dataset subset's RAW+JPEG pairs (camera-optics-0003).

    python3 -I hdrplus_fetch.py OUT_DIR

Source: Hasinoff, Sharlet, Geiss, Adams, Barron, Kainz, Chen and Levoy 2016, "Burst
photography for high dynamic range and low-light imaging on mobile cameras", SIGGRAPH Asia;
dataset at gs://hdrplusdata (CC BY-SA 4.0). For each of the 153 bursts of the public subset
(`20171106_subset/results_20161014`) it keeps the merged linear raw (`merged.dng`, the
burst merge before any tone mapping) and the phone's own finished JPEG (`final.jpg`).
Each file is written as soon as it arrives; a rerun skips what is already on disk.
"""
import json
import os
import sys
import urllib.parse
import urllib.request

BUCKET = "hdrplusdata"
PREFIX = "20171106_subset/results_20161014/"
API = "https://storage.googleapis.com/storage/v1/b/%s/o" % BUCKET
KEEP = ("final.jpg", "merged.dng")


def list_objects():
    token = None
    while True:
        q = {"prefix": PREFIX, "maxResults": "1000", "fields": "items(name,size),nextPageToken"}
        if token:
            q["pageToken"] = token
        with urllib.request.urlopen(API + "?" + urllib.parse.urlencode(q), timeout=60) as r:
            page = json.load(r)
        yield from page.get("items", [])
        token = page.get("nextPageToken")
        if not token:
            return


def main():
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    n = 0
    for it in list_objects():
        name = it["name"]
        if not name.endswith(KEEP):
            continue
        burst, fname = name[len(PREFIX):].split("/")
        dst = os.path.join(out, burst, fname)
        if os.path.exists(dst) and os.path.getsize(dst) == int(it["size"]):
            continue
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        url = "https://storage.googleapis.com/%s/%s" % (BUCKET, urllib.parse.quote(name))
        tmp = dst + ".part"
        with urllib.request.urlopen(url, timeout=120) as r, open(tmp, "wb") as f:
            while chunk := r.read(1 << 20):
                f.write(chunk)
        os.replace(tmp, dst)
        n += 1
        print(burst, fname, it["size"], flush=True)
    print("fetched", n, "files")


if __name__ == "__main__":
    main()
