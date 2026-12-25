"""Which steps at the edge of the lidar does each review view see, and how big are they in pixels?
    python survey_edge.py PAGES_DIR views.json dive.path.toml OUT.json [--hand]

The edge: sides of level-19 pages without lidar whose neighbour has some (landform_border.rs, `border`). The step
at a point: the engine's height function from the page on each side (CR + noise octaves, height.rs), per vertex level.
Seen: inside the 16:9 frame, and the ray from the eye to the point clears the level-18 ground.
"""
import json, os, re, sys, tomllib
import numpy as np
from pyproj import Transformer
from band import Pages, cells

ECEF = Transformer.from_crs("EPSG:4979", "EPSG:4978", always_xy=True)
BACK = Transformer.from_crs("EPSG:4978", "EPSG:4979", always_xy=True)
U = np.uint32
U32 = 0xFFFFFFFF


def pcg4d(v):
    v = [(x * 1664525 + 1013904223) & U32 for x in v]
    for r in range(2):
        v[0] = (v[0] + v[1] * v[3]) & U32; v[1] = (v[1] + v[2] * v[0]) & U32
        v[2] = (v[2] + v[0] * v[1]) & U32; v[3] = (v[3] + v[1] * v[2]) & U32
        if r == 0:
            v = [x ^ (x >> 16) for x in v]
    return v


WORLD = 0x5354575F4E503031
STATE = pcg4d([WORLD & U32, WORLD >> 32, 1, 9 | 3 << 16])
SEED = {w: pcg4d(pcg4d([STATE[0] ^ (1 << 16 | w), STATE[1], STATE[2], STATE[3]]))[:3] for w in range(1, 20)}
G16 = np.array([[np.cos(k * np.pi / 8), np.sin(k * np.pi / 8)] for k in range(16)])


def pcg3d0(a, b, c):
    m, k = U(1664525), U(1013904223)
    v = [a * m + k, b * m + k, c * m + k]
    v[0] += v[1] * v[2]; v[1] += v[2] * v[0]; v[2] += v[0] * v[1]
    v = [x ^ (x >> U(16)) for x in v]
    return v[0] + v[1] * v[2]


def gnoise(i, j, w):
    """i, j: finest units (int64), far from the face's edge. Value of procgen-core's gnoise_ref."""
    s, size, half = SEED[w], 1 << w, 1 << (w - 1)
    fx, fy = ((i & (size - 1)) ^ half) / size, ((j & (size - 1)) ^ half) / size
    hx, hy = (i >> w) + ((i >> (w - 1)) & 1), (j >> w) + ((j >> (w - 1)) & 1)
    v = []
    with np.errstate(over="ignore"):
        for dy in (0, 1):
            for dx in (0, 1):
                g = G16[pcg3d0((hx - 1 + dx).astype(U) ^ U(s[0]), (hy - 1 + dy).astype(U) ^ U(s[1]), np.full(i.shape, 4, U) ^ U(s[2])) >> U(28)]
                v.append(g[..., 0] * (fx - dx) + g[..., 1] * (fy - dy))
    q = lambda t: t * t * t * (t * (t * 6 - 15) + 10)
    ux, uy = q(fx), q(fy)
    a, b, c, d = v
    return np.sqrt(2) * (a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy)


def crw(t):
    t2, t3 = t * t, t * t * t
    return ([.5 * (-t3 + 2 * t2 - t), .5 * (3 * t3 - 5 * t2 + 2), .5 * (-3 * t3 + 4 * t2 + t), .5 * (t3 - t2)],
            [.5 * (-3 * t2 + 4 * t - 1), .5 * (9 * t2 - 10 * t), .5 * (-9 * t2 + 8 * t + 1), .5 * (3 * t2 - 2 * t)])


FINEST = 16.42 / (1 << 13)  # metres per finest unit near 40.6 N 111.7 W (level-19 cells of 16.4 m)
P = {}


def owner(i, j, vmax):
    """Deepest level <= vmax with a page over (i, j), and its page number."""
    lev, num = np.zeros(i.shape, int), np.full(i.shape, -1)
    for l in range(19, min(vmax, 23) + 1):
        sh = 38 - l
        for k in range(i.size):
            n = P[l].at.get((int(i[k] >> sh), int(j[k] >> sh)))
            if n is not None:
                lev[k], num[k] = l, n
    return lev, num


