"""Creek numbers from lidar along the river product's centrelines (docs/research/landforms/creeks.md).

    python creek_stats.py OUT.npz            stations (1 m apart) of every creek in the lidar tiles
    python creek_stats.py --table OUT.npz    the numbers per class and split

Per station: chain, chainage, slope of the smoothed water, baked width and drainage discharge, split,
and heights across the channel from -32 to 32 m every 0.5 m, relative to nothing (raw lidar, m).
"""
import json
import os
import sys

import numpy as np
import tifffile
from scipy.ndimage import gaussian_filter, gaussian_filter1d, map_coordinates, median_filter

BAKE = os.environ.get("STW_DATA", "/workspace/stw") + "/derived/water-rivers/bake/v2/"
LIDAR = "/root/l6/lidar/"
TILES = ["usgs_3dep_1m/USGS_1M_12_x43y450_UT_2023SaltLakeCo_C24.tif", "usgs_3dep_1m/USGS_1M_12_x43y451_UT_2023SaltLakeCo_C24.tif",
         "usgs_3dep_1m/USGS_1M_12_x44y450_UT_StatewideNCentral_2020_A20.tif",
         "ugrc_wasatch_2013_0p5m/steep_mountain_433_4499.tif", "ugrc_wasatch_2013_0p5m/steep_mountain_435_4501.tif"]
ACROSS = np.arange(-64, 65) * 0.5
COARSE = 16.0  # m: Gaussian with the spread of 32 m cell means joined linearly (32^2 / 12 + 32^2 / 6)
A, E2 = 6378137.0, 0.00669437999014


def utm(e, n, h):
    """Plane of the river product to UTM 12 N (the 1.3 m datum shift goes with the snap)."""
    la, lo = np.radians(40.65), np.radians(-111.85)
    up = np.array([np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)])
    ea, no = np.array([-np.sin(lo), np.cos(lo), 0]), np.array([-np.sin(la) * np.cos(lo), -np.sin(la) * np.sin(lo), np.cos(la)])
    nu = A / np.sqrt(1 - E2 * np.sin(la) ** 2)
    anchor = np.array([nu * np.cos(la) * np.cos(lo), nu * np.cos(la) * np.sin(lo), nu * (1 - E2) * np.sin(la)])
    d = e * e + n * n
    p = anchor + e[:, None] * ea + n[:, None] * no + (h - d / 2 / 6.38e6)[:, None] * up
    r = np.hypot(p[:, 0], p[:, 1])
    phi = np.arctan2(p[:, 2], r * (1 - E2))
    for _ in range(4):
        nu = A / np.sqrt(1 - E2 * np.sin(phi) ** 2)
        phi = np.arctan2(p[:, 2] + E2 * nu * np.sin(phi), r)
    lam = np.arctan2(p[:, 1], p[:, 0]) - np.radians(-111)
    ep = E2 / (1 - E2)
    nu, t, c, a = A / np.sqrt(1 - E2 * np.sin(phi) ** 2), np.tan(phi) ** 2, ep * np.cos(phi) ** 2, lam * np.cos(phi)
    m = A * ((1 - E2 / 4 - 3 * E2**2 / 64) * phi - (3 * E2 / 8 + 3 * E2**2 / 32) * np.sin(2 * phi) + 15 * E2**2 / 256 * np.sin(4 * phi))
    x = 0.9996 * nu * (a + (1 - t + c) * a**3 / 6) + 500000
    y = 0.9996 * (m + nu * np.tan(phi) * (a * a / 2 + (5 - t + 9 * c + 4 * c * c) * a**4 / 24))
    return x, y


def normals(x, y):
    tx, ty = np.gradient(gaussian_filter1d(x, 4)), np.gradient(gaussian_filter1d(y, 4))
    l = np.hypot(tx, ty) + 1e-9
    return ty / l, -tx / l


