"""ocean.rrs_vs_nomad: predict Rrs from NOMAD in situ chlorophyll, compare with NOMAD Rrs.

Usage: python nomad_eval.py [--write-subset [PATH]] [--variants]
NOMAD v2.0 ALPHA (Werdell and Bailey 2005), from SeaBASS. Rrs = Lw / Es.
NOMAD is "research use only", so neither the source nor the subset is in git:
the source is read from $STW_DATA/raw/ocean/nomad_v2/ and the subset that
`ocean-bench nomad` reads is written to $STW_DATA/refs/ocean/nomad_case1.csv
(manifest with URL, licence, row count and sha256:
bench/refs/public/ocean/nomad_case1.manifest.json).
Case-1 proxy: ETOPO2 water depth > 200 m (the depth > 1000 m subset is also reported).
Chlorophyll: HPLC chl_a when present, else fluorometric chl.
Bands: 443; 550 (else 555) for the engine's 547/550; 665 (else 670) for 667.
"""
import argparse
import json
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bio_optics as bo  # noqa: E402

NOMAD = os.path.join(bo.RAW, "nomad_v2", "nomad_seabass_v2.a_2008200.txt")
SUBSET = os.path.join(bo.DATA, "refs", "ocean", "nomad_case1.csv")
BANDS = {"443": [443], "547": [550, 555], "667": [665, 670]}


def load_nomad():
    if not os.path.exists(NOMAD):
        sys.exit(f"nomad_eval: {NOMAD} not found. NOMAD v2.0 ALPHA is research-use data kept outside git; "
                 "download https://seabass.gsfc.nasa.gov/wiki/NOMAD/nomad_seabass_v2.a_2008200.txt ("
                 "sha256 in bench/refs/public/ocean/nomad_case1.manifest.json) into that directory.")
    lines = open(NOMAD).read().splitlines()
    fields = [l for l in lines if l.startswith("/fields=")][0][8:].split(",")
    col = {k: i for i, k in enumerate(fields)}
    rows = [l.split(",") for l in lines if not l.startswith(("/", "!"))]
    out = []
    for r in rows:
        def f(k):
            return float(r[col[k]])
        chl = f("chl_a") if f("chl_a") > 0 else f("chl")
        if not (chl > 0):
            continue
        rec = {"id": int(f("id")), "lat": f("lat"), "lon": f("lon"), "depth": f("etopo2"), "chl": chl,
               "chl_src": "hplc" if f("chl_a") > 0 else "fluor", "cruise": r[col["cruise"]]}
        for name, wls in BANDS.items():
            for wl in wls:
                lw, es = f(f"lw{wl}"), f(f"es{wl}")
                if lw > 0 and es > 0:
                    rec[f"rrs{name}"] = lw / es
                    rec[f"wl{name}"] = wl
                    break
        out.append(rec)
    return out


def evaluate(recs, g="gordon88", cdom="mm01"):
    res = {}
    for name in BANDS:
        sel = [r for r in recs if f"rrs{name}" in r]
        pred = np.array([bo.rrs_deep(r[f"wl{name}"], r["chl"], g, cdom) for r in sel])
        meas = np.array([r[f"rrs{name}"] for r in sel])
        apd = np.abs(pred - meas) / meas * 100.0
        bias = np.median((pred - meas) / meas) * 100.0
        res[name] = {"n": len(sel), "median_apd_pct": round(float(np.median(apd)), 2),
                     "median_bias_pct": round(float(bias), 2)}
    return res


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--write-subset", nargs="?", const=SUBSET)
    ap.add_argument("--variants", action="store_true")
    args = ap.parse_args()
    recs = load_nomad()
    deep = [r for r in recs if r["depth"] > 200]
    deep1k = [r for r in recs if r["depth"] > 1000]
    variants = [("gordon88", "mm01")]
    if args.variants:
        variants += [("lee02", "mm01"), ("gordon88", "mg09"), ("lee02", "mg09")]
    report = {}
    for g, c in variants:
        report[f"{g}+{c}"] = {"case1_depth_gt_200m": evaluate(deep, g, c), "depth_gt_1000m": evaluate(deep1k, g, c),
                              "all": evaluate(recs, g, c)}
    print(json.dumps(report, indent=1))
    if args.write_subset:
        os.makedirs(os.path.dirname(os.path.abspath(args.write_subset)), exist_ok=True)
        with open(args.write_subset, "w") as fh:
            fh.write("# NOMAD v2.0 ALPHA subset for ocean.rrs_vs_nomad (Werdell and Bailey 2005, RSE 98; SeaBASS, NASA OBPG).\n")
            fh.write("# Publicly available, research use only; acknowledge the individual data contributors and SeaBASS.\n")
            fh.write("# Source sha256 2ae3ef2e94d32c3c65274dd57141ec892977707f52ade665978174a7f2ec2d3f; "
                     "written by layers/ocean/tools/nomad_eval.py.\n")
            fh.write("# Rows: ETOPO2 depth > 200 m. chl mg m^-3 (HPLC if present else fluorometric); "
                     "rrs = Lw/Es (sr^-1); wl nm; -1 = missing.\n")
            fh.write("id,depth_m,chl,wl443,rrs443,wl547,rrs547,wl667,rrs667\n")
            for r in deep:
                vals = [r["id"], f'{r["depth"]:.0f}', f'{r["chl"]:.5g}']
                for name in BANDS:
                    vals += [r.get(f"wl{name}", -1), f'{r.get(f"rrs{name}", -1):.6g}']
                fh.write(",".join(str(v) for v in vals) + "\n")


if __name__ == "__main__":
    main()
