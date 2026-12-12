"""`lakes.lod_radiance_delta` on bench/scenes/lakes/lod-pair-gsl (water-lakes-0005).

  python3 layers/water-lakes/tools/lod_pair.py render OUT SET [--quick]   (GPU machine, repo root)
  python3 layers/water-lakes/tools/lod_pair.py score OUT SET [--grazing]

SET is `far` (camera 1,000 m over Gilbert Bay, 200 m cells from 0.5 to 6 km: the cascades
are mostly faded by footprint here) or `eye` (standing in Gilbert Bay, eye 1.8 m above the
water, pitch -5 deg: resolved waves out to the grazing rows; cells are the 7 full-width log2
range bands from 40 m to 5.1 km, nearer cells being smaller than the 10 m/s peak wavelength
of about 20 m, where no single wave field can match a mean). The metric needs both to pass.

render: for every case (sun 60 / 30 deg, wind 5 / 10 m/s, heading toward the sun / 90 deg
right of it) two arms of the same camera, waves on and STW_LAKES_WAVES=0, each one shared
GPU-lock hold. score: inverts the StandIn response (sRGB, then the 1.4 shoulder) to the
linear signal, maps pixels to 200 m water cells by ray-plane intersection and compares the
arms per cell. --grazing also scores the eye-height Gilbert Bay views of
tools/wave_shots.sh (out/waves_v) per 30-row band, as a diagnostic outside the metric.
"""
import json
import math
import os
import subprocess
import sys

import numpy as np
from PIL import Image

# (lat, lon, --eye above the bed, height above the water, pitch, fov_y); the GSL bed is the
# flattened DEM water lowered 1.2 m, so --eye 3 stands 1.8 m above the water.
SETS = {"far": (41.03, -112.50, 1000.0, 1001.2, -35.0, 60.0), "eye": (40.95, -112.35, 3.0, 1.8, -5.0, 40.0)}
SUNS = {"sun60": ("2026-06-21T17:35", 117.0), "sun30": ("2026-06-21T14:53", 84.0)}
WINDS = {"w5": "3.536,-3.536", "w10": "7.071,-7.071"}
HEADINGS = {"tosun": 0.0, "right": 90.0}
FRAMES = {"far": 3, "eye": 6}
SHUTTER, LO = 0.0025, 32.0  # f/8, 1/400 s, ISO 100, plus a 5 EV shorter exposure
CELL, RMIN, RMAX, MINPX = 200.0, 500.0, 6000.0, 64


def cases():
    for s, (utc, az) in SUNS.items():
        for w, wind in WINDS.items():
            for h, dh in HEADINGS.items():
                yield f"{s}_{w}_{h}", utc, wind, (az + dh) % 360.0


def render(out, st, quick):
    lat, lon, eye, _, pitch, fov = SETS[st]
    stw = os.path.join(os.environ.get("CARGO_TARGET_DIR", "target"), "release", "stw")
    size = "960x540" if quick else "1920x1080"
    for name, utc, wind, heading in cases():
        if os.environ.get("LOD_CASES") and name not in os.environ["LOD_CASES"].split(","):
            continue
        for arm in ("on", "off"):
            env = dict(os.environ, STW_LAKES_WIND=wind)
            if arm == "off":
                env["STW_LAKES_WAVES"] = "0"
            for sfx, shutter in (("", SHUTTER), ("_lo", SHUTTER / LO)):
                cmd = ["tools/gpu-lock", "--shared", "timeout", "280", "nice", "-n", "19", stw, "--headless", "--no-hud",
                       "--size", size, "--utc", utc, "--exif", f"8,{shutter},100", "--wb", "d65", "--fov", str(fov),
                       "--eye", str(eye), "--stand", f"{lat},{lon},{heading},{pitch}", "--warm", "60", "--shots", ",".join(str(k) for k in range(FRAMES[st])),
                       "--shots-dir", f"{out}/{st}_{name}_{arm}{sfx}"]
                subprocess.run(cmd, env=env, check=True, stderr=subprocess.DEVNULL)
            print("rendered", name, arm, flush=True)


def linear(path):
    a = np.asarray(Image.open(path)).astype(np.float64) / 255.0
    s = np.where(a <= 0.04045, a / 12.92, ((a + 0.055) / 1.055) ** 2.4)
    k = 1.0 - math.exp(-1.4)
    return (-np.log(np.clip(1.0 - s * k, 1e-6, None)) / 1.4).mean(axis=2)