def height(i, j, lev, num, v):
    out = np.zeros(i.shape)
    for l in set(lev.tolist()):
        m = lev == l; n = num[m]; pg = P[l]; sh = 32 - l; u = float(1 << sh)
        x = (i[m] - ((pg.dir["pi"][n].astype(np.int64) * 64 - 2) << sh)) / u - .5
        y = (j[m] - ((pg.dir["pj"][n].astype(np.int64) * 64 - 2) << sh)) / u - .5
        x0, y0 = np.floor(x).astype(int), np.floor(y).astype(int)
        (wx, dx), (wy, dy) = crw(x - x0), crw(y - y0)
        h = gx = gy = 0
        for b in range(4):
            for a in range(4):
                q = pg.q[n, np.clip(y0 - 1 + b, 0, 67), np.clip(x0 - 1 + a, 0, 67)].astype(float)
                h = h + wy[b] * wx[a] * q; gx = gx + wy[b] * dx[a] * q; gy = gy + dy[b] * wx[a] * q
        sc = pg.dir["s"][n].astype(float)
        h = pg.dir["o"][n].astype(float) + sc * h
        f = np.clip(np.hypot(gx, gy) * sc / (FINEST * u) / .7, .1, 1)
        for w in range(33 - v, 32 - l + 1):
            h = h + f * .047 * (min(FINEST * 2 ** w, 256) / 1.41) ** 1.07 / .305 * gnoise(i[m], j[m], w)
        out[m] = h
    return out


def border(points=512):
    """Sides (page i, j, side) and points on them: (i, j) of the edge, inside, outside, in finest units."""
    sh = 19  # 32 - 19 + 6
    A = P[19].at
    lidar_pages = {(a >> 4, b >> 4) for a, b in P[23].at}
    for l in (20, 21, 22):
        lidar_pages |= {(a >> (l - 19), b >> (l - 19)) for a, b in P[l].at}
    sides = []
    for a, b in A:  # directory order, as landform_border.rs
        if (a, b) in lidar_pages:
            continue
        for s, (x, y) in enumerate(((-1, 0), (1, 0), (0, -1), (0, 1))):
            if (a + x, b + y) in lidar_pages:
                sides.append((a, b, s))
    t = (np.arange(points) * 2 + 1) * ((1 << sh) // (2 * points))
    E, I, O = [], [], []
    for a, b, s in sides:
        i0, j0, e = a << sh, b << sh, (1 << sh) * (s & 1)
        inn, out = (e, e - 1) if e == 0 else (e - 1, e)
        mk = lambda c: np.stack([np.full(points, i0 + c), j0 + t] if s < 2 else [i0 + t, np.full(points, j0 + c)], -1)
        E.append(mk(e)); I.append(mk(inn)); O.append(mk(out))
    return sides, np.concatenate(E), np.concatenate(I), np.concatenate(O)


def dense18():
    pg = P[18]; f = pg.dir["face"] == 4
    a, b = pg.dir["pi"][f].astype(int), pg.dir["pj"][f].astype(int)
    a0, b0 = a.min(), b.min()
    H = np.full(((b.max() - b0 + 1) * 64, (a.max() - a0 + 1) * 64), np.nan, np.float32)
    for n, x, y in zip(np.flatnonzero(f), a, b):
        H[(y - b0) * 64:(y - b0) * 64 + 64, (x - a0) * 64:(x - a0) * 64 + 64] = pg.dir["o"][n] + pg.dir["s"][n] * pg.q[n][2:-2, 2:-2].astype(np.float32)
    return H, a0 * 64, b0 * 64


def ground18(lat, lon):
    fi, fj = cells(lat, lon, 18)
    x, y = fi - G18[1] - .5, fj - G18[2] - .5
    H = G18[0]; ok = (x >= 0) & (y >= 0) & (x < H.shape[1] - 1) & (y < H.shape[0] - 1)
    x, y = np.where(ok, x, 0), np.where(ok, y, 0)
    a, b = x.astype(int), y.astype(int); u, v = x - a, y - b
    h = (H[b, a] * (1 - u) + H[b, a + 1] * u) * (1 - v) + (H[b + 1, a] * (1 - u) + H[b + 1, a + 1] * u) * v
    return np.where(ok & np.isfinite(h), h, -1e4)


def enu(lat, lon):
    la, lo = np.radians([lat, lon])
    up = np.array([np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)])
    e = np.array([-np.sin(lo), np.cos(lo), 0]); return e, np.cross(up, e), up


