"""Rock outcrops in 1 m and 0.5 m lidar: how many, how high, how steep, how they lie.

    python tors_measure.py OUT_DIR FILE.tif [E N SIZE_M]

An outcrop is a connected patch that stands over 0.3 m above its surroundings (a normalised Gaussian mean of
SIGMA m, so the tilt of the hill is gone) and has a flank over 15 degrees steeper than the smoothed hill.
Prints one JSON line per 1 km square and saves a hillshade with the outcrops.
"""
import json
import sys

import numpy as np
from PIL import Image
from scipy import ndimage as nd

sys.path.insert(0, __file__.rsplit("/", 1)[0])
from landform_stats import load

SIGMA = 6.0


def smooth(h, s):
    ok = np.isfinite(h)
    a = nd.gaussian_filter(np.where(ok, h, 0), s, truncate=3)
    return np.where(ok, a / np.maximum(nd.gaussian_filter(ok.astype(np.float32), s, truncate=3), 1e-3), np.nan)


def grad(h, dx):
    gy, gx = np.gradient(h, dx)
    return gx, -gy


def shade(h, dx, az=315, alt=35):
    gx, gy = grad(h, dx)
    a, t = np.radians(az), np.radians(alt)
    n = np.sqrt(1 + gx**2 + gy**2)
    return np.clip((-gx * np.sin(a) * np.cos(t) - gy * np.cos(a) * np.cos(t) + np.sin(t)) / n, 0, 1)


def outcrops(h, dx):
    base = smooth(h, SIGMA / dx)
    r = h - base
    gx, gy = grad(h, dx)
    bx, by = grad(base, dx)
    steep = np.degrees(np.arctan(np.hypot(gx, gy))) - np.degrees(np.arctan(np.hypot(bx, by)))
    lab, n = nd.label(np.nan_to_num(r) > 0.3)
    if n == 0:
        return base, r, lab, []
    ids = np.arange(1, n + 1)
    area = nd.sum(np.ones_like(r), lab, ids) * dx * dx
    top = nd.maximum(np.nan_to_num(r), lab, ids)
    # the steepest tenth of the patch and a rim one cell wide
    big = nd.grey_dilation(lab, size=3)
    order = nd.maximum(np.nan_to_num(steep), big, ids)
    keep = (area >= 3) & (area <= 400) & (order > 15)
    out = []
    boxes = nd.find_objects(lab)
    for k in np.flatnonzero(keep):
        sl = boxes[k]
        ys, xs = np.nonzero(lab[sl] == k + 1)
        ys, xs = ys + sl[0].start, xs + sl[1].start
        c = np.cov(np.c_[xs, -ys].T) * dx * dx + np.eye(2) * dx * dx / 12
        w, v = np.linalg.eigh(c)
        cy, cx = int(ys.mean()), int(xs.mean())
        fall = np.degrees(np.arctan2(-bx[cy, cx], -by[cy, cx])) % 360
        axis = np.degrees(np.arctan2(v[0, 1], v[1, 1])) % 180
        out.append((cx, cy, float(area[k]), float(top[k]), float(np.sqrt(w[1] / w[0])), axis, fall,
                    float(np.degrees(np.arctan(np.hypot(bx[cy, cx], by[cy, cx])))), float(order[k])))
    small = np.where(np.isin(lab, ids[keep]), lab, 0)
    return base, r, small, out


def q(v, d=2):
    return [round(float(x), d) for x in np.quantile(v, [.1, .25, .5, .75, .9, .99])] if len(v) else []


def report(h, dx, e, n, name, out):
    base, r, lab, o = outcrops(h, dx)
    ha = np.isfinite(h).sum() * dx * dx / 1e4
    bx, by = grad(base, dx)
    s = np.degrees(np.arctan(np.hypot(bx, by)))
    big = smooth(h, 40 / dx)
    crest = base - big  # over 0: on a spur or crest at 40 m
    a = np.array(o) if o else np.zeros((0, 9))
    per = {}
    ci = (a[:, 1].astype(int), a[:, 0].astype(int))
    for lo, hi in ((0, 10), (10, 20), (20, 30), (30, 40), (40, 50), (50, 90)):
        m = (s >= lo) & (s < hi)
        d = m.sum() * dx * dx / 1e4
        k = (s[ci] >= lo) & (s[ci] < hi)
        per[f"{lo}"] = [round(float(d), 1), int(k.sum()), round(float(k.sum() / d), 2) if d > 1 else None]
    pc = {}
    for nm, m in (("hollow", crest < -1.5), ("plain", abs(crest) <= 1.5), ("spur", (crest > 1.5) & (crest <= 4)), ("crest", crest > 4)):
        d = m.sum() * dx * dx / 1e4
        pc[nm] = [round(float(d), 1), round(float(m[ci].sum() / d), 2) if d > 1 else None]
    rel = (a[:, 5] - a[:, 6]) % 180
    print(json.dumps(dict(name=name, e=e, n=n, split="test" if (int(e // 1000) + int(n // 1000)) % 3 == 0 else "fit", ha=round(float(ha), 1), count=len(a),
                          area=q(a[:, 2], 1), top=q(a[:, 3]), elong=q(a[:, 4]), flank=q(a[:, 8], 1), per_slope=per, per_place=pc,
                          axis_hist=np.histogram(a[:, 5], 12, (0, 180))[0].tolist(), axis_to_fall=np.histogram(rel, 6, (0, 180))[0].tolist())), flush=True)
    g = (np.nan_to_num(shade(h, dx)) * 255).astype(np.uint8)
    rgb = np.stack([g] * 3, -1)
    edge = (lab > 0) & (nd.grey_erosion(lab, size=3) == 0)
    rgb[edge] = [255, 60, 30]
    Image.fromarray(np.hstack([np.stack([g] * 3, -1), rgb])).save(f"{out}/{name}.jpg", quality=80)


if __name__ == "__main__":
    out, f = sys.argv[1:3]
    h, dx, e0, n0 = load(f)
    name = f.rsplit("/", 1)[1][:-4]
    if len(sys.argv) > 3:
        e, n, z = map(float, sys.argv[3:6])
        k = int(z / dx)
        x, y = int((e - e0) / dx) - k // 2, int((n0 - n) / dx) - k // 2
        h = h[y:y + k, x:x + k]
        name = f"w_{int(e)}_{int(n)}"
    else:
        e, n = e0 + h.shape[1] * dx / 2, n0 - h.shape[0] * dx / 2
        if dx < 0.9:
            h = h[:h.shape[0] // 2 * 2, :h.shape[1] // 2 * 2]
            h = (h[::2, ::2] + h[1::2, ::2] + h[::2, 1::2] + h[1::2, 1::2]) / 4
            dx *= 2
    report(h, dx, e, n, name, out)
