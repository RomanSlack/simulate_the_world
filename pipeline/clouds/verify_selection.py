"""Re-fetch a deterministic sample of the selection's input chunks and compare sha256 with the
recorded ones (clouds-0004 reproducibility check). No cache: bytes come from the store again.

usage: verify_selection.py $STW_DATA/derived/clouds/selection [n]
"""
import hashlib
import json
import os
import sys

import arco


def main():
    d = sys.argv[1]
    n = int(sys.argv[2]) if len(sys.argv) > 2 else 8
    rows = [json.loads(x) for x in open(os.path.join(d, "stage1_tcc.jsonl"))]
    rows.sort(key=lambda r: r["date"])
    chosen = json.load(open(os.path.join(d, "selection.json")))["chosen"]
    step = max(1, len(rows) // n)
    sample = rows[::step][:n] + [r for r in rows if r["date"] == chosen]
    ok = 0
    for r in sample:
        sha = hashlib.sha256(arco.fetch_raw("total_cloud_cover", r["t"], None)).hexdigest()
        same = sha == r["sha256_tcc"]
        ok += same
        print(r["date"], r["t"], "match" if same else f"MISMATCH {sha}")
    print(f"{ok}/{len(sample)} chunks byte-identical to the selection inputs")
    sys.exit(0 if ok == len(sample) else 1)


if __name__ == "__main__":
    main()
