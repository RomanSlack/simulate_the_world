#!/usr/bin/env python3
"""trees-conifer-0032: distant conifer crowns, candidates vs a brute-force reference.

EVALUATION ONLY (offline, CPU). A stand patch on a slope is rendered three ways with the same
trees (positions on the stand's 4 m jittered lattice, species and variants by hash):

  L0     brute force: the near-conifer archetypes' own meshes (bark and needle-spray cards from
         `cargo run --release -p stw-trees-conifer-stand --example conifer_dump -- DIR`), point
         splatted at SS x SS samples per pixel into a z-buffer, sun visibility from a splatted
         shadow map, then box-filtered to the pixel. Cards are opaque with their kept area
         scaled by COVER (needle sprays are not solid), so this is a reference for silhouette,
         light split and shadows, not for needle-level texture.
  sphere the live stand's explicit crown today: a view disc of the crown spheroid's projected
         area, Lambert-sphere shaded, disc shadows along the sun (1 sample per pixel).
  spire  the crown as the archetype's envelope: a solid of revolution with the species
         profile r(t) = r (1 - t)^p over the crown length, intersected per pixel, cone
         normals (hard terminator), cast shadows of the same solid along the sun.
  spire+ spire with whorl tiers: the radius per tier jittered by hash (ragged silhouettes).

Metrics per distance (1, 3, 8 km at vv014's 4517 px/rad):
  aspect   isolated crowns: width / height of the drawn silhouette (median)
  point    isolated crowns: width at 80 to 90% of height over the max width (pointedness)
  split    crown pixels: lit share and mean(lit) / mean(shade) luminance
  gapc     stand: std of log luminance (crown-gap contrast), dark share (Y < 0.5 median)
  shadow   isolated crown on ground: shadow length along the sun's ground direction / height
  rmse     stand: luminance RMSE vs L0 after a 1 px Gaussian (pixel-locked: same trees)

Usage: spire_eval.py DUMP_DIR OUT_DIR [--sun vv014|side]
"""
import json
import math
import os
import sys

import numpy as np
from PIL import Image

PX_PER_RAD = 1285 / 2 / math.tan(math.radians(16.2 / 2))  # vv014's 55 mm DX framing
CELL = 4.0
SS = int(os.environ.get("SPIRE_SS", "4"))
COVER_CARD = 0.55  # share of a needle-spray card that is needles (not solid)
SKY = 0.22  # sky irradiance relative to the sun's normal irradiance
ALB_NEEDLE = np.array([0.045, 0.085, 0.035])
ALB_BARK = np.array([0.12, 0.10, 0.08])
ALB_GROUND = np.array([0.20, 0.17, 0.12])
T_NEEDLE = 0.4
NARROW = 0.65  # side-view width of the archetypes' needle mass over their top-view radius (L0 aspect 0.24 vs envelope 0.38)  # transmittance / reflectance of a needle card (back lit)

# Near-conifer species (stand/src/near.rs CONIFERS): form (r, b, hc) and profile p.
SPECIES = [
    ("Douglas fir", (2.8, 7.0, 13.0), 0.85),
    ("white fir", (2.8, 7.0, 13.0), 1.0),
    ("subalpine fir", (2.0, 6.0, 10.0), 1.35),
    ("Engelmann spruce", (2.0, 6.0, 10.0), 1.1),
]
VARIANTS = 4
KINDS = ("sphere", "spire", "spire-n", "spire+")


def hash3(i, j, k, s):
    x = (i * 73856093) ^ (j * 19349663) ^ (k * 83492791) ^ (s * 2654435761)
    x &= 0xFFFFFFFF
    x ^= x >> 16
    x = (x * 0x7FEB352D) & 0xFFFFFFFF
    x ^= x >> 15
    x = (x * 0x846CA68B) & 0xFFFFFFFF
    x ^= x >> 16
    return x / 4294967296.0