def hdr(path):
    """Linear signal merged from the still and its 1/LO exposure (path with `_lo`): the
    short exposure where any channel of the long one is at 240 or above, so sun glint is
    not clipped (clipping hid 25 to 32% of the glint pixels at one exposure)."""
    hi = np.asarray(Image.open(path)).max(axis=2) >= 240
    lo = path.replace("_on/", "_on_lo/").replace("_off/", "_off_lo/")
    return np.where(hi, linear(lo) * LO, linear(path))


def cells(h, w, st):
    """Cell index per pixel (-1 outside the scored range) for the pitched pinhole camera."""
    _, _, _, hw, pitch, fov = SETS["eye" if st == "near" else st]
    t = math.tan(math.radians(fov) / 2.0)
    j, i = np.mgrid[0:h, 0:w]
    x = (2.0 * (i + 0.5) / w - 1.0) * t * w / h
    y = (1.0 - 2.0 * (j + 0.5) / h) * t
    p = math.radians(pitch)
    fwd_h = math.cos(p) - y * math.sin(p)   # horizontal component along the heading
    down = -(math.sin(p) + y * math.cos(p))  # downward component
    ok = down > 1e-6
    s = np.where(ok, hw / np.where(ok, down, 1.0), np.inf)
    along, across = s * fwd_h, s * x
    rng = np.hypot(along, across)
    if st == "far":
        return np.where(ok & (rng >= RMIN) & (rng <= RMAX),
                        np.floor(along / CELL).astype(np.int64) * 1000 + np.floor(across / CELL).astype(np.int64) + 500, -1)
    if st == "near":
        return np.where(ok & (rng >= 5.0) & (rng < 40.0), 0, -1)
    band = np.floor(np.log2(np.where(ok, rng, 1.0) / 40.0)).astype(np.int64)
    return np.where(ok & (band >= 0) & (band < 7), band, -1)


def score(out, st, grazing):
    rel, per_case = [], {}
    for name, _, _, _ in cases():
        on = [hdr(f"{out}/{st}_{name}_on/shot-0000{k}.ppm") for k in range(FRAMES[st])]
        off = [hdr(f"{out}/{st}_{name}_off/shot-0000{k}.ppm") for k in range(FRAMES[st])]
        a, b = np.mean(on, axis=0), np.mean(off, axis=0)
        idx = cells(*a.shape, st)
        r = []
        for c in np.unique(idx[idx >= 0]):
            m = idx == c
            if m.sum() >= MINPX:
                r.append(a[m].mean() / b[m].mean() - 1.0)
        r = np.array(r)
        rel.extend(np.abs(r))
        near = None
        if st == "eye":  # diagnostic: 5 to 40 m, cells smaller than the peak wave (not in the metric)
            rr = cells(*a.shape, "near")
            m = rr >= 0
            near = round(float(a[m].mean() / b[m].mean() - 1.0), 4)
        per_case[name] = {"cells": len(r), "mean_abs": round(float(np.abs(r).mean()), 4), "p95_abs": round(float(np.percentile(np.abs(r), 95)), 4),
                          "bias": round(float(r.mean()), 4), "range": [round(float(r.min()), 4), round(float(r.max()), 4)], "near_5_40m": near}
    rel = np.array(rel)
    res = {"set": st, "lakes.lod_radiance_delta": {"mean": round(float(rel.mean()), 4), "p95": round(float(np.percentile(rel, 95)), 4), "cells": len(rel),
                                        "pass": bool(rel.mean() <= 0.03 and np.percentile(rel, 95) <= 0.08)}, "cases": per_case}
    if grazing:
        g = {}
        for v in ("gsl_wade", "utah_wade"):
            rows = []
            for f in ("00000", "00004", "00008", "00012", "00016", "00020"):
                a, b = linear(f"out/waves_v/{v}_on/shot-{f}.ppm"), linear(f"out/waves_v/{v}_off/shot-{f}.ppm")
                rows.append([a[y:y + 30].mean() / b[y:y + 30].mean() - 1 for y in range(290, 720, 30)])
            g[v] = [round(float(x), 3) for x in np.mean(rows, axis=0)]
        res["grazing_bands_eye_height"] = g
    print(json.dumps(res, indent=1))
    with open(f"{out}/lod_pair_{st}.json", "w") as f:
        json.dump(res, f, indent=1)


if __name__ == "__main__":
    if sys.argv[1] == "render":
        render(sys.argv[2], sys.argv[3], "--quick" in sys.argv)
    else:
        score(sys.argv[2], sys.argv[3], "--grazing" in sys.argv)
