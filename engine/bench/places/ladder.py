#!/usr/bin/env python3
"""One patch of meadow seen from 5 to 500 m along the same direction, exposure held.

ladder.py OUT STW_BIN LAT,LON [stw flags]   (pod; called by albion.sh)

Pixels are assigned to the patch by unprojecting vis.depth, so terrain height errors in the pose do
not matter. Prints the linear mean colour of the patch per distance with and without flowers.
Known limit: color.hdr holds the air between eye and ground, a few per cent at 500 m.
"""
import json, math, os, subprocess, sys
import numpy as np

out, binary, at = sys.argv[1:4]
flags = sys.argv[4:]
lat, lon = map(float, at.split(","))
HEAD, DIST = 165.0, [5, 10, 20, 30, 40, 50, 60, 90, 150, 300, 500]
R = 5.0  # patch radius, m
E2 = 0.00669437999014


def ecef(la, lo, h):
    la, lo = math.radians(la), math.radians(lo)
    n = 6378137.0 / math.sqrt(1 - E2 * math.sin(la) ** 2)
    return np.array([(n + h) * math.cos(la) * math.cos(lo), (n + h) * math.cos(la) * math.sin(lo), (n * (1 - E2) + h) * math.sin(la)])


def run(name, pitch, extra):
    d = f"{out}/{name}"
    os.makedirs(d, exist_ok=True)
    poses = []
    for r in DIST:
        back = r * math.cos(math.radians(pitch))
        la = lat - back * math.cos(math.radians(HEAD)) / 111050.0
        lo = lon - back * math.sin(math.radians(HEAD)) / (111320.0 * math.cos(math.radians(lat)))
        poses.append(f"d{r}:{la:.7f},{lo:.7f},{HEAD},{-pitch}:{max(r * math.sin(math.radians(pitch)), 1.2):.2f}:50")
    env = dict(os.environ, STW_DUMP_LIGHT="4")
    cmd = ["tools/gpu-lock", "--shared", "timeout", "600", binary, "--headless", "--no-hud", "--size", "1280x720", "--shots", "0", "--warm", "60",
           "--shots-dir", d, "--stand", f"{lat},{lon},{HEAD},{-pitch}", "--utc", "2017-07-21T15:30", "--exif", "8,0.004,100", "--wb", "d65",
           "--grass", "--materials", "analytic", "--poses", ";".join(poses)] + extra + flags
    rc = 0
    if not os.path.exists(f"{d}/d{DIST[-1]}-shot-00000.view.json"):  # finished frames are kept: a rerun only evaluates
        with open(f"{d}/log.txt", "w") as f:
            rc = subprocess.run(cmd, env=env, stdout=f, stderr=subprocess.STDOUT).returncode
    if rc:
        print("FAIL", name, open(f"{d}/log.txt").read()[-400:])
        return {}
    res, centre = {}, None
    up = ecef(lat, lon, 1.0) - ecef(lat, lon, 0.0)
    axis = ecef(lat, lon, 0.0)
    for r in DIST:
        s = f"{d}/d{r}-shot-00000."
        v = json.load(open(s + "view.json"))
        w, h = v["w"], v["h"]
        hdr = np.fromfile(s + "hdr.f16x4", "<f2").reshape(h, w, 4)[..., :3].astype(float)
        z = np.fromfile(s + "depth.f32", "<f4").reshape(h, w).astype(float)
        inv = np.linalg.inv(np.array(v["view_proj_rte_cols"]).reshape(4, 4).T)
        x, y = np.meshgrid((np.arange(w) + 0.5) / w * 2 - 1, 1 - (np.arange(h) + 0.5) / h * 2)
        p = np.stack([x, y, np.maximum(z, 1e-30), np.ones_like(x)], -1) @ inv.T
        rel = p[..., :3] / p[..., 3:] + (np.array(v["camera_ecef"]) - axis)
        side = rel - (rel @ up)[..., None] * up
        m = (z > 0) & (np.linalg.norm(side, axis=-1) < R)
        if m.sum() > 30:
            res[r] = (hdr[m].mean(0), int(m.sum()))
    return res


for label, pitch in (("steep", 45.0), ("low", 14.0)):
    a, b = run(label, pitch, []), run(label + "-none", pitch, ["--no-flowers"])
    print(f"{label}: view {pitch:.0f} deg below the horizon, patch radius {R:.0f} m, linear colour")
    for r in DIST:
        if r in a and r in b:
            c, n = a[r]
            q = b[r][0]
            print(f"  {r:4d} m  Y {c @ [.2126, .7152, .0722]:.4f}  r/g {c[0] / c[1]:.3f}  b/g {c[2] / c[1]:.3f}   no flowers Y {q @ [.2126, .7152, .0722]:.4f} r/g {q[0] / q[1]:.3f} b/g {q[2] / q[1]:.3f}   px {n}", flush=True)
