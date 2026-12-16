#!/usr/bin/env python3
"""Build the realism-judge calibration set under $STW_DATA/bench/judges/calib/.

Three parts, each with an order known by construction:
  real/      selected licensed photos, centre-cropped to 768x512 (3:2)
  degraded/  per photo, 7 degradation ladders x 4 severities (severity 0 = the photo)
  render/    procedural renders of the real Wasatch DEM (Copernicus GLO-30) from
             random valley and foothill cameras, at 4 designed quality levels:
             q1 flat Lambert, q2 + sky gradient and aerial perspective,
             q3 + cast shadows, albedo noise, snow line, q4 + sub-pixel detail,
             sensor noise, vignette, filmic tone curve.
The render order q1 < q2 < q3 < q4 < photo is a design assumption, not a measured
human ranking; the blind pairwise judge run checks it (docs/research/06).

Everything is a pure function of (photo bytes, integer seeds, DEM). No textures.

Usage: build_calib.py --root /data/stw/bench/judges/calib --select select.txt
"""
import argparse
import io
import json
import os

import numpy as np
import rasterio
from PIL import Image
from scipy import ndimage
from skimage.restoration import denoise_tv_chambolle

W, H = 768, 512
DEM = "/data/stw/raw/copernicus_glo30/Copernicus_DSM_COG_10_N40_00_W112_00_DEM.tif"


# ---------------------------------------------------------------- photos
def crop_photo(path):
    im = Image.open(path).convert("RGB")
    w, h = im.size
    s = max(W / w, H / h)
    im = im.resize((round(w * s), round(h * s)), Image.LANCZOS)
    w, h = im.size
    x0, y0 = (w - W) // 2, (h - H) // 2
    return np.asarray(im.crop((x0, y0, x0 + W, y0 + H)), dtype=np.float32) / 255.0


def to_u8(a):
    return (np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)


def degrade(img, kind, s, rng):
    """s in 1..3, increasing severity."""
    if kind == "blur":
        return ndimage.gaussian_filter(img, (0.8 * 2 ** (s - 1),) * 2 + (0,))
    if kind == "jpeg":
        buf = io.BytesIO()
        Image.fromarray(to_u8(img)).save(buf, "JPEG", quality=[30, 12, 5][s - 1])
        return np.asarray(Image.open(buf), dtype=np.float32) / 255.0
    if kind == "noise":
        return img + rng.normal(0, [0.02, 0.05, 0.10][s - 1], img.shape).astype(np.float32)
    if kind == "plastic":  # edge-preserving smoothing: CG-like texture loss
        return denoise_tv_chambolle(img, weight=[0.04, 0.10, 0.25][s - 1], channel_axis=-1)
    if kind == "posterize":
        n = [24, 10, 5][s - 1]
        return np.round(img * (n - 1)) / (n - 1)
    if kind == "saturate":  # game-style grading: saturation and contrast up
        k = [1.35, 1.8, 2.5][s - 1]
        y = img @ np.array([0.2126, 0.7152, 0.0722], np.float32)
        out = y[..., None] + (img - y[..., None]) * k
        return 0.5 + (out - 0.5) * (1 + 0.15 * s)
    if kind == "alias":  # point-sampled downscale then nearest upscale
        f = [1.5, 2.5, 4.0][s - 1]
        small = Image.fromarray(to_u8(img)).resize((round(W / f), round(H / f)), Image.NEAREST)
        return np.asarray(small.resize((W, H), Image.NEAREST), dtype=np.float32) / 255.0
    raise ValueError(kind)


KINDS = ["blur", "jpeg", "noise", "plastic", "posterize", "saturate", "alias"]


# ---------------------------------------------------------------- renderer
def hash_noise(shape, seed, octaves=5, base=8.0):
    """Deterministic value-noise fBm from integer-seeded lattices."""
    out = np.zeros(shape, np.float32)
    amp, tot = 1.0, 0.0
    for o in range(octaves):
        r = np.random.default_rng(seed * 1000 + o)
        g = int(base * 2 ** o) + 2
        lat = r.random((g, g)).astype(np.float32)
        out += amp * ndimage.zoom(lat, (shape[0] / g, shape[1] / g), order=3)[: shape[0], : shape[1]]
        tot += amp
        amp *= 0.55
    return out / tot