def ecef(lat, lon, h):
    return np.stack(ECEF.transform(lon, lat, h), -1)


def look(base, heading, pitch, roll=0):
    e, n, u = base; h, p, r = np.radians([heading, pitch, roll])
    f = np.cos(p) * (np.sin(h) * e + np.cos(h) * n) + np.sin(p) * u
    right = np.cos(h) * e - np.sin(h) * n; up = np.cross(right, f)
    return f, np.cos(r) * right - np.sin(r) * up, np.sin(r) * right + np.cos(r) * up


def judge(eye, basis, fov, X, step, side, only=None):
    """Pixels per point and what is seen. `step` has one row per vertex level 19 to 26."""
    f, r, u = basis; ppr = 540 / np.tan(np.radians(fov) / 2)
    d = X - eye; dist = np.linalg.norm(d, axis=1); z = d @ f
    inside = (z > 0) & (np.abs(d @ u) * ppr < 540 * z) & (np.abs(d @ r) * ppr < 960 * z)
    drawn = np.clip(np.ceil(19 + np.log2(np.maximum(16.42 * ppr / dist / 4, 1e-9))), 19, 26).astype(int)
    if only is not None:
        drawn[:] = only
    real = step[drawn - 19, np.arange(len(X))]
    full = step.max(0)
    want = np.flatnonzero(inside & (full > .3))
    clear = np.zeros(len(X), bool)
    for k in want:
        far = max(0, 1 - 6e4 / dist[k])  # ground higher than the ray is only possible over the last 60 km (none beyond in these poses)
        n = int(np.clip(min(dist[k], 6e4) / 25, 200, 2400))
        q = far + (1 - far) * np.arange(1, n) / n; q = q[(q * dist[k] > 60) & ((1 - q) * dist[k] > 60)]
        lon, lat, h = BACK.transform(*(eye + q[:, None] * d[k]).T)
        clear[k] = not (ground18(lat, lon) > h + 1.0).any()  # level-18 ground is not exact: 1 m of doubt goes to "seen"
    vert = np.sqrt(np.maximum(1 - ((d / dist[:, None]) @ (X[0] / np.linalg.norm(X[0]))) ** 2, 0))  # how much of a height step faces the eye
    px = lambda s: s * vert * ppr / dist
    return dict(inside=inside, clear=clear, any=inside & (full > .3), dist=dist, drawn=drawn, real=real, full=full, px=px(real), px_full=px(full), vert=vert, ppr=ppr)


def row(name, J, side):
    v = J["clear"]; w = v & (J["real"] > .3)
    n = lambda m: len(set(side[m].tolist()))
    r = dict(pose=name, sides_in_frame=n(J["inside"] & (J["full"] > .3)), sides_seen=n(v), sides_seen_drawn=n(w))
    if J["any"].any():
        r |= dict(px_if_nothing_hid=float(J["px_full"][J["any"]].max()), nearest_in_frame_m=float(J["dist"][J["any"]].min()))
    if v.any():
        k = np.flatnonzero(v)[J["px_full"][v].argmax()]
        r |= dict(nearest_m=float(J["dist"][v].min()), step_m=float(J["full"][v].max()), step_drawn_m=float(J["real"][v].max()),
                  px_most=float(J["px_full"][k]), px_most_at=[int(side[k]), float(J["dist"][k]), float(J["full"][k])], px_drawn=float(J["px"][v].max()))
    return r


