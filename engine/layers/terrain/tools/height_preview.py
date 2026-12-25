"""Fast CPU look at a height window through a photo pose. No engine, no materials:
grey rock, one sun with cast shadows, a sky term. For screening generators only;
the live engine decides. Distances are metres in a fixed Wasatch east/north frame.
"""
import json
import math
from pathlib import Path

import numba as nb
import numpy as np

import build_pages as bp

ORIGIN = (40.65, -111.77)  # planet-fixed frame, shared by every window
_G = bp.pyproj.Geod(ellps="WGS84")


def to_en(lat, lon):
    az, _, d = _G.inv(np.full_like(lon, ORIGIN[1]), np.full_like(lat, ORIGIN[0]), lon, lat)
    return d * np.sin(np.radians(az)), d * np.cos(np.radians(az))


def frame(level, i0, j0, n):
    """Affine map from window cells (col, row) to metres, least squares over the window."""
    c = np.linspace(0, n - 1, 9)
    x, y = np.meshgrid(c, c)
    lat, lon = bp.cell_latlon(bp.FACE, level, i0 + x.ravel(), j0 + y.ravel())
    e, nn = to_en(lat, lon)
    a = np.column_stack([x.ravel(), y.ravel(), np.ones(x.size)])
    return np.linalg.lstsq(a, np.column_stack([e, nn]), rcond=None)[0].T  # 2 x 3


def sun(utc, lat, lon):
    import datetime as dt
    t = dt.datetime.fromisoformat(utc)
    d = (t - dt.datetime(2000, 1, 1, 12)).total_seconds() / 86400
    g = math.radians(357.529 + 0.98560028 * d)
    q = 280.459 + 0.98564736 * d
    lam = math.radians(q + 1.915 * math.sin(g) + 0.020 * math.sin(2 * g))
    ob = math.radians(23.439)
    ra, dec = math.atan2(math.cos(ob) * math.sin(lam), math.cos(lam)), math.asin(math.sin(ob) * math.sin(lam))
    h = math.radians((280.46062 + 360.98564737 * d + lon) % 360) - ra
    la = math.radians(lat)
    up = math.sin(la) * math.sin(dec) + math.cos(la) * math.cos(dec) * math.cos(h)
    n = math.cos(la) * math.sin(dec) - math.sin(la) * math.cos(dec) * math.cos(h)
    return np.array([-math.cos(dec) * math.sin(h), n, up])


@nb.njit(inline="always")
def samp(h, x, y):
    i, j = int(x), int(y)
    fx, fy = x - i, y - j
    return ((h[j, i] * (1 - fx) + h[j, i + 1] * fx) * (1 - fy)
            + (h[j + 1, i] * (1 - fx) + h[j + 1, i + 1] * fx) * fy)


