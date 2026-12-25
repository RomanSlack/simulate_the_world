#!/usr/bin/env python3
"""Engine (ray-bench) against the spectral reference (skylight_ref.py), ray by ray.

    python3 skylight_compare.py ENGINE_RAYS.json [--all]
"""
import json
import sys

import numpy as np

import sky_mc as S

LUM = np.array([0.2126729, 0.7151522, 0.0721750])


def load(engine):
    ref = {}
    for l in (S.WORK / "ref.jsonl").read_text().splitlines():
        r = json.loads(l)
        ref[r["id"]] = r
    eng = {r["id"]: r for r in json.loads(open(engine).read())}
    return [(ref[k], eng[k]) for k in eng if k in ref]


def main():
    rows = load(sys.argv[1])
    groups = {}
    for r, e in rows:
        a, b = np.array(e["rgb"]), np.array(r["rgb"])
        q = a / b
        y = a @ LUM / (b @ LUM)
        key = (r["kind"], r["aod"], r["sun"], r["alt"])
        groups.setdefault(key, []).append((y, q, r))
        if "--all" in sys.argv:
            t = "" if r["kind"] == "sky" else f"  T {np.round(np.array(e['trans']) / np.array(r['trans_rgb']), 3)} L/ref"
            print(f"{r['id']:36s} Y {y:.3f}  rgb {q.round(3)}  B/G {q[2] / q[1]:.3f} R/G {q[0] / q[1]:.3f}  se {r['se_rgb'][1] / b[1]:.3f}{t}")
    print("kind aod sun alt : mean Y ratio, rms, mean R/G ratio, mean B/G ratio (engine / reference)")
    for k, v in sorted(groups.items(), key=str):
        y = np.array([x[0] for x in v]); q = np.array([x[1] for x in v])
        print(k, f"{y.mean():.3f}  {np.sqrt(((y - 1) ** 2).mean()):.3f}  {(q[:, 0] / q[:, 1]).mean():.3f}  {(q[:, 2] / q[:, 1]).mean():.3f}")


if __name__ == "__main__":
    main()
