"""Opt-in L24/L25 weathering study. Run from engine with the pipeline Python.
See docs/research/olympus-joints.md. Reads v4, writes a separate page directory.
"""
import argparse
import json
import struct
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter
from scipy.sparse import csr_matrix
from scipy.sparse.linalg import spsolve

import build_pages as bp

# A fixed face-4 study window. Page indices at L23, including the west rib.
PI, PJ, COUNT = 3744, 33901, 6
P = bp.PAGE
SEED = 0x5354575F4E503031 ^ 9  # height.rs world seed and terrain layer
ENTRY = np.dtype([("key", "<u4", 3), ("offset", "<f4"), ("scale", "<f4"),
                  ("lo", "<f4"), ("hi", "<f4")])


def read_patch(path, level, pi, pj, count, overlay=None):
    """Read the requested square only. The full L23 file is about 5 GB."""
    pages = np.full((count, count, bp.SIDE, bp.SIDE), np.nan)
    for path in ([path, overlay] if overlay else [path]):
        with path.open("rb") as f:
            magic, lev, n, side = struct.unpack("<8sIII", f.read(20))
        if (magic, lev, side) != (b"STWTPG01", level, bp.SIDE):
            raise ValueError(f"Unexpected page header in {path}")
        index = np.memmap(path, ENTRY, "r", offset=20, shape=(n,))
        q = np.memmap(path, "<u2", "r", offset=20 + index.nbytes, shape=(n, side, side))
        face, x, y = index["key"].T
        ids, = np.where((face == bp.FACE) & (x >= pi) & (x < pi + count)
                        & (y >= pj) & (y < pj + count))
        pages[y[ids] - pj, x[ids] - pi] = (index["offset"][ids, None, None]
                                          + index["scale"][ids, None, None] * q[ids].astype(float))
    if not np.isfinite(pages).all():
        raise ValueError(f"Incomplete Olympus coverage in {path}")
    return pages


def mosaic(pages):
    n = len(pages) * P
    b = bp.BORDER
    return pages[:, :, b:-b, b:-b].transpose(0, 2, 1, 3).reshape(n, n)


def expand(h):
    """Conservative subdivision of cell averages. Sibling offsets cancel."""
    for axis in (0, 1):
        a = np.swapaxes(h, 0, axis)
        pad = np.pad(a, ((2, 2), (0, 0)), mode="edge")
        d = (22 * (pad[3:-1] - pad[1:-3]) - 3 * (pad[4:] - pad[:-4])) / 128
        h = np.swapaxes(np.stack((a - d, a + d), axis=1).reshape(-1, a.shape[1]), 0, axis)
    return h


def reduce2(h):
    return (h[::2, ::2] + h[::2, 1::2] + h[1::2, ::2] + h[1::2, 1::2]) * 0.25


def axes():
    """Local east/north metres per i,j step, including cube-face skew."""
    i, j = (PI + COUNT / 2) * P, (PJ + COUNT / 2) * P
    lat, lon = bp.cell_latlon(bp.FACE, 23, [i, i + 1, i], [j, j, j + 1])
    geod = bp.pyproj.Geod(ellps="WGS84")
    az, _, dist = geod.inv(lon[[0, 0]], lat[[0, 0]], lon[1:], lat[1:])
    return np.array([np.sin(np.radians(az)), np.cos(np.radians(az))]) * dist


def rock_hash(band, family):
    key = band.astype(np.uint64) ^ np.uint64(SEED + family)
    key = (key ^ (key >> 30)) * np.uint64(0xbf58476d1ce4e5b9)
    key = (key ^ (key >> 27)) * np.uint64(0x94d049bb133111eb)
    key ^= key >> 31
    return key


def joint(distance, spacing, width, family, *, angular=False):
    """A finite weathering zone around each irregularly spaced fracture plane."""
    band = np.floor(distance / spacing).astype(np.int64)
    key = rock_hash(band, family)
    center = (0.25 + 0.5 * (key & 65535) / 65535) * spacing
    # Width < spacing/4 keeps every cut and its derivative zero at band edges.
    r = (distance - band * spacing - center) / width
    strength = 0.35 + 0.65 * ((key >> 16) & 65535) / 65535
    if angular:
        return strength * np.maximum(1 - np.abs(r), 0)
    return strength * np.maximum(1 - r * r, 0) ** 2


def smooth(t):
    u = np.clip(t, 0, 1)
    return u * u * (3 - 2 * u)