@nb.njit(cache=True, parallel=True, fastmath=True)
def trace(h, inv, org, eye, right, up, fwd, W, H, f, s, step, zmax, albedo):
    out = np.zeros((H, W, 3), np.float32)
    n, m = h.shape
    for py in nb.prange(H):
        for px in range(W):
            u, v = (px + 0.5 - W / 2) / f, (H / 2 - py - 0.5) / f
            d = fwd + u * right + v * up
            d = d / math.sqrt(d[0]**2 + d[1]**2 + d[2]**2)
            out[py, px, 0], out[py, px, 1], out[py, px, 2] = 0.25, 0.42, 0.75
            gx, gy = inv[0, 0] * d[0] + inv[0, 1] * d[1], inv[1, 0] * d[0] + inv[1, 1] * d[1]
            ex, ey = eye[0] - org[0], eye[1] - org[1]
            x0, y0 = inv[0, 0] * ex + inv[0, 1] * ey, inv[1, 0] * ex + inv[1, 1] * ey
            t0, t1 = 0.0, 2e4
            for a, b, lim in ((x0, gx, m - 3), (y0, gy, n - 3)):
                if abs(b) < 1e-9:
                    b = 1e-9
                p, q = (2 - a) / b, (lim - a) / b
                t0, t1 = max(t0, min(p, q)), min(t1, max(p, q))
            t, hit, prev = t0, False, t0
            while t < t1:
                z = eye[2] + d[2] * t
                if z > zmax and d[2] >= 0:
                    break
                g = z + t * t * 6.8e-8 - samp(h, x0 + gx * t, y0 + gy * t)
                if g < 0:
                    hit = True
                    break
                prev = t
                t += max(step, 0.12 * g)
            if not hit:
                continue
            for _ in range(8):
                mid = 0.5 * (prev + t)
                if eye[2] + d[2] * mid + mid * mid * 6.8e-8 < samp(h, x0 + gx * mid, y0 + gy * mid):
                    t = mid
                else:
                    prev = mid
            x, y = x0 + gx * t, y0 + gy * t
            r = max(1.0, 0.5 * t / f * math.hypot(inv[0, 0], inv[1, 0]))
            x, y = min(max(x, r + 1), m - r - 3), min(max(y, r + 1), n - r - 3)
            dx = (samp(h, x + r, y) - samp(h, x - r, y)) / (2 * r)
            dy = (samp(h, x, y + r) - samp(h, x, y - r)) / (2 * r)
            ge, gn = dx * inv[0, 0] + dy * inv[1, 0], dx * inv[0, 1] + dy * inv[1, 1]
            L = math.sqrt(1 + ge * ge + gn * gn)
            nl = (-ge * s[0] - gn * s[1] + s[2]) / L
            z = samp(h, x, y) + 0.4
            if nl > 0:
                sx, sy = inv[0, 0] * s[0] + inv[0, 1] * s[1], inv[1, 0] * s[0] + inv[1, 1] * s[1]
                tt = 1.0
                while tt < 3000:
                    xx, yy, zz = x + sx * tt, y + sy * tt, z + s[2] * tt
                    if zz > zmax or xx < 1 or yy < 1 or xx > m - 3 or yy > n - 3:
                        break
                    g = zz - samp(h, xx, yy)
                    if g < 0:
                        nl = 0.0
                        break
                    tt += max(step, 0.3 * g)
            else:
                nl = 0.0
            sky = 0.5 + 0.5 / L
            haze = math.exp(-t / 45000)
            slope = math.hypot(ge, gn)
            rock = min(1.0, max(0.0, (slope - 0.55) / 0.35))
            for c in range(3):
                a = albedo[0, c] * (1 - rock) + albedo[1, c] * rock
                skyc = (0.13, 0.17, 0.25)[c]
                sunc = (1.45, 1.25, 1.0)[c]
                out[py, px, c] = a * (nl * sunc + sky * skyc) * haze + (1 - haze) * (0.25, 0.42, 0.75)[c]
    return out


def view(h, level, i0, j0, pose, path, crop=None, rot=(0, 0), exposure=2.0):
    from PIL import Image
    fr = frame(level, i0, j0, len(h))
    inv = np.linalg.inv(fr[:, :2])
    e, n = to_en(np.array([pose["lat"]]), np.array([pose["lon"]]))
    a, p, r = np.radians([pose["heading_true"], pose["pitch"], pose.get("roll", 0)])
    fwd = np.array([np.sin(a) * np.cos(p), np.cos(a) * np.cos(p), np.sin(p)])
    right = np.array([np.cos(a), -np.sin(a), 0.0])
    up = np.cross(right, fwd)
    right, up = np.cos(r) * right - np.sin(r) * up, np.sin(r) * right + np.cos(r) * up
    W, H = pose["size"]
    f = H / 2 / math.tan(math.radians(pose["fov_v_deg"]) / 2)
    s = sun(pose["utc"], pose["lat"], pose["lon"])
    alb = np.array([[0.06, 0.09, 0.03], [0.33, 0.29, 0.24]])
    img = trace(h.astype(np.float32), inv, fr[:, 2], np.array([e[0], n[0], pose["z"]]), right, up, fwd,
                W, H, f, s, 1.0 * math.hypot(*fr[:, 0]), float(h.max()), alb)
    img = 1 - np.exp(-exposure * img)
    im = Image.fromarray((255 * np.clip(img, 0, 1) ** (1 / 2.2)).astype(np.uint8))
    (im.crop(crop) if crop else im).save(path, quality=92)


def poses(ground):
    """Photo pose plus the swarm's air view. ground(lat, lon) gives the eye's ground height."""
    v = json.loads((Path(__file__).parents[3] / "bench/mountains/views.json").read_text())
    out = {}
    for k in ("vv014", "vv001", "vv009"):
        p = dict(v[k]["pose"])
        p.update(size=v[k]["size"], utc=v[k]["utc"], z=ground(p["lat"], p["lon"]) + p["hag"])
        out[k] = p
    out["air"] = dict(lat=40.6560, lon=-111.79, heading_true=95, pitch=-8, fov_v_deg=45, size=[1920, 1080],
                      utc="2012-06-26T00:30", z=ground(40.6560, -111.79) + 300)
    out["close"] = dict(lat=40.6555, lon=-111.7810, heading_true=80, pitch=-2, fov_v_deg=45, size=[1600, 900],
                        utc="2012-06-26T00:30", z=ground(40.6555, -111.7810) + 150)
    return out