def load_arch(d):
    out = {}
    dt = np.dtype([("p", "<f4", 3), ("n", "<f4", 3), ("uv", "<f4", 2), ("m", "<u4")])
    for s in range(4):
        for v in range(VARIANTS):
            parts = []
            for k in (0, 1):
                p = os.path.join(d, f"{s}_{v}_{k}")
                vv = np.fromfile(p + ".v", dtype=dt)
                ii = np.fromfile(p + ".i", dtype="<u4").reshape(-1, 3)
                parts.append((vv["p"].astype(np.float64), vv["n"].astype(np.float64), ii))
            out[(s, v)] = parts
    return out


def sample_tris(pos, idx, density, rng):
    """Area-weighted points on triangles, `density` per m2; returns points and tri ids."""
    a, b, c = pos[idx[:, 0]], pos[idx[:, 1]], pos[idx[:, 2]]
    area = 0.5 * np.linalg.norm(np.cross(b - a, c - a), axis=1)
    n = rng.poisson(area * density)
    tid = np.repeat(np.arange(len(idx)), n)
    u, v = rng.random(len(tid)), rng.random(len(tid))
    f = u + v > 1
    u[f], v[f] = 1 - u[f], 1 - v[f]
    pts = a[tid] + u[:, None] * (b[tid] - a[tid]) + v[:, None] * (c[tid] - a[tid])
    nrm = np.cross(b - a, c - a)[tid]
    nrm /= np.linalg.norm(nrm, axis=1, keepdims=True) + 1e-12
    return pts, nrm