def extract(out):
    j = json.load(open(BAKE + "rivers.json"))
    s = np.fromfile(BAKE + "segments.f32", np.float32).reshape(-1, 16).astype(np.float64)
    u = np.fromfile(BAKE + "segments.f32", np.uint32).reshape(-1, 16)
    q = np.array([r["q21_m3s"] for r in j["reaches"]])
    lidar = np.array([r["source"] == "lidar-v2" for r in j["reaches"]])
    x, y = utm(s[:, 0], s[:, 1], s[:, 4])
    chain = np.r_[0, np.cumsum((np.abs(s[1:, 0] - s[:-1, 2]) + np.abs(s[1:, 1] - s[:-1, 3]) > .01) | (np.diff(s[:, 12]) <= 0))]
    rows, sections = [], []
    for ti, f in enumerate(TILES):
        with tifffile.TiffFile(LIDAR + f) as t:
            p = t.pages[0]
            dx, tie = p.tags["ModelPixelScaleTag"].value[0], p.tags["ModelTiepointTag"].value
            z = p.asarray().astype(np.float32)
        z[(z < -500) | (z > 9000)] = np.nan
        m4 = int(round(4 / dx))
        b = z[:z.shape[0] // m4 * m4, :z.shape[1] // m4 * m4].reshape(z.shape[0] // m4, m4, -1, m4).mean((1, 3))
        ok = np.isfinite(b)
        coarse = gaussian_filter(np.where(ok, b, 0), COARSE / 4) / np.maximum(gaussian_filter(ok.astype(np.float32), COARSE / 4), 1e-6)
        inside = (x > tie[3] + 60) & (x < tie[3] + z.shape[1] * dx - 60) & (y < tie[4] - 60) & (y > tie[4] - z.shape[0] * dx + 60)
        for ch in np.unique(chain[inside]):
            k = np.where(inside & (chain == ch))[0]
            for part in np.split(k, np.where(np.diff(k) > 1)[0] + 1):
                if len(part) < 12 or not lidar[u[part, 10]].all():
                    continue
                c = s[part, 12]
                if (np.diff(c) <= 0).any():
                    continue
                at = np.arange(c[0], c[-1], 1.0)
                if len(at) < 100:
                    continue
                px, py, w = np.interp(at, c, x[part]), np.interp(at, c, y[part]), np.interp(at, c, 2 * s[part, 6])
                get = lambda px, py, off, z=z, dx=dx: map_coordinates(z, [(tie[4] - py[:, None] - off[None] * 0 - off[None] * ny[:, None]) / dx - .5, (px[:, None] + off[None] * nx[:, None] - tie[3]) / dx - .5], order=1, cval=np.nan)
                for _ in range(2):  # snap to the lowest line within 4 m, smooth so it can be a creek
                    nx, ny = normals(px, py)
                    off = np.arange(-8, 9) * 0.5
                    v = np.nan_to_num(get(px, py, off), nan=1e9) + 0.01 * off**2
                    o = gaussian_filter1d(median_filter(off[v.argmin(1)], 5), 1.5)
                    px, py = px + o * nx, py + o * ny
                nx, ny = normals(px, py)
                sec = get(px, py, ACROSS)
                step = np.r_[0, np.hypot(np.diff(px), np.diff(py))]
                r = u[part, 10][np.clip(np.searchsorted(c, at, "right") - 1, 0, len(part) - 1)]
                rows.append(np.c_[np.full(len(at), ti * 1e5 + ch), np.cumsum(step), px, py, w, q[r], np.full(len(at), dx)])
                sections.append(np.stack([sec, get(px, py, ACROSS, coarse, 4.0)], 1).astype(np.float32))
        print(f, sum(len(r) for r in rows), flush=True)
    np.savez(out, rows=np.concatenate(rows), sec=np.concatenate(sections))


def octaves(m, k=4):
    out = []
    for _ in range(k):
        c = (m[::2, ::2] + m[1::2, ::2] + m[::2, 1::2] + m[1::2, 1::2]) / 4
        out.append(np.mean((m - c.repeat(2, 0).repeat(2, 1)) ** 2))
        m = c
    return np.array(out)


def line_octaves(z, i):
    """Water line about its own 16 m Gaussian (what the smooth product line leaves out)."""
    m, out = (z - gaussian_filter1d(z, COARSE, mode="nearest"))[i:i + 64], []
    for _ in range(5):
        c = (m[::2] + m[1::2]) / 2
        out.append(np.sqrt(np.mean((m - c.repeat(2)) ** 2)))
        m = c
    return out


def windows(path):
    """64 m of creek each: slope, width, split, the water line, and the 1 m strip 8 m either side."""
    d = np.load(path)
    rows, sec, crs = d["rows"], d["sec"][:, 0], d["sec"][:, 1]
    mid = len(ACROSS) // 2
    for ch in np.unique(rows[:, 0]):
        k = np.where(rows[:, 0] == ch)[0]
        z = sec[k, mid].astype(float)
        if not (np.isfinite(sec[k]).all() and np.isfinite(crs[k]).all()):
            continue
        for b in range(len(z) // 64):
            i = slice(b * 64, b * 64 + 64)
            r, a = rows[k][i], np.arange(64.0)
            g = np.polyfit(a, z[i], 1)
            S, W = -g[0], np.median(r[:, 4])
            if S < 0.002:
                continue
            x = mid + np.arange(-16, 16, 2) + 1  # cell centres, 1 m
            h, c = sec[k][i][:, x].astype(float), crs[k][i][:, x].astype(float)
            sl, oc = [], []
            for q in range(4):
                w = h[q * 16:q * 16 + 16]
                sl.append(np.degrees(np.arctan(np.hypot((w[1:-1, 2:] - w[1:-1, :-2]) / 2, (w[2:, 1:-1] - w[:-2, 1:-1]) / 2))).ravel())
                oc.append(octaves(w - c[q * 16:q * 16 + 16]))
            yield dict(split="test" if (int(r[32, 2] // 1000) + int(r[32, 3] // 1000)) % 3 == 0 else "fit", dx=r[0, 6], e=r[32, 2], n=r[32, 3], S=S, W=W,
                       cls="pool-riffle" if S < .015 else "plane-bed" if S < .03 else "step-pool" if S < .08 else "cascade",
                       wc="w<2" if W < 2 else "w2-4" if W < 4 else "w4+", drops=np.quantile(-np.diff(z[i]), [.05, .1, .25, .5, .75, .9, .95]),
                       line=line_octaves(z, b * 64), tilt=abs(np.polyfit(ACROSS[x], np.median(c, 0), 1)[0]),
                       slopes=np.quantile(np.concatenate(sl), [.1, .25, .5, .75, .9, .99]), oct=np.sqrt(np.mean(oc, 0)),
                       above=np.median(crs[k][i][:, mid] - z[i]), sec=np.median(sec[k][i] - z[i][:, None], 0), res=np.median(sec[k][i] - crs[k][i], 0),
                       one=np.stack([sec[k][i][32] - z[i][32]]), z=z[i], coarse=crs[k][i])


def table(path):
    acc = {}
    for w in windows(path):
        acc.setdefault((w["split"], w["cls"], w["wc"]), []).append(w)
    mid = len(ACROSS) // 2
    f = lambda a: " ".join(f"{t:.3f}" for t in np.atleast_1d(a))
    at = [0] + [int(2 * t) for t in (1, 2, 3, 4, 6, 8, 12, 16, 24, 32)]
    for key in sorted(acc):
        v = acc[key]
        if len(v) < 6:
            continue
        md = lambda c: np.median(np.array([x[c] for x in v]), 0)
        fold = lambda p: ((p + p[::-1]) / 2)[[mid + t for t in at]]
        lo, hi = np.quantile([x["oct"] for x in v], [.25, .75], 0)
        ll, lh = np.quantile([x["line"] for x in v], [.25, .75], 0)
        print(key, "windows", len(v), "S %.3f W %.2f coarse over water %.2f tilt %.3f" % (md("S"), md("W"), md("above"), md("tilt")), "| first window %d %d" % (v[0]["e"], v[0]["n"]))
        print("   drops 5 10 25 50 75 90 95", f(md("drops")), "| line octaves", f(md("line")), "| quartiles", f(ll), "/", f(lh))
        print("   strip slopes", f(md("slopes")), "| octaves", f(md("oct")), "| quartiles", f(lo), "/", f(hi))
        print("   section 0 1 2 3 4 6 8 12 16 24 32", f(fold(md("sec"))), "\n   lidar - coarse                   ", f(fold(md("res"))))


def patch(path, e, n, out, size=140.0, dx=0.5):
    """What `creeks.rs` needs over a square around the creek station nearest to (e, n), and the lidar there."""
    from scipy.spatial import cKDTree
    d = np.load(path)
    r = d["rows"]
    ch = r[np.hypot(r[:, 2] - e, r[:, 3] - n).argmin(), 0]
    k = r[:, 0] == ch
    r, z = r[k], d["sec"][k, 0, len(ACROSS) // 2].astype(float)
    r[:, 2], r[:, 3] = gaussian_filter1d(r[:, 2], 6, mode="nearest"), gaussian_filter1d(r[:, 3], 6, mode="nearest")
    line = gaussian_filter1d(z, COARSE, mode="nearest")
    S = np.maximum(-np.gradient(line), 0.002)
    with tifffile.TiffFile(LIDAR + TILES[int(ch // 1e5)]) as t:
        p = t.pages[0]
        s, tie = p.tags["ModelPixelScaleTag"].value[0], p.tags["ModelTiepointTag"].value
        g = p.asarray().astype(np.float64)
    m = int(300 / s)
    c0, r0 = int((e - tie[3]) / s), int((tie[4] - n) / s)
    w = g[r0 - m:r0 + m, c0 - m:c0 + m]
    we, wn = tie[3] + (c0 - m) * s, tie[4] - (r0 - m) * s
    k = int(size / dx)
    X, Y = np.meshgrid(e - size / 2 + (np.arange(k) + .5) * dx, n + size / 2 - (np.arange(k) + .5) * dx)
    at = lambda a, x, y: map_coordinates(a, [(wn - y) / s - .5, (x - we) / s - .5], order=1)
    smooth = gaussian_filter(w, COARSE / s)
    lidar, coarse = at(w, X, Y), at(smooth, X, Y)
    nx, ny = normals(r[:, 2], r[:, 3])
    i = cKDTree(r[:, 2:4]).query(np.c_[X.ravel(), Y.ravel()])[1].reshape(X.shape)
    ox, oy = X - r[i, 2], Y - r[i, 3]
    along = r[i, 1] + np.clip(ox * -ny[i] + oy * nx[i], -.6, .6)
    f = lambda v: np.interp(along, r[:, 1], v)
    W, S, water = f(gaussian_filter1d(r[:, 4], 8)), f(S), f(line)
    L = np.median(np.where(S > .03, np.clip(.5 / 1.6 / S, W, 2 * W), 6 * W))
    fill = f(at(smooth, r[:, 2], r[:, 3])) - water
    v = np.stack([X - e + 500, Y - n + 500, (along - r[0, 1]) / L, 0 * X + L, ox * nx[i] + oy * ny[i], W / 2, .063 * W, S, coarse - water, fill], -1)
    v.astype("<f4").tofile(out)
    np.savez(out + ".npz", lidar=lidar, coarse=coarse, dx=dx)
    print("creek", ch, "S %.3f W %.2f L %.1f" % (np.median(S), np.median(W), L))


def shade(out, jpg):
    from PIL import Image
    d = np.load(out + ".npz")
    k = d["lidar"].shape[0]
    o = np.fromfile(out + ".out", "<f4").reshape(k, k, 3)
    rows = []
    for h in (d["coarse"], d["coarse"] + o[..., 1], d["lidar"]):
        gy, gx = np.gradient(h, d["dx"])
        rows.append(np.clip((.5 * gx + .5 * gy + .707) / np.sqrt(1 + gx * gx + gy * gy), 0, 1))
    im = np.concatenate([np.pad(a, ((0, 0), (0, 6)), constant_values=1) for a in rows], 1)
    Image.fromarray((im * 255).astype(np.uint8)).resize((im.shape[1] * 2, im.shape[0] * 2)).save(jpg, quality=88)
    x = o[..., 1] + d["coarse"] - d["lidar"]
    print("ours - lidar: median %.2f m, rms %.2f m; coarse - lidar rms %.2f m" % (np.median(x), x.std(), (d["coarse"] - d["lidar"]).std()))


if __name__ == "__main__":
    a = sys.argv[1:]
    if a[0] == "--table":
        table(a[1])
    elif a[0] == "--patch":  # STATIONS.npz E N OUT
        patch(a[1], float(a[2]), float(a[3]), a[4])
    elif a[0] == "--shade":  # OUT PICTURE.jpg: coarse, coarse + ours, lidar
        shade(a[1], a[2])
    elif a[0] == "--list":
        for w in windows(a[1]):
            print(w["split"], w["cls"], w["wc"], "S %.3f W %.1f fill %.1f at %d %d" % (w["S"], w["W"], w["above"], w["e"], w["n"]))
    else:
        extract(a[0])
