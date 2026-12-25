"""How much of the 128 m to 16 m relief the height pages keep, against lidar (band-100-30).

    python band.py PAGES_DIR LIDAR_DIR OUT.jsonl [--level 23|19] [--size 1024]

Both surfaces are averaged to 8 m cells on the same UTM squares. Per octave of wavelength: RMS height of
the lidar, of the pages, of their difference, and their correlation. Windows split like landform_stats.py.
Pages are read with the engine's Catmull-Rom interpolant, at the finest level that holds the window.
"""
import argparse, glob, json, os, struct, sys
import numpy as np, pyproj, tifffile
from pyproj import Transformer

SIDE = 68
TO_ITRF = Transformer.from_crs("EPSG:6319", "EPSG:7912", always_xy=True)
UTM = Transformer.from_crs("EPSG:6341", "EPSG:6318", always_xy=True)  # NAD83(2011) UTM 12N


def uv_to_st(u):
    return np.where(u >= 0, .5 * np.sqrt(1 + 3 * np.maximum(u, 0)), 1 - .5 * np.sqrt(1 - 3 * np.minimum(u, 0)))


def cells(lat, lon, level):
    la, lo = np.radians(lat), np.radians(lon)
    x, y, z = np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)
    return uv_to_st(z / y) * 2.0 ** level, uv_to_st(-x / y) * 2.0 ** level  # face 4


