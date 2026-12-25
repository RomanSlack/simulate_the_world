"""Which data level makes the folds on Olympus's bare rock (cloth-folds, docs/research/cloth-folds-2026-12-25.md).

    python cloth_folds.py LIDAR_1M.tif ROCK_DIR OUT_DIR NAME=PAGES_DIR...

Grey pictures of the pose `west` from the height pages alone, and slope, curvature and edge numbers
on bare rock against the 1 m lidar. CF_EAST=m moves the measured box east (then no pictures). Needs band_handover.py (swarm/band-3-1) beside it.
"""
import json
import os
import sys
from pathlib import Path

import numba as nb
import numpy as np
import rasterio
from PIL import Image
from pyproj import Transformer
from scipy.ndimage import gaussian_filter, map_coordinates, spline_filter

import band_handover as bh

EYE = (40.65631330, -111.78607387, 2478.65)  # bench/paths/view-ridge.path.toml, west
HEAD, PITCH, FOV = 94.38588, -0.52829, 34.113
DX = 0.5
WAVES = [1, 2, 4, 8, 16, 32]


@nb.njit(parallel=True, cache=True)
def shade(h, dx, x0, y0, eye, f, r, u, foc, W, H, sun, tmax):
    out = np.zeros((H, W), np.float32)
    dist = np.full((H, W), np.nan, np.float32)
    ny, nx = h.shape

    def at(x, y):
        a, b = (x - x0) / dx, (y0 - y) / dx
        i, j = int(np.floor(a)), int(np.floor(b))
        if i < 1 or j < 1 or i > nx - 3 or j > ny - 3:
            return np.nan
        a -= i; b -= j
        return (h[j, i] * (1 - a) + h[j, i + 1] * a) * (1 - b) + (h[j + 1, i] * (1 - a) + h[j + 1, i + 1] * a) * b
    for py in nb.prange(H):
        for px in range(W):
            d = f + r * ((px + .5 - W / 2) / foc) + u * ((H / 2 - py - .5) / foc)
            d = d / np.sqrt((d ** 2).sum())
            t, last = 20.0, 20.0
            while t < tmax:
                z = at(eye[0] + d[0] * t, eye[1] + d[1] * t)
                if z > eye[2] + d[2] * t:
                    lo, hi = last, t
                    for _ in range(12):
                        m = .5 * (lo + hi)
                        if at(eye[0] + d[0] * m, eye[1] + d[1] * m) > eye[2] + d[2] * m:
                            hi = m
                        else:
                            lo = m
                    x, y = eye[0] + d[0] * hi, eye[1] + d[1] * hi
                    e = max(dx, hi / foc)
                    gx = (at(x + e, y) - at(x - e, y)) / (2 * e)
                    gy = (at(x, y + e) - at(x, y - e)) / (2 * e)
                    n = np.sqrt(gx * gx + gy * gy + 1)
                    out[py, px] = .04 + .96 * max(0.0, (-gx * sun[0] - gy * sun[1] + sun[2]) / n)
                    dist[py, px] = hi
                    break
                last = t
                t += max(.4, t * .0015)
    return out, dist


def picture(h, x0, y0, eye, name, out, label=None):
    a, p = np.radians(HEAD), np.radians(PITCH)
    f = np.array([np.sin(a) * np.cos(p), np.cos(a) * np.cos(p), np.sin(p)])
    r = np.array([np.cos(a), -np.sin(a), 0.0])
    u = np.cross(r, f)
    W, H = 960, 540
    s = np.array([np.sin(np.radians(280)) * np.cos(np.radians(27)), np.cos(np.radians(280)) * np.cos(np.radians(27)), np.sin(np.radians(27))])
    img, d = shade(h, DX, x0, y0, np.array(eye), f, r, u, H / 2 / np.tan(np.radians(FOV / 2)), W, H, s, 1400.0)
    Image.fromarray((255 * np.clip(img, 0, 1)).astype(np.uint8)).save(out / f"{name}.png")
    return img, d


def numbers(h, dx, mask, strike):
    """Per wavelength band (one octave, difference of Gaussians): relief, streaks and edges.

    streak: RMS slope of the band across the hill over RMS slope down it, both per metre of surface (round
    relief 1). turn: RMS bend of the normal over a quarter wave, degrees. edge: 99th over 50th percentile of it.
    skew: of the bend across the hill, > 0 where crests are sharper than hollows.
    """
    o = {}
    sx, sy, steep = strike  # unit vector along strike (x, y) and 1 / cos of the smooth slope
    for w in WAVES:
        s = w / dx / (2 * np.pi)
        b = gaussian_filter(h, s / 2 ** .5) - gaussian_filter(h, s * 2 ** .5)
        gy, gx = np.gradient(b, dx)
        gy = -gy  # rows run south
        a, d = gx * sx + gy * sy, (-gx * sy + gy * sx) / steep
        g = gaussian_filter(h, s / 2 ** .5)
        k = max(1, int(round(w / 4 / dx)))
        ny, nx = np.gradient(g, dx)
        l = np.sqrt(nx ** 2 + ny ** 2 + 1)
        n = np.stack([nx / l, ny / l, 1 / l])
        dot = lambda ax: np.clip((np.roll(n, k, ax) * np.roll(n, -k, ax)).sum(0), -1, 1)
        t = np.degrees(np.hypot(np.arccos(dot(1)), np.arccos(dot(2))))[mask]
        o[w] = dict(relief=float(np.sqrt((b[mask] ** 2).mean())), streak=float(np.sqrt((a[mask] ** 2).mean() / (d[mask] ** 2).mean())),
                    turn=float(np.sqrt((t ** 2).mean())), edge=float(np.percentile(t, 99) / np.median(t)))
    return o


