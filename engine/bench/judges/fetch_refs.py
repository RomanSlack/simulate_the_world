#!/usr/bin/env python3
"""Fetch licensed, evaluation-only reference photos from Wikimedia Commons.

Writes one JSON line per downloaded file to <out>/candidates.jsonl the moment it
arrives (rerun skips files already listed). Photos stay under $STW_DATA; only the
selected subset's licence manifest is committed (bench/judges/calib_manifest.jsonl).

Usage:
  fetch_refs.py --out /data/stw/bench/judges/calib/real_candidates \
      --category Wasatch_Range --category Little_Cottonwood_Canyon --limit 400
"""
import argparse
import json
import os
import re
import time
import urllib.parse
import urllib.request

API = "https://commons.wikimedia.org/w/api.php"
UA = "stw-bench-calibration/0.1 (evaluation-only image research)"
ALLOWED = re.compile(r"^(CC0|Public domain|PD.*|CC BY(-SA)? [0-9.]+.*)$", re.I)


def api(params):
    params = dict(params, format="json")
    url = API + "?" + urllib.parse.urlencode(params)
    for attempt in range(5):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": UA})
            with urllib.request.urlopen(req, timeout=60) as r:
                return json.load(r)
        except Exception as e:  # rate limits and transient errors
            time.sleep(5 * (attempt + 1))
            last = e
    raise last


def category_files(cat):
    cont = {}
    while True:
        d = api({"action": "query", "list": "categorymembers", "cmtitle": "Category:" + cat,
                 "cmtype": "file", "cmlimit": 500, **cont})
        for m in d["query"]["categorymembers"]:
            yield m["title"]
        if "continue" not in d:
            return
        cont = d["continue"]
        time.sleep(1)


def strip_html(s):
    return re.sub(r"<[^>]+>", "", s or "").strip()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--category", action="append", required=True)
    ap.add_argument("--limit", type=int, default=400)
    ap.add_argument("--width", type=int, default=1024)
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    log = os.path.join(a.out, "candidates.jsonl")
    seen = set()
    if os.path.exists(log):
        with open(log) as f:
            seen = {json.loads(line)["title"] for line in f if line.strip()}
    titles = []
    for c in a.category:
        titles += [t for t in category_files(c) if t.lower().endswith((".jpg", ".jpeg"))]
    titles = [t for t in dict.fromkeys(titles) if t not in seen][: a.limit]
    print(f"{len(seen)} already fetched, {len(titles)} to query")
    for i in range(0, len(titles), 40):
        batch = titles[i:i + 40]
        d = api({"action": "query", "titles": "|".join(batch), "prop": "imageinfo",
                 "iiprop": "url|size|extmetadata|sha1", "iiurlwidth": a.width})
        for p in d["query"]["pages"].values():
            if "imageinfo" not in p:
                continue
            ii = p["imageinfo"][0]
            md = ii.get("extmetadata", {})
            lic = strip_html(md.get("LicenseShortName", {}).get("value"))
            w, h = ii["width"], ii["height"]
            if not ALLOWED.match(lic) or w < 1200 or not (1.2 <= w / h <= 2.1):
                continue
            name = "c%06d.jpg" % p["pageid"]
            path = os.path.join(a.out, name)
            try:
                req = urllib.request.Request(ii["thumburl"], headers={"User-Agent": UA})
                with urllib.request.urlopen(req, timeout=60) as r, open(path, "wb") as f:
                    f.write(r.read())
            except Exception as e:
                print("skip", p["title"], e)
                continue
            rec = {"file": name, "title": p["title"], "page": ii["descriptionurl"],
                   "licence": lic, "licence_url": md.get("LicenseUrl", {}).get("value"),
                   "artist": strip_html(md.get("Artist", {}).get("value"))[:200],
                   "orig_size": [w, h], "orig_sha1": ii["sha1"], "fetched_width": a.width}
            with open(log, "a") as f:
                f.write(json.dumps(rec) + "\n")
                f.flush()
            time.sleep(0.5)
        time.sleep(1)


if __name__ == "__main__":
    main()