def reconstruct(h):
    """Return smooth control and weathered cells at L25, including a guard ring."""
    base = expand(expand(h))
    basis = axes()
    j, i = np.ogrid[:len(base), :len(base)]
    # Fixed tangent origin on Earth, independent of the viewer and render level.
    i, j = (i + 0.5) / 4 - P, (j + 0.5) / 4 - P
    east, north = [a * i + b * j for a, b in basis]
    up = base - 2500
    # Hypotheses in metres, not a survey of Olympus joint orientation.
    bedding = joint(0.36 * east - 0.48 * north + 0.80 * up, 5.4, 0.78, 1)
    cross = joint(0.84 * east + 0.54 * north - 0.06 * up, 3.1, 0.59, 2)

    # Limit weathering to steep rock. Local variation in slope distinguishes
    # rough, broken margins from intact slabs. Intersections weather faster.
    dj, di = np.gradient(gaussian_filter(h, 1))
    de, dn = [a * di + b * dj for a, b in np.linalg.inv(basis.T)]
    rough = np.hypot(de - gaussian_filter(de, 4), dn - gaussian_filter(dn, 4))
    exposure = smooth((np.hypot(de, dn) - 0.72) / 0.55) * (0.25 + 0.75 * smooth(rough / 0.45))
    edge = np.minimum(np.minimum(i, j), COUNT * P - np.maximum(i, j))
    loss = (0.34 * bedding + 0.24 * cross + 0.21 * bedding * cross)
    loss *= np.clip(expand(expand(exposure)), 0, 1) * smooth((edge - 10) / 18)

    # Keep only unresolved relief. Lift back a smooth prediction of the lost
    # volume so each measured 4x4 footprint keeps its mean, without box steps.
    return base, base + (expand(expand(reduce2(reduce2(loss)))) - loss)


def weights(t):
    return np.array([-t * (1 - t)**2, 2 - 5*t*t + 3*t**3, t + 4*t*t - 3*t**3, -t*t + t**3]).T / 2


def perimeter(n):
    u = np.arange(n)
    x = np.concatenate([u, np.full(n, n), n - u, np.zeros(n, dtype=int)])
    return np.roll(x, n), x


def trace(h, scale):
    """Catmull-Rom data height on the study rim at the given vertices per L23 cell."""
    n = P * COUNT
    y, x = perimeter(n * scale)

    def stencil(v):
        s = v / scale + P - 0.5
        return np.floor(s).astype(int)[:, None] + np.arange(-1, 3), weights(s % 1)

    j, wy = stencil(y)
    i, wx = stencil(x)
    return (h[j[:, :, None], i[:, None, :]] * wy[:, :, None] * wx[:, None, :]).sum((1, 2))


def fit_rim(h, source, scale):
    """Match the measured data trace using only ghost samples, including corners."""
    n = P * COUNT * scale
    y, x = perimeter(n)
    d = np.arange(-2, 2)
    i = x[:, None, None] + d
    j = y[:, None, None] + d[:, None]
    ghost = (i < 0) | (j < 0) | (i >= n) | (j >= n)
    w = np.array([-1, 9, 9, -1]) / 16
    stencil = np.broadcast_to(np.outer(w, w), ghost.shape)
    idx = (j + P * scale) * len(h) + i + P * scale
    ids, columns = np.unique(idx[ghost], return_inverse=True)
    a = csr_matrix((stencil[ghost], (np.nonzero(ghost)[0], columns)))
    delta = trace(source, scale) - (stencil * h.ravel()[idx]).sum((1, 2))
    # Minimum squared change satisfying every rim vertex simultaneously.
    h.flat[ids] += a.T @ spsolve(a @ a.T, delta)


def write_patch(out, level, h, source):
    scale = 1 << (level - 23)
    fit_rim(h, source, scale)
    start, count = scale * P, scale * COUNT
    lev = bp.Level(level)
    # Supply real neighbouring samples even on the four outside edges.
    keys = []
    for y in range(-1, count + 1):
        for x in range(-1, count + 1):
            key = bp.FACE, PI * scale + x, PJ * scale + y
            r, c = start + y * P, start + x * P
            lev.pages[key] = h[r:r + P, c:c + P]
            if 0 <= x < count and 0 <= y < count:
                keys.append(key)
    return bp.write_level(out, lev, keys)


def build(src, out, control):
    index = json.loads((src / "index.json").read_text())
    if max(row["level"] for row in index["levels"]) != 23:
        raise ValueError("Expected a measured L23 terrain pyramid")
    h = mosaic(read_patch(src / "L23.pages", 23, PI - 1, PJ - 1, COUNT + 2))
    base, candidate = reconstruct(h)
    fine = base if control else candidate
    out.mkdir(parents=True, exist_ok=False)
    for row in index["levels"]:
        (out / row["file"]).symlink_to((src / row["file"]).resolve())
    (out / "checkpoints.bin").symlink_to((src / "checkpoints.bin").resolve())
    index["levels"].extend([write_patch(out, 24, reduce2(fine), h), write_patch(out, 25, fine, h)])
    index["study"] = {"name": "terrain-0047", "control": control, "generated_levels": [24, 25]}
    (out / "index.json").write_text(json.dumps(index, indent=1) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path, help="new directory under STW_DATA")
    parser.add_argument("--control", action="store_true", help="same subdivision without joints")
    args = parser.parse_args()
    build(bp.STW / "derived/terrain/v4", args.out, args.control)
