"""Looks for badlands in the lidar and measures them (docs/research/landforms/badlands.md).

    landform_badlands.py find OUT                  rank 128 m windows by fine relief left on the 32 m surface
    landform_badlands.py cut OUT FILE,E,N ...      coarse fields of chosen windows for the Rust harness
    landform_badlands.py compare OUT               lidar against OUT/*.dh.f32: numbers and hillshades

The coarse surface is the 32 m block means under a cubic spline, for lidar and generator alike.
"""
import glob
import json
import os
import sys

import numpy as np
import scipy.ndimage as nd
from PIL import Image

from landform_stats import load, octaves, slopes

DIR = "/root/l6/lidar/"
FILES = sorted(glob.glob(DIR + "ugrc_wasatch_2013_0p5m/[fs]*.tif")) + [
    DIR + f"usgs_3dep_1m/USGS_1M_12_{t}.tif" for t in
    ("x42y451_UT_2023SaltLakeCo_C24", "x43y451_UT_2023SaltLakeCo_C24", "x43y450_UT_StatewideNCentral_2020_A20",
     "x44y450_UT_StatewideNCentral_2020_A20")]
B, N = 32, 128


def split(e, n):
    return "test" if (int(e // 1000) + int(n // 1000)) % 3 == 0 else "fit"


def one_metre(path):
    h, dx, e0, n0 = load(path)
    if dx < 0.75:
        k = h.shape[0] // 2 * 2, h.shape[1] // 2 * 2
        h = h[:k[0], :k[1]].reshape(k[0] // 2, 2, k[1] // 2, 2).mean((1, 3))
    return h, e0, n0


def coarse(h):
    m = h.reshape(h.shape[0] // B, B, h.shape[1] // B, B).mean((1, 3))
    y = (np.arange(h.shape[0]) + .5) / B - .5
    x = (np.arange(h.shape[1]) + .5) / B - .5
    return nd.map_coordinates(m, np.meshgrid(y, x, indexing="ij"), order=3, mode="nearest").astype(np.float32)


def shade(h, sun=(-.5, -.5, .7)):
    gy, gx = np.gradient(h)
    s = np.array(sun) / np.linalg.norm(sun)
    v = (-gx * s[0] - gy * s[1] + s[2]) / np.sqrt(1 + gx * gx + gy * gy)
    return (np.clip(v, 0, 1) * 255).astype(np.uint8)


def crests(r):
    """Length of convex crest lines per area, 1/m, on relief smoothed by one cell."""
    r = nd.gaussian_filter(r, 1.0)
    xx, yy, xy = nd.sobel(nd.sobel(r, 1), 1) / 64, nd.sobel(nd.sobel(r, 0), 0) / 64, nd.sobel(nd.sobel(r, 0), 1) / 64
    lo = (xx + yy) / 2 - np.sqrt(((xx - yy) / 2) ** 2 + xy ** 2)
    a = .5 * np.arctan2(2 * xy, xx - yy) + np.pi / 2
    n = np.indices(r.shape).astype(float)
    side = [nd.map_coordinates(r, [n[0] + s * np.sin(a), n[1] + s * np.cos(a)], order=1, mode="nearest") for s in (-1, 1)]
    return float(((r > side[0]) & (r > side[1]) & (lo < -.02)).mean())


def report(h, c):
    r = h - c
    return dict(slopes=[round(float(v), 1) for v in slopes(h, 1.0)], octaves=[round(v, 3) for v in octaves(r)[:5]],
                crest=round(crests(r), 4))


def sheet(rows, path):
    rows = [np.hstack([np.pad(i, 2, constant_values=255) for i in r]) for r in rows]
    im = Image.fromarray(np.vstack(rows))
    im.resize((im.width * 2, im.height * 2), Image.BICUBIC).save(path, quality=80)


def find(out):
    best = []
    for f in FILES:
        h, e0, n0 = one_metre(f)
        ny, nx = h.shape[0] // N, h.shape[1] // N
        here = []
        for j in range(ny):
            for i in range(nx):
                w = h[j * N:(j + 1) * N, i * N:(i + 1) * N]
                if (len(FILES) - FILES.index(f) <= 4 and (i + j) % 2) or not np.isfinite(w).all():
                    continue
                o = octaves(w - coarse(w))
                gy, gx = np.gradient(w)
                s = float(np.degrees(np.arctan(np.median(np.hypot(gx, gy)))))
                # Badlands: 28 to 50 degrees, relief of 4 to 16 m waves, smooth at 1 m (else it is rock).
                if 26 < s < 50:
                    here.append((o[1] + o[2] - 2.5 * o[0], f, e0 + (i + .5) * N, n0 - (j + .5) * N, w.copy(), s, o[:5]))
        here.sort(key=lambda a: -a[0])
        best += here[:6]
        print(os.path.basename(f), len(here), flush=True)
        for b in here[:6]:
            print("  ", b[2], b[3], split(b[2], b[3]), round(b[5], 1), np.round(b[6], 3), flush=True)
    best.sort(key=lambda a: -a[0])
    best = best[:32]
    for k, b in enumerate(best):
        print(k, os.path.basename(b[1]), b[2], b[3], split(b[2], b[3]), round(b[5], 1), np.round(b[6], 3), flush=True)
    sheet([[shade(b[4]) for b in best[r:r + 8]] for r in range(0, 32, 8)], out + "/find.jpg")


def cut(out, *places):
    """Rows run north here, as `j` does in the generator."""
    for p in places:
        f, e, n = p.split(",")
        path = next(x for x in FILES if f in x)
        h, e0, n0 = one_metre(path)
        x, y = round(float(e) - e0) - 128, round(n0 - float(n)) - 128
        w = h[y:y + 256, x:x + 256][::-1]
        if w.shape != (256, 256) or not np.isfinite(w).all():
            print(p, "hole or outside")
            continue
        c = coarse(w)
        gy, gx = np.gradient(c)
        yy, yx = np.gradient(gy)
        _, xx = np.gradient(gx)
        g2 = np.maximum(gx * gx + gy * gy, 1e-6)
        along = (gx * gx * xx + 2 * gx * gy * yx + gy * gy * yy) / g2
        name = f"{out}/{f}_{int(float(e))}_{int(float(n))}"
        s2 = np.sqrt(g2)
        fx, fy = -gx / s2, -gy / s2
        twist = -fx * fy * xx + (fx * fx - fy * fy) * yx + fx * fy * yy
        np.stack([c, gx, gy, along, xx + yy - along, twist]).astype(np.float32).tofile(name + ".f32")
        w.astype(np.float32).tofile(name + ".lidar")


def compare(out):
    rows = []
    for f in sorted(glob.glob(out + "/*.dh.f32")):
        c = np.fromfile(f.replace(".dh", ""), np.float32).reshape(6, 256, 256)[0]
        w = np.fromfile(f.replace(".dh.f32", ".lidar"), np.float32).reshape(256, 256)
        g = c + np.fromfile(f, np.float32).reshape(256, 256)
        e, n = map(int, os.path.basename(f).split(".")[0].split("_")[-2:])
        for name, h in (("lidar", w), ("ours", g), ("coarse", c)):
            print(os.path.basename(f)[:-7], split(e, n), name, json.dumps(report(h, c)))
        rows.append([shade(h[::-1]) for h in (c, g, w)])
    sheet(rows, out + "/compare.jpg")


if __name__ == "__main__":
    os.makedirs(sys.argv[2], exist_ok=True)
    {"find": find, "cut": cut, "compare": compare}[sys.argv[1]](*sys.argv[2:])
