"""Cross-profiles of mapped fault scarps in 1 m lidar.

    python scan.py faults.json OUT.jsonl TILE.tif [TILE.tif ...]

faults.json: Utah Geological Survey "QuaternaryFaults" layer 0, outSR=26912. Every 40 m along a trace
younger than 15 ka, the mean of an 8 m wide strip across it, 60 m to each side, is written as one line.
Split test/fit by 1 km square as in landform_stats.py: (E_km + N_km) % 3 == 0 is test.
"""
import json
import sys

import numpy as np
import tifffile

HALF, STEP, WIDE = 60, 40.0, 8
DIRS = dict(North=(0, 1), South=(0, -1), East=(1, 0), West=(-1, 0), Northeast=(1, 1), Northwest=(-1, 1),
            Southeast=(1, -1), Southwest=(-1, -1))


def tile(path):
    if path.endswith(".npz"):                      # a cut-out: h, dx, e0, n0
        c = np.load(path)
        return c["h"], *(float(c[k]) for k in ("dx", "e0", "n0"))
    with tifffile.TiffFile(path) as t:
        p = t.pages[0]
        dx, tie = p.tags["ModelPixelScaleTag"].value[0], p.tags["ModelTiepointTag"].value
        h = p.asarray().astype(np.float32)
    h[(h < -500) | (h > 9000)] = np.nan
    return h, dx, tie[3], tie[4]


def sample(h, dx, e0, n0, e, n):
    x, y = (e - e0) / dx - .5, (n0 - n) / dx - .5
    i, j = np.floor(x).astype(int), np.floor(y).astype(int)
    ok = (i >= 0) & (j >= 0) & (i < h.shape[1] - 1) & (j < h.shape[0] - 1)
    i, j = np.where(ok, i, 0), np.where(ok, j, 0)
    u, v = x - i, y - j
    z = (h[j, i] * (1 - u) + h[j, i + 1] * u) * (1 - v) + (h[j + 1, i] * (1 - u) + h[j + 1, i + 1] * u) * v
    return np.where(ok, z, np.nan)


if __name__ == "__main__":
    lines = [(a["attributes"], np.array(p)) for a in json.load(open(sys.argv[1]))["features"]
             for p in a["geometry"]["paths"] if a["attributes"]["FaultAge"] == "<15,000"]
    out, s = open(sys.argv[2], "a"), np.arange(-HALF, HALF + 1.0)
    w = np.arange(WIDE) - (WIDE - 1) / 2
    for path in sys.argv[3:]:
        h, dx, e0, n0 = tile(path)
        for a, p in lines:
            if (p[:, 0].max() < e0 or p[:, 0].min() > e0 + h.shape[1] * dx or p[:, 1].max() < n0 - h.shape[0] * dx
                    or p[:, 1].min() > n0):
                continue
            seg = np.hypot(*np.diff(p, axis=0).T)
            c = np.r_[0, np.cumsum(seg)]
            for t in np.arange(STEP / 2, c[-1], STEP):
                q = lambda d: np.array([np.interp(t + d, c, p[:, k]) for k in (0, 1)])
                m, d = q(0), q(10) - q(-10)
                d /= np.hypot(*d) + 1e-9
                f = np.array([d[1], -d[0]])            # across the trace, turned to the down-dropped side
                if f @ np.array(DIRS.get((a["DipDirection"] or "West").strip(), (-1, 0))) < 0:
                    f = -f
                e, n = m[0] + f[0] * s[:, None] + d[0] * w, m[1] + f[1] * s[:, None] + d[1] * w
                z = sample(h, dx, e0, n0, e, n).mean(1)
                if np.isfinite(z).all():
                    out.write(json.dumps(dict(
                        tile=path.split("/")[-1][:28], id=a["OBJECTID"], t=round(float(t)), e=round(float(m[0]), 1), n=round(float(m[1]), 1),
                        f=[round(float(v), 3) for v in f], sec=a["SectionName"], scale=a["MappedScale"], dip=a["DipDirection"],
                        split="test" if (int(m[0] // 1000) + int(m[1] // 1000)) % 3 == 0 else "fit",
                        z=[round(float(v), 2) for v in z])) + "\n")
                    out.flush()
        print(path, flush=True)
