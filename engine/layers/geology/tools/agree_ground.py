#!/usr/bin/env python3
"""Does the ground a rock cell is drawn with keep the measured albedo, at every field level?

Per cell of the rock field (levels 18 to 12) and the measured albedo on the same grid: the mean the
resolve draws, f a_rock + (1 - f) a_rest, by rock_unmix.slang and the pocket colour app.slang puts
over a_rest. Compared with the albedo itself (what is drawn without rock, and outside the field) and
between levels over the same ground. A numpy twin of those lines; crowns, walls and stones are left out.

Usage: agree_ground.py [rock dir] [albedo dir]"""
import json, os, struct, sys
from pathlib import Path
import numpy as np

D = Path(os.environ.get("STW_DATA", "/data/stw")) / "derived"
ROCK = Path(sys.argv[1]) if len(sys.argv) > 1 else D / "geology/rock/v21q"
ALB = Path(sys.argv[2]) if len(sys.argv) > 2 else D / "terrain/albedo/v5-june"
Y = np.array([0.2126, 0.7152, 0.0722])
POCKET = np.array([0.150, 0.124, 0.076])  # app.slang, mix.a_rest
NAMES = ["none", "unconsolidated", "quartzite", "carbonate", "shale", "granite", "volcanic", "metamorphic", "other"]

idx = json.loads((ROCK / "index.json").read_text())
ends = np.zeros((9, 4))
for k, name in enumerate(idx["lithology"]):
    if name in idx["end_members"]:
        ends[k] = [*idx["end_members"][name]["rgb"], 1.0]
canopy = np.array(idx["conifer_canopy_rgb"])


def pages(path, magic, side, dtype, per):
    b = path.read_bytes()
    assert b[:8] == magic, path
    level, n, _ = struct.unpack("<III", b[8:20])
    keys = np.frombuffer(b, "<u4", 3 * n, 20).reshape(n, 3)
    return level, keys, np.frombuffer(b, dtype, offset=20 + 12 * n).reshape(n, side, side, per)


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def load(level):
    """Cells with a field and an albedo: key of the cell, f, lithology, class, rho."""
    r = next(l for l in idx["levels"] if l["level"] == level)
    _, rk, rc = pages(ROCK / r["file"], b"STWRPG01", 64, "<u4", 1)
    a = next(l for l in json.loads((ALB / "index.json").read_text())["levels"] if l["level"] == level)
    _, ak, ac = pages(ALB / a["file"], b"STWAPG01", 68, "<u2", 4)
    at = {tuple(k): n for n, k in enumerate(ak.tolist())}
    out = []
    jj, ii = np.mgrid[0:64, 0:64]
    for n, key in enumerate(rk.tolist()):
        if tuple(key) in at:
            s = ac[at[tuple(key)], 2:66, 2:66] / 65535.0
            w = rc[n, :, :, 0]
            m = s[..., 3] > 0.99
            cell = ((key[1] * 64 + ii).astype(np.int64) << 32) | (key[2] * 64 + jj)
            out.append(np.c_[cell[m], (w[m] & 255) / 255.0, (w[m] >> 24) & 15, w[m] >> 31, s[m][:, :3]])
    v = np.concatenate(out)
    return np.concatenate([c[:, 0] for c in [v]]).astype(np.int64), v[:, 1], v[:, 2].astype(int), v[:, 3].astype(int), v[:, 4:7]


def drawn(f, lith, cls, rho):
    """rock_unmix (k = 1) and the resolve's pocket colour; the mean over the cell."""
    ar, ok = ends[lith, :3], (ends[lith, 3] > 0.5) & (f > 0) & (lith > 0)
    g, r = np.minimum(f, 0.97)[:, None], np.maximum(rho, 1e-4)
    rest0 = np.clip((r - g * ar) / (1 - g), 0.5 * r, 1.5 * r)
    m = (g * ar + (1 - g) * canopy) @ Y
    s = np.clip((r @ Y) / np.maximum(m, 1e-4), 0.25, 4.0)
    one = (cls == 1)[:, None]
    rock = np.where(one, ar * np.clip(np.sqrt(s), 0.8, 1.25)[:, None], ar)
    rest = np.where(one, r, rest0)
    pocket = rest + (POCKET - rest) * smooth(0.12, 0.6, f)[:, None]
    unmixed = g * rock + (1 - g) * rest
    return np.where(ok[:, None], g * rock + (1 - g) * pocket, rho), np.where(ok[:, None], unmixed, rho), ok


key, f, lith, cls, rho = load(18)
d, u, ok = drawn(f, lith, cls, rho)
print(f"{ROCK.name} on {ALB.name}: {len(f)} level 18 cells, {ok.sum()} draw rock")
print("\nrock type      class  f          cells   area m of f | measured rgb | drawn over measured r g b | the same without the pocket colour")
for l in range(1, 9):
    for c in (0, 1):
        for lo, hi in ((0.0, 0.12), (0.12, 0.35), (0.35, 0.6), (0.6, 1.01)):
            q = (lith == l) & (cls == c) & (f > lo) & (f <= hi)
            if q.sum() > 200:
                a, b, e = rho[q].mean(0), d[q].mean(0) / rho[q].mean(0), u[q].mean(0) / rho[q].mean(0)
                tag = "" if ends[l, 3] > 0.5 else "  NO END MEMBER: never drawn as rock"
                print(f"{NAMES[l]:14} {c}  {lo:.2f}-{min(hi, 1):.2f} {q.sum():8d}  {f[q].mean():.3f} | {a[0]:.3f} {a[1]:.3f} {a[2]:.3f} | {b[0]:.3f} {b[1]:.3f} {b[2]:.3f} | {e[0]:.3f} {e[1]:.3f} {e[2]:.3f}{tag}")

print("\nthe same ground read at a coarser level: ground with f > 0.12 at level 15 (300 m cells)")
print("level  cell m   f mean   drawn rgb            over level 18")
sh = 3
par = ((key >> 32 >> sh) << 32) | ((key & 0xFFFFFFFF) >> sh)
k15, f15, *_ = load(15)
want = np.sort(k15[f15 > 0.12])
sel = np.isin(par, want)
base = None
for level in range(18, 11, -1):
    k, fl, li, cl, rh = (key, f, lith, cls, rho) if level == 18 else load(level)
    i, j = k >> 32, k & 0xFFFFFFFF
    if level >= 15:
        q = np.isin(((i >> (level - 15)) << 32) | (j >> (level - 15)), want)
        w = np.ones(q.sum())
    else:  # weight a coarse cell by the wanted level 15 cells in it
        p, n = np.unique(((want >> 32 >> (15 - level)) << 32) | ((want & 0xFFFFFFFF) >> (15 - level)), return_counts=True)
        q = np.isin(k, p)
        w = n[np.searchsorted(p, k[q])].astype(float)
    if q.any():
        x = np.average(drawn(fl[q], li[q], cl[q], rh[q])[0], axis=0, weights=w)
        base = x if base is None else base
        print(f"{level}  {38.2 * 2 ** (18 - level):7.0f}   {np.average(fl[q], weights=w):.3f}   {x[0]:.4f} {x[1]:.4f} {x[2]:.4f}   {x[0] / base[0]:.3f} {x[1] / base[1]:.3f} {x[2] / base[2]:.3f}")