class Pages:
    def __init__(self, root, level):
        self.level, f = level, f"{root}/L{level:02}.pages"
        m = np.memmap(f, np.uint8, "r")
        n = struct.unpack("<I", bytes(m[12:16]))[0]
        d = np.frombuffer(bytes(m[20:20 + 28 * n]), np.dtype([("face", "<u4"), ("pi", "<u4"), ("pj", "<u4"), ("o", "<f4"), ("s", "<f4"), ("a", "<f4"), ("b", "<f4")]))
        self.dir, self.q = d, np.memmap(f, "<u2", "r", offset=20 + 28 * n, shape=(n, SIDE, SIDE))
        ok = d["face"] == 4
        self.at = {(int(a), int(b)): int(k) for k, a, b in zip(np.flatnonzero(ok), d["pi"][ok], d["pj"][ok])}

    def sample(self, lat, lon):
        """Catmull-Rom of the page samples, metres; NaN where there is no page."""
        fi, fj = cells(lat, lon, self.level)
        out = np.full(fi.shape, np.nan)
        pi, pj = (fi // 64).astype(int), (fj // 64).astype(int)
        for a, b in {*zip(pi.ravel().tolist(), pj.ravel().tolist())}:
            k = self.at.get((a, b))
            if k is None:
                continue
            w = (pi == a) & (pj == b)
            x, y = fi[w] - a * 64 + 1.5, fj[w] - b * 64 + 1.5
            x0, y0 = np.floor(x).astype(int), np.floor(y).astype(int)
            wx, wy = cr(x - x0), cr(y - y0)
            q = np.asarray(self.q[k], np.float64)
            s = sum(wy[n] * sum(wx[m] * q[np.clip(y0 - 1 + n, 0, 67), np.clip(x0 - 1 + m, 0, 67)] for m in range(4)) for n in range(4))
            out[w] = float(self.dir["o"][k]) + float(self.dir["s"][k]) * s
        return out


def cr(t):
    t2, t3 = t * t, t * t * t
    return .5 * (-t3 + 2 * t2 - t), .5 * (3 * t3 - 5 * t2 + 2), .5 * (-3 * t3 + 4 * t2 + t), .5 * (t3 - t2)


def detrend(h):
    n = h.shape[0]
    y, x = np.indices(h.shape)
    A = np.c_[x.ravel(), y.ravel(), np.ones(n * n)]
    return h - (A @ np.linalg.lstsq(A, h.ravel(), rcond=None)[0]).reshape(n, n)


def octaves(a, b, dx, waves=(256, 128, 64, 32, 16)):
    """Per octave (long, short edge in m): RMS a, RMS b, RMS (a - b), correlation."""
    n = a.shape[0]
    w = np.hanning(n)[:, None] * np.hanning(n)[None]
    A, B = (np.fft.fft2(detrend(v) * w) for v in (a, b))
    f = np.fft.fftfreq(n, dx)
    k = np.hypot(f[:, None], f[None])
    c = 1 / (n ** 4 * np.mean(w ** 2))
    out = {}
    for lo, hi in zip(waves, waves[1:]):
        m = (k > 1 / lo) & (k <= 1 / hi)
        pa, pb, pd = (np.sum(np.abs(v[m]) ** 2) * c for v in (A, B, A - B))
        x = np.sum((A[m] * np.conj(B[m])).real) * c
        out[f"{hi}-{lo}"] = [round(float(v), 4) for v in (pa ** .5, pb ** .5, pd ** .5, x / max((pa * pb) ** .5, 1e-12))]
    return out


def windows(path, size):
    with tifffile.TiffFile(path) as t:
        p = t.pages[0]
        dx, tie = p.tags["ModelPixelScaleTag"].value[0], p.tags["ModelTiepointTag"].value
        h = p.asarray().astype(np.float32)
    h[(h < -500) | (h > 9000)] = np.nan
    k = int(round(size / dx))
    if h.shape[0] < k:  # the 1 km tiles
        k = h.shape[0] // 32 * 32
    for r in range(h.shape[0] // k):
        for c in range(h.shape[1] // k):
            w = h[r * k:r * k + k, c * k:c * k + k]
            if np.isfinite(w).all():
                yield w, dx, tie[3] + c * k * dx, tie[4] - r * k * dx


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("pages"); ap.add_argument("lidar", nargs="+"); ap.add_argument("--out", required=True)
    ap.add_argument("--level", type=int, default=23); ap.add_argument("--size", type=float, default=1024)
    ap.add_argument("--every", type=int, default=1); ap.add_argument("--shift", type=float, nargs=2, default=(0, 0))
    a = ap.parse_args()
    P = Pages(a.pages, a.level)
    finer = [Pages(a.pages, l) for l in range(a.level + 1, 24) if os.path.exists(f"{a.pages}/L{l:02}.pages")][:1]
    with open(a.out, "a") as out:
        for path in a.lidar:
            for n, (w, dx, e0, n0) in enumerate(windows(path, a.size)):
                if n % a.every:
                    continue
                b = int(round(8 / dx)); m = w.shape[0] // b
                lid = w[:m * b, :m * b].reshape(m, b, m, b).mean((1, 3)).astype(np.float64)
                sub = 4 if a.level >= 21 else 2  # points per 8 m cell and axis
                g = (np.arange(m * sub) + .5) * 8 / sub
                E, N = np.meshgrid(e0 + g + a.shift[0], n0 - g + a.shift[1])
                lon, lat = UTM.transform(E, N)
                lon, lat, _, _ = TO_ITRF.transform(lon, lat, np.full(lon.shape, 1500.), np.full(lon.shape, 2020.))
                if finer and np.isfinite(finer[0].sample(lat[::16, ::16], lon[::16, ::16])).any():
                    continue  # lidar pages reach here: not a place that shows this level
                h = P.sample(lat, lon)
                if not np.isfinite(h).all():
                    continue
                h = h.reshape(m, sub, m, sub).mean((1, 3))
                gy, gx = np.gradient(lid, 8.)
                e, nn = e0 + m * 4, n0 - m * 4
                rec = dict(file=os.path.basename(path), e=e, n=nn, split="test" if (int(e // 1000) + int(nn // 1000)) % 3 == 0 else "fit",
                           level=a.level, elev=round(float(lid.mean())), slope=round(float(np.degrees(np.arctan(np.median(np.hypot(gx, gy))))), 1),
                           bias=round(float((h - lid).mean()), 2), oct=octaves(lid, h, 8.))
                print(json.dumps(rec), file=out, flush=True)