def sample(d, level, E, N):
    """band_handover.sample with an overlay file (rockNN.pages) and nan where no page is."""
    files = [p for p in (d / f"L{level}.pages", d / f"rock{level}.pages") if p.exists()]
    s, t = bh.face4(E, N)
    x, y = s * 2.0 ** level, t * 2.0 ** level
    i0, j0 = int(x.min()) - 3, int(y.min()) - 3
    g = None
    for p in files:
        q = bh.Pages(p).cells(i0, j0, int(x.max()) + 4 - i0, int(y.max()) + 4 - j0)
        g = q if g is None else np.where(np.isnan(q), g, q)
    jac = abs((x[1, 1] - x[1, 0]) * (y[1, 1] - y[0, 1]) - (x[1, 1] - x[0, 1]) * (y[1, 1] - y[1, 0]))
    cell = DX / np.sqrt(jac)
    h, sl = np.empty_like(x), np.empty_like(x)
    bh.catmull(g, x - i0, y - j0, h, sl, cell)
    u = float(1 << (32 - level))
    return h, sl, (x - i0) * u, (y - j0) * u, cell / u


def main():
    tif, rockdir, out = sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3])
    sets = [a.split("=") for a in sys.argv[4:]]
    out.mkdir(parents=True, exist_ok=True)
    e0, n0 = Transformer.from_crs(4326, 32612, always_xy=True).transform(EYE[1], EYE[0])
    eye = (e0, n0, EYE[2])
    east = float(os.environ.get("CF_EAST", "0"))
    x0, y0, nx, ny = e0 - 60 + east, n0 + 420, 2200 if east else 3200, 1680
    E, N = np.meshgrid(x0 + np.arange(nx) * DX, y0 - np.arange(ny) * DX)
    H = {}
    with rasterio.open(tif) as src:
        r0, c0 = src.index(x0 - 20, y0 + 20)
        win = ((r0, r0 + ny // 2 + 40), (c0, c0 + nx // 2 + 40))
        L, t = src.read(1, window=win).astype(np.float64), src.window_transform(win)
    at = lambda e, n: [(n - t.f) / t.e - .5, (e - t.c) / t.a - .5]
    H["lidar"] = map_coordinates(spline_filter(L, 3), at(E, N), order=3, prefilter=False)
    H["lidar, linear"] = map_coordinates(L, at(E, N), order=1)
    unit = bh.noise_unit()
    for name, d in sets:
        lv = [int(p.stem[1:]) for p in Path(d).glob("L2?.pages")]
        for v in (range(max(lv), 19, -1) if name == "v4" else [max(lv)]):
            h, sl, x, y, fin = sample(Path(d), v, E, N)
            if v > 23:  # the engine takes the deepest page a cluster lies in
                hole = np.isnan(h)
                print(name, "no page of level", v, "on", round(float(hole.mean()), 3), flush=True)
                b = sample(Path(d), 23, E, N)
                h, sl = np.where(hole, b[0], h), np.where(hole, b[1], sl)
            H[f"{name} L{v}"] = h
            if v == max(lv):
                H[f"{name} L{v}+noise"] = h + bh.refine(x, y, fin, sl, unit, range(6, 33 - v))
            print(name, v, "cell", round(fin * 2 ** (32 - v), 3), "m", flush=True)
    off = np.median(H["v4 L23"][::8, ::8] - H["lidar"][::8, ::8])
    H["lidar"] += off
    H["lidar, linear"] += off
    s, tt = bh.face4(E, N)
    rock = bh.Pages(next(rockdir.glob("*18.pages")), True)
    i, j = np.floor(s * 2 ** 18).astype(int), np.floor(tt * 2 ** 18).astype(int)
    g = rock.cells(i.min(), j.min(), int(np.ptp(i)) + 1, int(np.ptp(j)) + 1)
    share = (np.nan_to_num(g).astype(np.uint32) & 255)[j - j.min(), i - i.min()] / 255
    gy, gx = np.gradient(gaussian_filter(H["lidar"], 20 / DX), DX)
    gy = -gy
    m = np.hypot(gx, gy)
    strike = (-gy / m, gx / m, np.sqrt(1 + m * m))
    deg = np.degrees(np.arctan(m))
    mask = (share > .85) & (deg > 38) & ((east != 0) | (np.hypot(E - e0, N - n0) < 1000) & (E > e0 + 80))
    mask[:100] = mask[-100:] = mask[:, :100] = mask[:, -100:] = False
    print("bare rock over 38 deg:", int(mask.sum() * DX * DX), "m2, slope p10 p50 p90", np.percentile(deg[mask], [10, 50, 90]).round(1), flush=True)
    # the survey itself: how much of it is flat filling between ground points (a triangle has no second difference)
    q = np.maximum(np.abs(L[1:-1, 2:] + L[1:-1, :-2] - 2 * L[1:-1, 1:-1]), np.abs(L[2:, 1:-1] + L[:-2, 1:-1] - 2 * L[1:-1, 1:-1]))
    q = np.maximum(q, np.abs(L[2:, 2:] + L[:-2, :-2] - L[2:, :-2] - L[:-2, 2:]) / 4)
    r = map_coordinates(mask.astype(float), [(y0 - (t.f + (np.arange(1, L.shape[0] - 1)[:, None] + .5) * t.e + 0 * q)) / DX,
                                             (t.c + (np.arange(1, L.shape[1] - 1)[None] + .5) * t.a + 0 * q - x0) / DX], order=0) > 0
    print("survey cells on it with no bend over 1 / 2 / 5 cm:", [round(float((q[r] < c).mean()), 3) for c in (.01, .02, .05)], "median bend", round(float(np.median(q[r])), 3), "m", flush=True)
    # quiet and broken rock: relief of 4 to 16 m in the survey, below and above its median
    b = gaussian_filter(H["lidar"], 4 / DX / 6.28) - gaussian_filter(H["lidar"], 16 / DX / 6.28)
    rough = np.sqrt(gaussian_filter(b ** 2, 15 / DX))
    quiet = mask & (rough < np.median(rough[mask]))
    # controls: noise that is round in plan, and noise that is round on the rock face
    rng = np.random.default_rng(1).standard_normal(E.shape)
    H["round in plan"] = H["v4 L20"] * 0 + sum(gaussian_filter(rng, w / DX / 6.28) * w ** 2 for w in WAVES)
    c = float(np.median(1 / strike[2][mask]))
    a = float(np.median(np.arctan2(-strike[0][mask], strike[1][mask])))  # fall line, x right y up
    ky, kx = np.meshgrid(np.fft.fftfreq(ny), np.fft.fftfreq(nx), indexing="ij")
    ky = -ky
    kf, ks = kx * np.cos(a) + ky * np.sin(a), -kx * np.sin(a) + ky * np.cos(a)
    H["round on the face"] = np.fft.ifft2(np.fft.fft2(rng) / (1e-4 + ks ** 2 + (kf * c) ** 2)).real
    for k in list(H):
        if k.endswith("L23") or k.endswith("L24"):
            for m in (1, 2):  # the drawn triangles: heights only every m metres
                n = int(m / DX)
                e = map_coordinates(H[k][::n, ::n], np.indices(E.shape) / n, order=1, mode="nearest") - H[k]
                print(f"mesh of {m} m on {k}: height error rms {100 * e[mask].std():.1f} cm, p99 {100 * np.percentile(np.abs(e[mask]), 99):.0f} cm", flush=True)
    best = min(((np.std((map_coordinates(H["v4 L23"][::1], [np.indices(E.shape)[0][::4, ::4] + dy, np.indices(E.shape)[1][::4, ::4] + dx], order=1) - H["lidar"][::4, ::4])[mask[::4, ::4]]), dx * DX, -dy * DX)
                for dx in range(-5, 6) for dy in range(-5, 6)))
    print("v4 L23 against the lidar after the best shift (rms m, east, north):", np.round(best, 3), flush=True)
    res = {}
    for part, sel in (("quiet", quiet), ("broken", mask & ~quiet)):
        print(part, {k: {w: (round(100 * q["relief"], 1), round(q["streak"], 2), round(q["turn"], 1)) for w, q in numbers(H[k], DX, sel, strike).items()}
                     for k in ("lidar", "v4 L23", "g1 L24", "r4 L24")}, flush=True)
    for k, h in H.items():
        gy, gx = np.gradient(h, DX)
        res[k] = dict(slope=np.percentile(np.degrees(np.arctan(np.hypot(gx, gy)))[mask], [5, 25, 50, 75, 95]).round(1).tolist(), **{str(w): v for w, v in numbers(h, DX, mask, strike).items()})
        print(f"{k:16s} slope {res[k]['slope']}  error to lidar {np.std((h - H['lidar'])[mask]):.3f} m", flush=True)
    json.dump(res, open(out / "numbers.json", "w"))
    for what, f in (("relief", 100), ("streak", 1), ("turn", 1), ("edge", 1)):
        print(f"\n{what + (' cm' if f > 1 else ''):18s}" + "".join(f"{w:>8}" for w in WAVES))
        for k in H:
            print(f"{k:18s}" + "".join(f"{f * res[k][str(w)][what]:8.2f}" for w in WAVES), flush=True)
    for k, h in H.items() if not east else ():
        _, d = picture(h, x0, y0, eye, k.replace(" ", "_").replace(",", ""), out)
        if k == "lidar":
            print("range of the picture, m, p5 p50 p95:", np.nanpercentile(d, [5, 50, 95]).round(), flush=True)


if __name__ == "__main__":
    main()