class Terrain:
    def __init__(self):
        with rasterio.open(DEM) as d:
            self.z = d.read(1).astype(np.float32)
        self.lat0, self.lon0 = 41.0, -112.0
        self.dy = 1 / 3600 * 111_000.0
        self.dx = 1 / 3600 * 111_000.0 * np.cos(np.radians(40.6))
        gy, gx = np.gradient(self.z, self.dy, self.dx)
        n = np.stack([-gx, gy, np.ones_like(gx)], -1)  # east, north, up
        self.n = n / np.linalg.norm(n, axis=-1, keepdims=True)
        self.slope = np.degrees(np.arccos(self.n[..., 2]))
        self.albedo_noise = hash_noise(self.z.shape, 7, octaves=6, base=16)

    def shadow(self, sun):
        """Cast shadows on the DEM grid by marching toward the sun (downsampled x2)."""
        z = self.z[::2, ::2]
        dx, dy = self.dx * 2, self.dy * 2
        lit = np.ones_like(z, bool)
        az = np.arctan2(sun[0], sun[1])
        tan_el = sun[2] / np.hypot(sun[0], sun[1])
        yy, xx = np.mgrid[0 : z.shape[0], 0 : z.shape[1]].astype(np.float32)
        for d in np.geomspace(60, 15000, 90):
            sx = xx + np.sin(az) * d / dx
            sy = yy - np.cos(az) * d / dy
            h = ndimage.map_coordinates(z, [sy, sx], order=1, mode="nearest")
            lit &= h < z + d * tan_el
        return ndimage.zoom(lit.astype(np.float32), 2, order=1)[: self.z.shape[0], : self.z.shape[1]]

    def sample(self, arr, e, n):
        """Bilinear sample of grid array at local metres east/north of (lat0, lon0)."""
        col = e / self.dx
        row = -n / self.dy
        return ndimage.map_coordinates(arr, [row, col], order=1, mode="nearest")


def render(T, cam_e, cam_n, cam_up, yaw, pitch, q, seed, sun, lit_grid):
    fov = np.radians(55)
    f = (W / 2) / np.tan(fov / 2)
    cols = (np.arange(W) - W / 2 + 0.5) / f
    dirs_e = np.sin(yaw) + cols * np.cos(yaw)
    dirs_n = np.cos(yaw) - cols * np.sin(yaw)
    norm = np.hypot(dirs_e, dirs_n)
    dirs_e, dirs_n = dirs_e / norm, dirs_n / norm
    zs = np.geomspace(30, 40000, 1400).astype(np.float32)
    E = cam_e + zs[:, None] * dirs_e[None]
    N = cam_n + zs[:, None] * dirs_n[None]
    h = T.sample(T.z, E, N)
    horizon = H / 2 - pitch * f
    zc = zs[:, None] * np.cos(np.arctan(cols))[None]  # planar depth
    # earth curvature drop
    ytop = horizon - (h - zs[:, None] ** 2 / (2 * 6.371e6 / 1.13) - cam_up) / zc * f
    m = np.minimum.accumulate(ytop, axis=0)
    rows = np.arange(H) + 0.5
    idx = np.empty((H, W), np.int64)
    for c in range(W):
        idx[:, c] = np.searchsorted(-m[:, c], -rows, side="left")
    sky = idx >= len(zs)
    k = np.minimum(idx, len(zs) - 1)
    cc = np.broadcast_to(np.arange(W), (H, W))
    pe, pn, ph, dist = E[k, cc], N[k, cc], h[k, cc], zs[k]
    nrm = np.stack([T.sample(T.n[..., i], pe, pn) for i in range(3)], -1)
    slope = T.sample(T.slope, pe, pn)
    lam = np.clip(nrm @ sun, 0, 1)
    # land cover by elevation and slope (no humans: sagebrush steppe in the valley)
    steppe = np.array([0.34, 0.33, 0.26])
    oak = np.array([0.20, 0.24, 0.12])
    conifer = np.array([0.10, 0.15, 0.09])
    rock = np.array([0.45, 0.43, 0.40])
    snow = np.array([0.90, 0.92, 0.95])
    t1 = np.clip((ph - 1600) / 300, 0, 1)[..., None]
    t2 = np.clip((ph - 2300) / 300, 0, 1)[..., None]
    alb = steppe * (1 - t1) + oak * t1
    alb = alb * (1 - t2) + conifer * t2
    alb = np.where((slope > 38)[..., None] | (ph > 3050)[..., None], rock, alb)
    if q >= 3:
        an = T.sample(T.albedo_noise, pe, pn)[..., None]
        alb = alb * (0.65 + 0.7 * an)
        sn = np.clip((ph - 2900 + 400 * (an[..., 0] - 0.5)) / 150, 0, 1) * (slope < 40)
        alb = alb * (1 - sn[..., None]) + snow * sn[..., None]
        shadow = T.sample(lit_grid, pe, pn)
    else:
        shadow = 1.0
    sun_rgb = np.array([1.0, 0.95, 0.85]) * 2.2
    amb = np.array([0.35, 0.42, 0.55]) * (0.5 + 0.5 * nrm[..., 2:3])
    col = alb * (lam[..., None] * sun_rgb * np.asarray(shadow)[..., None] + amb)
    vy = (horizon - rows)[:, None] / f
    if q >= 2:
        skyc = np.array([0.75, 0.82, 0.92]) * np.exp(-np.clip(vy, 0, None)[..., None] * 2.5) + \
            np.array([0.25, 0.42, 0.75]) * (1 - np.exp(-np.clip(vy, 0, None)[..., None] * 2.5))
        skyc = np.broadcast_to(skyc, (H, W, 3))
        fog = 1 - np.exp(-dist / 28000.0)[..., None]
        haze = np.array([0.70, 0.78, 0.88])
        col = col * (1 - fog) + haze * fog
    else:
        skyc = np.broadcast_to(np.array([0.45, 0.62, 0.85]), (H, W, 3))
    img = np.where(sky[..., None], skyc, col)
    if q >= 4:
        r = np.random.default_rng(seed)
        detail = hash_noise((H, W), seed + 99, octaves=4, base=96)
        img = img * np.where(sky[..., None], 1.0, 0.85 + 0.3 * detail[..., None])
        yy, xx = np.mgrid[0:H, 0:W]
        vig = 1 - 0.12 * (((xx - W / 2) / W) ** 2 + ((yy - H / 2) / H) ** 2) * 2
        img = img * vig[..., None]
        img = 1 - np.exp(-1.5 * img)  # exponential shoulder, keeps mid contrast
        img = img + r.normal(0, 0.012, img.shape)
        img = ndimage.gaussian_filter(img, (0.5, 0.5, 0))  # lens softness
    else:
        img = np.clip(img, 0, 1)
    return np.clip(img, 0, 1) ** (1 / 1.15)


