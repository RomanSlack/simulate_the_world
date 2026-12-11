"""Write bench/refs/public/ocean/rrs_reference.json: Rrs from the Python reference
model (tools/bio_optics.py, variant gordon88 + mg09) on a grid, so the Rust engine
model (stw_ocean::bio) is checked against an independent implementation.

Run: /data/stw/.venv/bin/python layers/ocean/tools/make_refs.py
"""
import hashlib
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bio_optics as bo  # noqa: E402

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..")
OUT = os.path.join(ROOT, "bench", "refs", "public", "ocean", "rrs_reference.json")


def sha(path):
    return hashlib.sha256(open(path, "rb").read()).hexdigest()


def main():
    wls = [400, 412, 443, 490, 510, 547, 555, 600, 630, 667, 680, 700]
    chls = [0.01, 0.03, 0.1, 0.3, 1.0, 3.0, 10.0, 30.0]
    rows = []
    for chl in chls:
        for wl in wls:
            a, bb = bo.iops(wl, chl, "mg09")
            rows.append({"chl": chl, "wl": wl, "a": float(a), "bb": float(bb),
                         "rrs_deep": float(bo.rrs_deep(wl, chl, "gordon88", "mg09")),
                         "rrs_shallow_5m_rho0.3_sz30": float(bo.rrs_shallow(wl, chl, 5.0, 0.3, 30.0, 0.0,
                                                                             "gordon88", "mg09"))})
    srcs = {k: sha(os.path.join(bo.RAW, k, f)) for k, f in [
        ("pope_fry_1997", "pope97.txt"), ("smith_baker_1981", "smith81.txt"),
        ("bricaud_1998", "aph_bricaud_1998.txt")]}
    json.dump({"generator": "layers/ocean/tools/make_refs.py (bio_optics.py, gordon88 + mg09)",
               "sources_sha256": srcs, "rows": rows}, open(OUT, "w"), indent=1)
    print("wrote", os.path.abspath(OUT), len(rows))


if __name__ == "__main__":
    main()
