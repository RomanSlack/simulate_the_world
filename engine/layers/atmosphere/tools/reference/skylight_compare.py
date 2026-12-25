#!/usr/bin/env python3
"""Engine (ray-bench) against the spectral reference (skylight_ref.py).

    python3 skylight_compare.py ENGINE_RAYS.json [OTHER.json ...] [--all] [--aod 0.05] [--alt 1300]

Per group (sun elevation x high sky, horizon, haze path): the mean of engine / reference for
luminance, r/g and b/g and, in brackets, their rms error in percent. Suns 73, 2 and -3 are held
out: no fit has seen them (heldout.jsonl). `--all` prints every ray of the first file.
"""
import json
import os
import sys
from pathlib import Path

import numpy as np

WORK = Path(os.environ.get("STW_DATA", "/data/stw")) / "derived/atmosphere/skylight"

LUM = np.array([0.2126729, 0.7151522, 0.0721750])


def load(engine):
    ref = {}
    for f in ("ref.jsonl", "heldout.jsonl"):
        if (WORK / f).exists():
            ref |= {r["id"]: r for r in map(json.loads, open(WORK / f))}
    return [(ref[e["id"]], e) for e in json.loads(open(engine).read()) if e["id"] in ref]


def group(r):
    return "haze" if r["kind"] == "path" else "high sky" if float(r["zen"]) < 80 else "horizon"


def errors(rows):
    """[ray][Y, r/g, b/g] engine / reference."""
    a, b = (np.array([x[i]["rgb"] for x in rows]) for i in (1, 0))
    return np.stack([a @ LUM / (b @ LUM), a[:, 0] / a[:, 1] / (b[:, 0] / b[:, 1]), a[:, 2] / a[:, 1] / (b[:, 2] / b[:, 1])], 1)


def main():
    a = sys.argv[1:]
    aod = float(a[a.index("--aod") + 1]) if "--aod" in a else None
    alt = float(a[a.index("--alt") + 1]) if "--alt" in a else None
    files = [x for x in a if x.endswith(".json")]
    sets = {f: [x for x in load(f) if aod in (None, x[0]["aod"]) and alt in (None, x[0]["alt"])] for f in files}
    if "--all" in a:
        for (r, _), q in zip(sets[files[0]], errors(sets[files[0]])):
            print(f"{r['id']:36s} Y {q[0]:.3f}  r/g {q[1]:.3f}  b/g {q[2]:.3f}")
    keys = sorted({(-r["sun"], group(r)) for r, _ in sets[files[0]]})
    print("engine / reference: mean (rms error %)")
    print(f"{'':16s}" + "".join(f"{f.split('/')[-1][:30]:^42s}" for f in files))
    print(f"{'':16s}" + "".join(f"{'Y':^14s}{'r/g':^14s}{'b/g':^14s}" for _ in files))
    for s, k in keys:
        line = f"{-s:4g} {k:11s}"
        for f in files:
            q = errors([x for x in sets[f] if (-x[0]["sun"], group(x[0])) == (s, k)])
            line += "".join(f" {m:.3f} ({100 * e:4.1f}) " for m, e in zip(q.mean(0), np.sqrt(((q - 1) ** 2).mean(0))))
        print(line)


if __name__ == "__main__":
    main()
