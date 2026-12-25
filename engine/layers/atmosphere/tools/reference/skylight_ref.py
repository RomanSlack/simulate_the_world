#!/usr/bin/env python3
"""The scout-skylight reference table: sky_mc.py at the swarm's cases, one JSON line per ray.

    nice -n 19 python3 skylight_ref.py run     # resumable; $STW_DATA/derived/atmosphere/skylight/ref.jsonl
    nice -n 19 python3 skylight_ref.py heldout # sun 73, 2, -3 at AOD 0.05, never used by a fit: heldout.jsonl

Sky: zenith, 45 deg and the horizon (89.5 deg) at relative azimuths 30, 90, 180 from the sun,
sun elevation 60, 20, 5, 0, -6 deg (geometric), eye at 1,300 m (ground) and 3,000 m above a
1,300 m valley floor. Aerial perspective: level rays from 1,301.7 m and 3,000 m over 5, 15, 50 km.
Aerosol: OPAC continental clean at AOD 0.050 (the engine's clean summer) and 0 (molecules only).
Ground albedo 0.15.
"""
import json
import sys

import numpy as np

import sky_mc as S

OUT = S.WORK / "ref.jsonl"
SUNS = [60, 20, 5, 0, -6]
EYES = {1300: 0.0017, 3000: 1.7}
RAYS = [(0.0, 90.0)] + [(z, a) for z in (45.0, 89.5) for a in (30.0, 90.0, 180.0)]
HELDOUT = [73, 2, -3]
PHOTONS = {73: 60_000, 60: 60_000, 20: 80_000, 5: 150_000, 2: 200_000, 0: 200_000, -3: 300_000, -6: 400_000}


def cases(suns, aods):
    for aod in aods:
        for alt in EYES:
            for e in suns:
                for z, a in RAYS:
                    yield {"kind": "sky", "aod": aod, "alt": alt, "sun": e, "zen": z, "raz": a}
                for d in (5.0, 15.0, 50.0):
                    for a in (30.0, 90.0, 180.0):
                        if e >= 0:
                            yield {"kind": "path", "aod": aod, "alt": alt, "sun": e, "zen": 90.0, "raz": a, "km": d}


def run(out=OUT, suns=SUNS, aods=(0.050, 0.0)):
    done = {json.loads(l)["id"] for l in out.read_text().splitlines()} if out.exists() else set()
    atms = {}
    for c in cases(suns, aods):
        cid = "_".join(str(v) for v in c.values())
        if cid in done:
            continue
        k = c["aod"]
        if k not in atms:
            atms[k] = S.Atmosphere(1.3, max(k, 1e-6), 0.15)
        q = S.path(atms[k], c["sun"], c["zen"], c["raz"], EYES[c["alt"]], c.get("km", 1e9), PHOTONS[c["sun"]])
        y, rgb = S.rgb(q["total"])
        _, b = S.rgb(q["batches"])
        r = {"id": cid, **c, "rgb": rgb.tolist(), "se_rgb": (b.std(0, ddof=1) / 5).tolist()}
        for t in ("rayleigh1", "aerosol1", "multi"):
            r[t] = S.rgb(q[t])[1].tolist()
        r["trans_rgb"] = (S.rgb(q["trans"])[1] / S.rgb(np.ones(len(S.WL)))[1]).tolist()
        r["spectral"] = q["total"].tolist()
        r["trans_spectral"] = q["trans"].tolist()
        with out.open("a") as f:
            f.write(json.dumps(r) + "\n")
        print(cid, np.round(rgb, 4), "se", round(float(b.std(0, ddof=1)[1] / 5 / rgb[1]), 4), flush=True)


if __name__ == "__main__":
    if sys.argv[1:] == ["run"]:
        run()
    if sys.argv[1:] == ["heldout"]:
        run(S.WORK / "heldout.jsonl", HELDOUT, (0.050,))