class Scene:
    def __init__(self, slope_deg=35.0, view_el_deg=-8.0, sun="vv014", cover=0.5, size=90.0, seed=7):
        s = math.radians(slope_deg)
        self.n = np.array([-math.sin(s), 0.0, math.cos(s)])  # slope faces the camera (-x)
        e = math.radians(view_el_deg)
        self.v = np.array([-math.cos(e), 0.0, math.sin(e)])  # toward the camera
        if sun == "vv014":  # sun 5 deg off behind the camera, 21 deg up
            az, el = math.radians(180 + 5), math.radians(21)
        else:  # golden-hour side light: 70 deg off the view, 8 deg up
            az, el = math.radians(180 + 70), math.radians(8)
        # azimuth measured from +x (the view direction into the scene)
        self.l = np.array([math.cos(el) * math.cos(az), math.cos(el) * math.sin(az), math.sin(el)])
        self.up = np.array([0.0, 0.0, 1.0])
        # in-plane axes: across (y) and up-slope
        self.ta = np.array([0.0, 1.0, 0.0])
        self.tb = np.cross(self.n, self.ta)
        self.tb /= np.linalg.norm(self.tb)
        if self.tb[2] < 0:
            self.tb = -self.tb
        self.size = size
        # trees: one per 4 m cell, kept with probability pe (stand lattice), jittered
        trees = []
        cells = int(size / CELL)
        for i in range(-cells // 2, cells // 2):
            for j in range(-cells // 2, cells // 2):
                sp = int(hash3(i, j, 1, seed) * 4)
                r = SPECIES[sp][1][0]
                lam = min(-math.log(1 - cover) / (math.pi * r * r), 1 / CELL**2)
                if hash3(i, j, 2, seed) >= lam * CELL * CELL:
                    continue
                u = (i + hash3(i, j, 3, seed)) * CELL
                w = (j + hash3(i, j, 4, seed)) * CELL
                base = u * self.tb + w * self.ta
                var = int(hash3(i, j, 5, seed) * VARIANTS)
                rot = hash3(i, j, 6, seed) * 2 * math.pi
                scale = 0.85 + 0.3 * hash3(i, j, 7, seed)
                tint = 0.85 + 0.3 * hash3(i, j, 8, seed)
                trees.append(dict(base=base, sp=sp, var=var, rot=rot, scale=scale, tint=tint))
        self.trees = trees
        # image basis (orthographic along -v): x across, y = up projected
        self.ex = np.cross(self.up, self.v)
        self.ex /= np.linalg.norm(self.ex)
        self.ey = np.cross(self.v, self.ex)


def image_frame(sc, dist, half_extent):
    px = dist / PX_PER_RAD
    W = int(2 * half_extent / px)
    return px, W


def to_img(sc, pts, px, W):
    x = pts @ sc.ex / px + W / 2
    y = W / 2 - pts @ sc.ey / px
    d = pts @ sc.v  # larger = nearer the camera
    return x, y, d


def render_l0(sc, arch, dist, half, rng, isolate=None, ground=True):
    """Brute-force reference: point-splatted archetype meshes, SS x SS per pixel."""
    px, W = image_frame(sc, dist, half)
    sp_px = px / SS
    Ws = W * SS
    pts_all, nrm_all, alb_all, kind_all = [], [], [], []
    dens = 2.0 / (sp_px * sp_px)
    trees = sc.trees if isolate is None else [isolate]
    for t in trees:
        s, v = t["sp"], t["var"]
        c, sn = math.cos(t["rot"]), math.sin(t["rot"])
        R = np.array([[c, -sn, 0], [sn, c, 0], [0, 0, 1]]) * t["scale"]
        for k, (pos, _, idx) in enumerate(arch[(s, v)]):
            d = dens * (COVER_CARD if k == 1 else 1.0)
            p, n = sample_tris(pos, idx, d, rng)
            p = p @ R.T + t["base"]
            n = n @ R[:3, :3].T / t["scale"]
            pts_all.append(p)
            nrm_all.append(n)
            alb = (ALB_NEEDLE if k == 1 else ALB_BARK) * t["tint"]
            alb_all.append(np.broadcast_to(alb, p.shape).copy())
            kind_all.append(np.full(len(p), k))
    P = np.concatenate(pts_all)
    N = np.concatenate(nrm_all)
    A = np.concatenate(alb_all)
    K = np.concatenate(kind_all)
    # shadow map along the sun (orthographic), fine
    lx = np.cross(sc.up, sc.l)
    lx /= np.linalg.norm(lx)
    ly = np.cross(sc.l, lx)
    sm_px = sp_px * 0.7
    sx = (P @ lx) / sm_px
    sy = (P @ ly) / sm_px
    sd = P @ sc.l
    ox, oy = sx.min() - 2, sy.min() - 2
    SW, SH = int(sx.max() - ox) + 3, int(sy.max() - oy) + 3
    sidx = (sy - oy).astype(np.int64) * SW + (sx - ox).astype(np.int64)
    smap = np.full(SW * SH, -1e9)
    np.maximum.at(smap, sidx, sd)
    lit_pts = sd >= smap[sidx] - 0.35  # bias: card thickness
    # shade points
    ndl = N @ sc.l
    ndv = N @ sc.v
    face = np.sign(ndv + 1e-9)
    ndl_f = ndl * face
    direct = np.where(ndl_f > 0, ndl_f, -ndl_f * np.where(K == 1, T_NEEDLE, 0.0))
    col = A * (direct * lit_pts)[:, None] + A * SKY * 0.6
    # splat into the supersampled z-buffer
    x, y, d = to_img(sc, P, sp_px, Ws)
    ok = (x >= 0) & (x < Ws) & (y >= 0) & (y < Ws)
    pid = (y[ok].astype(np.int64) * Ws + x[ok].astype(np.int64))
    zb = np.full(Ws * Ws, -1e9)
    np.maximum.at(zb, pid, d[ok])
    win = d[ok] >= zb[pid] - 1e-6
    img = np.zeros((Ws * Ws, 3))
    img[pid[win]] = col[ok][win]
    cov = np.zeros(Ws * Ws, bool)
    cov[pid[win]] = True
    tree_mask = cov.copy()
    # ground: plane through the origin, under every subpixel not covered
    if ground:
        gy, gx = np.divmod(np.arange(Ws * Ws), Ws)
        gpos = ground_points(sc, (gx + 0.5), (gy + 0.5), sp_px, Ws)
        gs = (gpos @ lx) / sm_px
        gt = (gpos @ ly) / sm_px
        gd = gpos @ sc.l
        gi = np.clip((gt - oy).astype(np.int64), 0, SH - 1) * SW + np.clip((gs - ox).astype(np.int64), 0, SW - 1)
        inside = (gs - ox >= 0) & (gs - ox < SW) & (gt - oy >= 0) & (gt - oy < SH)
        glit = ~(inside & (smap[gi] > gd + 0.3))
        gcol = ALB_GROUND * (max(sc.n @ sc.l, 0) * glit)[:, None] + ALB_GROUND * SKY
        hidden = cov | (zb > (gpos @ sc.v) + 1e-6)
        img[~cov] = gcol[~cov]
        # trees behind the ground plane do not exist here (bases sit on it)
    img = img.reshape(Ws, Ws, 3).reshape(W, SS, W, SS, 3).mean(axis=(1, 3))
    mask = tree_mask.reshape(W, SS, W, SS).mean(axis=(1, 3))
    return img, mask, px


def ground_points(sc, x, y, px, W):
    """Orthographic rays through image (x, y) hitting the slope plane through the origin."""
    o = ((x - W / 2) * px)[:, None] * sc.ex + ((W / 2 - y) * px)[:, None] * sc.ey
    t = -(o @ sc.n) / (sc.v @ sc.n)
    return o + t[:, None] * sc.v


def profile_r(tt, r, p, tiers=None):
    rr = r * np.clip(1 - tt, 0, 1) ** p
    if tiers is not None:
        rr = rr * tiers
    return rr


def render_analytic(sc, dist, half, kind, isolate=None, ground=True, tier_m=1.5):
    """1 sample per pixel; kind: sphere | spire | spire+."""
    px, W = image_frame(sc, dist, half)
    yy, xx = np.mgrid[0:W, 0:W]
    xx = xx.ravel() + 0.5
    yy = yy.ravel() + 0.5
    gpos = ground_points(sc, xx, yy, px, W)
    o = gpos  # ray: gpos + s v, s >= 0
    best = np.full(len(o), -1e9)
    col = np.zeros((len(o), 3))
    hit = np.zeros(len(o), bool)
    trees = sc.trees if isolate is None else [isolate]
    l = sc.l
    # the ground point's sun ray: gpos + s l, shadowed if it hits any crown
    shadow = np.zeros(len(o), bool)
    for t in trees:
        (r, b, hc), prof = SPECIES[t["sp"]][1], SPECIES[t["sp"]][2]
        r, b, hc = r * t["scale"], b * t["scale"], hc * t["scale"]
        base = t["base"]
        z0, z1 = hc - b, hc + b
        if kind == "spire-n":  # envelope narrowed to the archetypes' side-view mass
            r = r * NARROW
        if kind == "sphere":
            # engine: spheroid scaled to a sphere of the same projected area in this view
            cosz = abs(sc.v @ sc.up)
            ry = math.sqrt((b * math.sqrt(1 - cosz**2)) ** 2 + (r * cosz) ** 2)
            rho = math.sqrt(r * ry)
            cen = base + hc * sc.up

            def test(dirv, rho_d):
                q = o - cen
                s = -(q @ dirv)
                dq = q + s[:, None] * dirv
                h = np.einsum("ij,ij->i", dq, dq) < rho_d * rho_d
                return h, s, dq

            h, s, dq = test(sc.v, rho)
            # shadow: disc of the same projected area along the sun
            cosl = abs(l @ sc.up)
            ryl = math.sqrt((b * math.sqrt(1 - cosl**2)) ** 2 + (r * cosl) ** 2)
            hs, ss, _ = test(l, math.sqrt(r * ryl))
            shadow |= hs & (ss > 0)
            nearer = h & (s > best)
            if nearer.any():
                dd = dq[nearer] / rho
                ns = dd + sc.v * np.sqrt(np.clip(1 - np.einsum("ij,ij->i", dd, dd), 0, 1))[:, None]
                c = ALB_NEEDLE * t["tint"]
                ndl = ns @ l
                lam = np.where(ndl > 0, ndl, -ndl * T_NEEDLE)
                col[nearer] = c * lam[:, None] + c * SKY
                best[nearer] = s[nearer]
                hit[nearer] = True
            continue
        # spire: solid of revolution about the vertical axis through base
        tiers_seed = hash3(int(base[0] * 10), int(base[1] * 10), 9, 1)

        def solid_hit(dirv, nsamp=48):
            # closest approach of the ray o + s dirv to the axis; march the height band
            q = o - base
            dh = dirv - (dirv @ sc.up) * sc.up
            qh = q - (q @ sc.up)[:, None] * sc.up
            dh2 = dh @ dh
            # s range where the ray is inside the crown's height band
            dz = dirv @ sc.up
            qz = q @ sc.up
            if abs(dz) < 1e-6:
                return np.zeros(len(o), bool), np.zeros(len(o)), None
            sa, sb = (z0 - qz) / dz, (z1 - qz) / dz
            lo, hi = np.minimum(sa, sb), np.maximum(sa, sb)
            lo = np.maximum(lo, 0.0)
            hitm = np.zeros(len(o), bool)
            sent = np.full(len(o), -1e9)
            pre = hi > lo
            if not pre.any():
                return hitm, sent, None
            # sample from the camera side (large s) down to find the first entry
            for k in range(nsamp):
                f = 1 - (k + 0.5) / nsamp
                s = lo + (hi - lo) * f
                ph = qh + s[:, None] * dh
                rad = np.sqrt(np.einsum("ij,ij->i", ph, ph))
                zz = qz + s * dz
                tt = (zz - z0) / (z1 - z0)
                tier = None
                if kind == "spire+":  # whorl tiers
                    k_t = np.floor((zz - z0) / tier_m)
                    tier = 0.78 + 0.32 * np.modf(np.sin(k_t * 12.9898 + tiers_seed * 78.233) * 43758.5453)[0].__abs__()
                    tier = tier * (1 - 0.25 * np.modf((zz - z0) / tier_m)[0])  # branch tips droop: wider at tier base
                inside = pre & (rad < profile_r(tt, r, prof, tier)) & (tt >= 0) & (tt <= 1) & ~hitm
                sent[inside] = s[inside]
                hitm |= inside
            return hitm, sent, (qh, dh, qz, dz)

        h, s, geo = solid_hit(sc.v)
        hs, ss, _ = solid_hit(l, 24)
        shadow |= hs
        nearer = h & (s > best)
        if nearer.any():
            qh, dh, qz, dz = geo
            ph = qh[nearer] + s[nearer][:, None] * dh
            rad = np.linalg.norm(ph, axis=1) + 1e-9
            radial = ph / rad[:, None]
            # cone normal: radial tilted up by the profile slope
            zz = qz[nearer] + s[nearer] * dz
            tt = np.clip((zz - z0) / (z1 - z0), 0, 0.999)
            drdz = prof * r * (1 - tt) ** (prof - 1) / (z1 - z0)
            ns = radial + drdz[:, None] * sc.up
            ns /= np.linalg.norm(ns, axis=1, keepdims=True)
            c = ALB_NEEDLE * t["tint"]
            ndl = ns @ l
            lam = np.where(ndl > 0, ndl, -ndl * T_NEEDLE)
            # crowns are porous: self-shadow by the crown's own depth toward the sun is folded
            # into the hard terminator here
            col[nearer] = c * lam[:, None] + c * SKY
            best[nearer] = s[nearer]
            hit[nearer] = True
    if ground:
        g = ALB_GROUND * (max(sc.n @ l, 0) * (~shadow))[:, None] + ALB_GROUND * SKY
        col[~hit] = g[~hit]
    return col.reshape(W, W, 3), hit.reshape(W, W).astype(float), px


def lum(img):
    return img @ np.array([0.2126, 0.7152, 0.0722])


def gauss1(img):
    from scipy.ndimage import gaussian_filter
    return gaussian_filter(img, 0.7)


def shape_metrics(mask):
    ys, xs = np.nonzero(mask > 0.5)
    if len(ys) < 3:
        return None
    h = ys.max() - ys.min() + 1
    widths = (mask > 0.5).sum(axis=1)
    rows = np.arange(mask.shape[0])
    top = ys.min()
    wmax = widths.max()
    band = (rows >= top + 0.1 * h) & (rows < top + 0.2 * h)
    wtop = widths[band].mean() if band.any() else widths[top]
    return dict(aspect=float(wmax / h), point=float(wtop / wmax), h=int(h))


def shadow_length(sc, img_lum, mask, px):
    """Length of the darkest connected ground region along the sun's image direction / tree height."""
    W = img_lum.shape[0]
    g = img_lum[mask < 0.01]
    if len(g) == 0:
        return 0.0
    thr = np.percentile(g, 98) * 0.75
    dark = (img_lum < thr) & (mask < 0.01)
    return float(dark.sum() * px * px)


def main():
    dump, out = sys.argv[1], sys.argv[2]
    sun = sys.argv[sys.argv.index("--sun") + 1] if "--sun" in sys.argv else "vv014"
    os.makedirs(out, exist_ok=True)
    arch = load_arch(dump)
    rng = np.random.default_rng(1)
    sc = Scene(sun=sun)
    res = {}
    for dist in (1000.0, 3000.0, 8000.0):
        half = float(os.environ.get("SPIRE_HALF", "30"))
        row = {}
        imgs = {}
        l0, m0, px = render_l0(sc, arch, dist, half, rng)
        imgs["L0"] = l0
        for kind in KINDS:
            imgs[kind] = render_analytic(sc, dist, half, kind)[0]
        Y0 = lum(gauss1(l0))
        for k, im in imgs.items():
            Y = lum(im)
            Yg = lum(gauss1(im))
            ly = np.log(np.maximum(Y, 1e-4))
            row[k] = dict(
                gap_logstd=float(ly.std()),
                dark=float((Y < 0.5 * np.median(Y)).mean()),
                mean=float(Y.mean()),
                rmse=float(np.sqrt(((Yg / Yg.mean() - Y0 / Y0.mean()) ** 2).mean())),
            )
        # isolated crowns: shape, split, shadow area
        iso = {k: [] for k in imgs}
        for ti in range(0, len(sc.trees), max(1, len(sc.trees) // 12)):
            t = dict(sc.trees[ti])
            t["base"] = np.zeros(3)
            for k in imgs:
                if k == "L0":
                    im, m, _ = render_l0(sc, arch, dist, 25.0, rng, isolate=t, ground=True)
                    _, mm, _ = render_l0(sc, arch, dist, 25.0, rng, isolate=t, ground=False)
                    m = mm
                else:
                    im, m, _ = render_analytic(sc, dist, 25.0, k, isolate=t)
                sm = shape_metrics(m)
                if sm is None:
                    continue
                Y = lum(im)
                cp = Y[m > 0.5]
                mid = 0.5 * (cp.max() + cp.min())
                lit = cp > mid
                sm["lit_share"] = float(lit.mean())
                sm["lit_over_shade"] = float(cp[lit].mean() / max(cp[~lit].mean(), 1e-6)) if (~lit).any() and lit.any() else 1.0
                sm["shadow_m2"] = shadow_length(sc, Y, m, px)
                iso[k].append(sm)
        for k in imgs:
            if iso[k]:
                for key in ("aspect", "point", "lit_share", "lit_over_shade", "shadow_m2", "h"):
                    row[k][key] = float(np.median([d[key] for d in iso[k]]))
        res[int(dist)] = row
        # contact strip: L0 | sphere | spire | spire+ (nearest-neighbour upscaled)
        tiles = []
        for k in ("L0",) + KINDS:
            im = imgs[k]
            g = ALB_GROUND * (max(sc.n @ sc.l, 0) + SKY)  # lit ground at 0.75 display
            im = np.clip((im / lum(g) * 0.45) ** (1 / 2.2), 0, 1)
            up = max(1, 360 // im.shape[0])
            tiles.append(np.kron(im, np.ones((up, up, 1))))
        hmax = max(t.shape[0] for t in tiles)
        strip = np.concatenate([np.pad(t, ((0, hmax - t.shape[0]), (0, 4), (0, 0))) for t in tiles], axis=1)
        Image.fromarray((strip * 255).astype(np.uint8)).save(f"{out}/strip_{sun}_{int(dist)}.png")
        print(int(dist), json.dumps(row, indent=None))
    json.dump(res, open(f"{out}/metrics_{sun}.json", "w"), indent=1)


if __name__ == "__main__":
    main()
