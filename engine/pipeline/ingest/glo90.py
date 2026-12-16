"""Resumable download of global Copernicus GLO-90 (DEM layer only) from the public AWS bucket.

    python -I pipeline/run.py ingest.glo90 list       # bucket listing -> listing.jsonl (resumable)
    python -I pipeline/run.py ingest.glo90 download   # every DEM tile -> raw store (resumable)
    python -I pipeline/run.py ingest.glo90 status

Rules (pipeline/README.md, Ingest; task data-pipeline-0005):
- each tile streams to <name>.part, is verified (byte count and the S3 ETag, which is the MD5
  of the object for these single-part uploads), renamed, and appended to manifest.jsonl with
  its sha256 the moment it completes; a rerun skips every tile already in the manifest;
- free space on /data is checked before every tile; the job aborts below 20 GB;
- at most WORKERS concurrent requests (politeness to AWS).
"""
import hashlib
import json
import re
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor, as_completed

import requests

from .. import RAW
from . import check_free

BUCKET = "https://copernicus-dem-90m.s3.amazonaws.com/"
DIR = RAW / "copernicus_glo90"
LISTING = DIR / "listing.jsonl"
MANIFEST = DIR / "manifest.jsonl"
WORKERS = 6
_lock = threading.Lock()


def list_bucket():
    """Append one JSON line per DEM object (key, size, etag); resumes from the last token."""
    DIR.mkdir(parents=True, exist_ok=True)
    token, done = None, False
    state = DIR / "listing_state.json"
    if state.exists():
        s = json.loads(state.read_text())
        token, done = s["next"], s["done"]
    while not done:
        params = {"list-type": "2", "max-keys": "1000"}
        if token:
            params["continuation-token"] = token
        r = requests.get(BUCKET, params=params, timeout=60)
        r.raise_for_status()
        t = r.text
        rows = re.findall(r"<Key>(.*?)</Key>.*?<ETag>&quot;(.*?)&quot;</ETag><Size>(\d+)</Size>", t)
        m = re.search(r"<NextContinuationToken>(.*?)</NextContinuationToken>", t)
        token = m.group(1) if m else None
        with open(LISTING, "a") as f:
            for k, e, s in rows:
                if k.endswith("_DEM.tif"):
                    f.write(json.dumps({"key": k, "etag": e, "bytes": int(s)}) + "\n")
        done = token is None
        state.write_text(json.dumps({"next": token, "done": done}))
    return load_listing()


def load_listing():
    seen = {}
    for line in LISTING.read_text().splitlines():
        r = json.loads(line)
        seen[r["key"]] = r  # a resumed listing may repeat a page; keep one row per key
    return sorted(seen.values(), key=lambda r: r["key"])


def load_manifest():
    if not MANIFEST.exists():
        return {}
    out = {}
    for line in MANIFEST.read_text().splitlines():
        if line.strip():
            r = json.loads(line)
            out[r["name"]] = r
    return out


def fetch(row, session):
    name = row["key"].rsplit("/", 1)[1]
    dst = DIR / "tiles" / name
    part = dst.with_suffix(".tif.part")
    check_free()
    md5, sha = hashlib.md5(), hashlib.sha256()
    n = 0
    for attempt in range(5):
        try:
            md5, sha, n = hashlib.md5(), hashlib.sha256(), 0
            with session.get(BUCKET + row["key"], stream=True, timeout=120) as r:
                r.raise_for_status()
                with open(part, "wb") as f:
                    for chunk in r.iter_content(1 << 20):
                        f.write(chunk)
                        md5.update(chunk)
                        sha.update(chunk)
                        n += len(chunk)
            break
        except (requests.RequestException, OSError):
            if attempt == 4:
                raise
            time.sleep(2 ** attempt)
    if n != row["bytes"]:
        raise IOError(f"{name}: {n} bytes, listing says {row['bytes']}")
    if "-" not in row["etag"] and md5.hexdigest() != row["etag"]:
        raise IOError(f"{name}: md5 {md5.hexdigest()} != ETag {row['etag']}")
    part.rename(dst)
    rec = {"name": name, "key": row["key"], "url": BUCKET + row["key"], "bytes": n,
           "sha256": sha.hexdigest(), "md5_etag_ok": "-" not in row["etag"],
           "fetched": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}
    with _lock, open(MANIFEST, "a") as f:
        f.write(json.dumps(rec) + "\n")
    return n


def download():
    (DIR / "tiles").mkdir(parents=True, exist_ok=True)
    rows = load_listing()
    have = load_manifest()
    todo = [r for r in rows if r["key"].rsplit("/", 1)[1] not in have]
    total = sum(r["bytes"] for r in todo)
    print(f"{len(rows)} tiles listed, {len(have)} done, {len(todo)} to fetch ({total/1e9:.2f} GB); "
          f"{check_free():.0f} GB free", flush=True)
    t0, got, ndone = time.time(), 0, 0
    session = requests.Session()
    session.mount("https://", requests.adapters.HTTPAdapter(pool_maxsize=WORKERS))
    with ThreadPoolExecutor(WORKERS) as ex:
        futs = [ex.submit(fetch, r, session) for r in todo]
        for fu in as_completed(futs):
            got += fu.result()
            ndone += 1
            if ndone % 250 == 0 or ndone == len(todo):
                dt = time.time() - t0
                print(f"{ndone}/{len(todo)} tiles, {got/1e9:.2f} GB in {dt/60:.1f} min "
                      f"({got/dt/1e6:.1f} MB/s)", flush=True)


def status():
    rows, have = load_listing(), load_manifest()
    b = sum(r["bytes"] for r in have.values())
    print(f"{len(have)}/{len(rows)} tiles, {b/1e9:.2f} GB of {sum(r['bytes'] for r in rows)/1e9:.2f} GB")


if __name__ == "__main__":
    cmd = sys.argv[1] if len(sys.argv) > 1 else "status"
    {"list": list_bucket, "download": download, "status": status}[cmd]()