if __name__ == "__main__":
    root, views, dive, out = sys.argv[1:5]
    for l in range(18, 24):
        P[l] = Pages(root, l)
    G18 = dense18()
    sides, E, I, O = border()
    side = np.repeat(np.arange(len(sides)), len(E) // len(sides))
    lidar = owner(O[:, 0], O[:, 1], 23)[0] > 19
    steps, top, own = [], None, {v: (owner(I[:, 0], I[:, 1], v), owner(O[:, 0], O[:, 1], v)) for v in range(19, 24)}
    for v in range(19, 27):
        a = height(E[:, 0], E[:, 1], *own[min(v, 23)][0], v); b = height(E[:, 0], E[:, 1], *own[min(v, 23)][1], v)
        steps.append(np.where(lidar, np.abs(a - b), 0)); top = np.maximum(a, b)
        if v > 19:
            c = steps[-1][lidar & (side % (len(sides) // 24) == 0)]; print(f"  the 26 sides of landform_border.rs: p95 {np.quantile(c, .95):.3f} max {c.max():.3f} m")
        s = steps[-1][lidar]; print(f"level {v}: step p50 {np.median(s):.3f} p95 {np.quantile(s, .95):.3f} max {s.max():.3f} m; sides with a point over 0.3 m: {len(set(side[steps[-1] > .3].tolist()))}")
    step = np.array(steps)
    from glo_vs_lidar import st_to_uv
    ij = E / 2.0 ** 32; u, w = st_to_uv(ij[:, 0]), st_to_uv(ij[:, 1])
    lat, lon = np.degrees(np.arctan2(-u, np.hypot(w, 1))), np.degrees(np.arctan2(-1, w))
    k = step.max(0).reshape(-1, 8).argmax(1) + np.arange(len(top) // 8) * 8  # the largest of each 8 neighbours: 15 m along the edge
    side, step, lat, lon, top = side[k], step[:, k], lat[k], lon[k], top[k]
    X = ecef(lat, lon, top)
    print(f"{len(sides)} sides, lat {lat.min():.3f} to {lat.max():.3f}, lon {lon.min():.3f} to {lon.max():.3f}")
    V = json.load(open(views)); poses = {}
    for k in ("vv001", "vv009", "vv014"):
        p = V[k]["pose"]; poses[k] = (p["lat"], p["lon"], p["heading_true"], p["pitch"], p["hag"], p["fov_v_deg"], p["roll"])
    o_ = (40.701214, -111.858794)
    poses |= {"owner": (*o_, 156, 2, 1.7, 40, 0), "owner-ground": (*o_, 156, -35, 1.7, 40, 0), "owner-lowsun": (*o_, 120, 4, 1.7, 40, 0),
              "valley-trees": (*o_, 200, 1, 1.7, 15, 0), "olympus-air": (40.6560, -111.7900, 95, -8, 300, 45, 0),
              "blanche": (40.6560, -111.7710, 148, -6, 500, 40, 0), "snow": (*o_, 156, 2, 1.7, 40, 0)}
    rows = []
    for name, (la, lo, hd, pt, eye_m, fov, roll) in poses.items():
        g = max(float(P[l].sample(np.array([la]), np.array([lo]))[0]) for l in (23, 19) if np.isfinite(P[l].sample(np.array([la]), np.array([lo]))[0]))
        eye = ecef(la, lo, g + eye_m)
        J = judge(eye, look(enu(la, lo), hd, pt, roll), fov, X, step, side)
        rows.append(row(name, J, side)); print(json.dumps(rows[-1]), flush=True)
        if "--hand" in sys.argv and name == "blanche":
            k = np.flatnonzero(J["clear"])[J["px_full"][J["clear"]].argmax()] if J["clear"].any() else np.flatnonzero(J["inside"] & (J["full"] > .3))[0]
            print("BY HAND blanche:", dict(eye=(la, lo, g + eye_m), point=(float(lat[k]), float(lon[k]), float(top[k])), step=float(step.max(0)[k]), dist=float(J["dist"][k]), px=float(J["px_full"][k]), vert=float(J["vert"][k]), level=int(J["drawn"][k]), side=sides[side[k]]))
    keys = [k for s in tomllib.load(open(dive, "rb"))["segment"] for k in s["key"]]
    T = np.array([k["t"] for k in keys]); q = lambda n, f=lambda x: x: np.array([f(k[n]) for k in keys])
    la, lo, h = keys[0]["target"]; base = enu(la, lo); tgt = ecef(la, lo, h); dv = []
    for t in np.unique(np.r_[np.arange(18 if "--low" in sys.argv else 3, T.max(), .25), T.max()]):
        R, pt = np.exp(np.interp(t, T, q("range_m", np.log))), np.interp(t, T, q("pitch_deg"))
        b = look(base, np.interp(t, T, q("heading_deg")), pt)
        r = row(f"dive {t:.2f} s, range {R:.0f} m", judge(tgt - b[0] * R, b, 60, X, step, side), side); dv.append(r)
        if r["sides_seen"]:
            print(json.dumps(r), flush=True)
    json.dump(dict(poses=rows, dive=dv), open(out, "w"), indent=1)
