"""Fetch a catalog item's assets to their `stw:local_path`, verified against the catalog sha256.

    python -I pipeline/run.py ingest.assets <item-id> [asset-name ...]

Used to stage inputs on the cloud pod straight from the providers (the owner's uplink is about
0.2 MB/s, the pod's downlink is fast). Each file goes to <name>.part, is hashed, and is renamed
only if the hash matches; existing files are re-hashed and skipped when they match. Assets whose
href is "inside the archive" are extracted from the item's `archive` asset (tar).
"""
import hashlib
import sys
import tarfile
from pathlib import Path

import requests

from .. import catalog
from . import check_free


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def fetch(url, dest, digest):
    dest = Path(dest)
    if dest.exists():
        if sha256(dest) == digest:
            print("ok (exists)", dest, flush=True)
            return dest
        raise ValueError(f"{dest} exists with a different sha256 than the catalog: not touching it")
    dest.parent.mkdir(parents=True, exist_ok=True)
    part = dest.with_name(dest.name + ".part")
    with requests.get(url, stream=True, timeout=120) as r:
        r.raise_for_status()
        with open(part, "wb") as f:
            for chunk in r.iter_content(1 << 20):
                f.write(chunk)
    got = sha256(part)
    if got != digest:
        part.unlink()
        raise ValueError(f"{url}: sha256 {got} does not match the catalog's {digest}")
    part.rename(dest)
    print("got", dest, flush=True)
    return dest


def main(item_id, names):
    check_free()
    it = catalog.load(item_id)
    assets = it.doc["assets"]
    want = names or list(assets)
    inner = []
    for name in want:
        a = assets[name]
        dest = catalog.local(a["stw:local_path"])
        if "inside the archive" in str(a.get("href")):
            inner.append((name, a, dest))
            continue
        fetch(a["href"], dest, a["file:checksum_sha256"])
    for name, a, dest in inner:
        if dest.exists() and sha256(dest) == a["file:checksum_sha256"]:
            print("ok (exists)", dest)
            continue
        arch = catalog.local(assets["archive"]["stw:local_path"])
        fetch(assets["archive"]["href"], arch, assets["archive"]["file:checksum_sha256"])
        member = a["href"].split(" ")[0]
        with tarfile.open(arch) as t:
            m = next(x for x in t.getmembers() if x.name.endswith(member))
            part = dest.with_name(dest.name + ".part")
            dest.parent.mkdir(parents=True, exist_ok=True)
            part.write_bytes(t.extractfile(m).read())
        if sha256(part) != a["file:checksum_sha256"]:
            part.unlink()
            raise ValueError(f"{member} from {arch}: sha256 mismatch")
        part.rename(dest)
        print("extracted", dest)


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2:])