def make_cameras(T, n, seed):
    """Random cameras in the valley and foothills looking toward the Wasatch."""
    r = np.random.default_rng(seed)
    cams = []
    while len(cams) < n:
        lat = r.uniform(40.45, 40.80)
        lon = r.uniform(-112.02, -111.82)
        e = (lon - T.lon0) * 3600 * T.dx
        nn = (lat - T.lat0) * 3600 * T.dy
        g = float(T.sample(T.z, np.array([e]), np.array([nn]))[0])
        if g > 1900:
            continue
        yaw = np.radians(r.uniform(60, 130))  # east-ish
        cams.append((e, nn, g + r.uniform(30, 400), yaw, np.radians(r.uniform(-6, 1))))
    return cams


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default="/data/stw/bench/judges/calib")
    ap.add_argument("--select", help="file listing candidate jpgs to use as real photos")
    ap.add_argument("--renders", type=int, default=32)
    ap.add_argument("--shard", default="0/1", help="k/n: this process builds photos with index %% n == k")
    a = ap.parse_args()
    root = a.root
    meta = open(os.path.join(root, "items.jsonl"), "a")

    def rec(**kw):
        meta.write(json.dumps(kw) + "\n")
        meta.flush()

    if a.select:
        os.makedirs(os.path.join(root, "real"), exist_ok=True)
        os.makedirs(os.path.join(root, "degraded"), exist_ok=True)
        names = [x.strip() for x in open(a.select) if x.strip() and not x.startswith("#")]
        k, n = map(int, a.shard.split("/"))
        for i, nm in enumerate(names):
            if i % n != k:
                continue
            pid = "p%03d" % i
            out = os.path.join(root, "real", pid + ".png")
            if os.path.exists(out):
                continue
            img = crop_photo(os.path.join(root, "real_candidates", nm))
            Image.fromarray(to_u8(img)).save(out)
            rec(id=pid, kind="real", src=nm, path=os.path.relpath(out, root))
            for kd in KINDS:
                for s in (1, 2, 3):
                    rng = np.random.default_rng(i * 100 + s)
                    p = os.path.join(root, "degraded", f"{pid}_{kd}{s}.png")
                    Image.fromarray(to_u8(degrade(img, kd, s, rng))).save(p)
                    rec(id=f"{pid}_{kd}{s}", kind="degraded", photo=pid, deg=kd, sev=s,
                        path=os.path.relpath(p, root))
            print("photo", pid, flush=True)
    if a.renders:
        os.makedirs(os.path.join(root, "render"), exist_ok=True)
        T = Terrain()
        sun = np.array([0.20, -0.85, 0.48])  # from the south, sun elevation about 29 deg
        sun = sun / np.linalg.norm(sun)
        lit = T.shadow(sun)
        for j, cam in enumerate(make_cameras(T, a.renders, seed=2026)):
            for q in (1, 2, 3, 4):
                p = os.path.join(root, "render", f"r{j:03d}_q{q}.png")
                if os.path.exists(p):
                    continue
                img = render(T, *cam, q=q, seed=j, sun=sun, lit_grid=lit)
                Image.fromarray(to_u8(img)).save(p)
                rec(id=f"r{j:03d}_q{q}", kind="render", view=j, q=q, path=os.path.relpath(p, root))
            print("render", j, flush=True)


if __name__ == "__main__":
    main()
