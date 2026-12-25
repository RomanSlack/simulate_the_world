"""The generator on the coarse surface of real crests, measured like the lidar beside it.

    python crests_strips.py cache OUT.npy WEST NORTH SEED SECONDS   # strips along crests, once
    python crests_strips.py run BINARY fit|test CACHE.npz ...       # generator on them, both tables' input

A strip is 128 m of crest line and 24 m to either side. The mean of each 32 m cell is taken out as
form-sum does it (64 lattice points), so only the strip and its cells are computed.
"""
import os
import subprocess
import sys
import time

import numpy as np
from scipy import ndimage

from crests_along import traces
from crests_measure import coarse, windows

D = "/root/l6/form-crests"
K = np.arange(64)
LAT = np.stack([(K + .125 / 16) / 64, ((K * 19 & 63) + .5) / 64], 1)


def fields(c, x0, y0):
    """Gradient and second derivatives as `fields.rs` of form-place makes them: 16 m means, (1 2 1) smoothed,
    Evans' quadratic over 3 x 3, bilinear between cells (in east/north, see the note to form-place)."""
    n = c.shape[0] // 16
    m = np.pad(c.reshape(n, 16, n, 16).mean((1, 3)), 2, mode="reflect", reflect_type="odd")
    m = ndimage.convolve(m, np.outer([1, 2, 1], [1, 2, 1]) / 16)
    f = lambda k: ndimage.correlate(m, np.array(k, float))[1:-1, 1:-1]
    gx, gy = f([[-1, 0, 1]] * 3) / 96, -f([[-1] * 3, [0] * 3, [1] * 3]) / 96
    hxx, hyy = f([[1, -2, 1]] * 3) / 768, f([[1] * 3, [-2] * 3, [1] * 3]) / 768
    hxy = -f([[1, 0, -1], [0, 0, 0], [-1, 0, 1]]) / 1024
    p = (np.arange(c.shape[0]) - 7.5) / 16 + 1
    g = np.meshgrid(p, p, indexing="ij")
    return np.stack([ndimage.map_coordinates(q, g, order=1) for q in (gx, gy, hxx, hyy, hxy)] + [c])


def records(F, Y, X, x0, y0):
    """10 numbers per place: x, y, gradient, curvature along, across, twist, height, rock, 0."""
    gx, gy, hxx, hyy, hxy, c = (ndimage.map_coordinates(f, [Y, X], order=1) for f in F)
    g = np.hypot(gx, gy) + 1e-9
    dx, dy = -gx / g, -gy / g
    al = hxx * dx * dx + 2 * hxy * dx * dy + hyy * dy * dy
    ac = hxx * dy * dy - 2 * hxy * dx * dy + hyy * dx * dx
    tw = (hyy - hxx) * dx * dy + hxy * (dx * dx - dy * dy)
    k = -(al + ac) / 2 + np.hypot((al - ac) / 2, tw)
    s = np.clip((14.5 * k - .4) / .5, 0, 1)
    return np.stack([x0 + X + .5, -(y0 + Y) - .5, gx, gy, al, ac, tw, c, s * s * (3 - 2 * s), 0 * c], -1).astype("<f4")


def coarse_from_means(m):
    """`crests_measure.coarse` from the cell means, as a matrix product (the spline is linear)."""
    global W1
    if W1 is None:
        W1 = np.stack([coarse(np.outer(np.repeat(e, 32), np.ones(64)))[:, 0] for e in np.eye(len(m))], 1)
    return W1 @ m @ W1.T


W1 = None
RADAR = "RADAR" in os.environ


def strip(means, Y, X, o):
    """Records of the strip, records of the lattice points of the cells it meets, and (cell, bump)."""
    x, y = o
    c = coarse_from_means(means)
    if RADAR:                                                         # a 30 m radar page: half the power left at 80 m
        c = coarse_from_means(ndimage.gaussian_filter(c, 10.6).reshape(16, 32, 16, 32).mean((1, 3)))
    F = fields(c, x, y)
    ids = np.floor((Y + .5) / 32).astype(int) * 64 + np.floor((X + .5) / 32).astype(int)
    names = np.unique(ids)
    m = np.stack([records(F, (i // 64 + LAT[:, 1]) * 32 - .5, (i % 64 + LAT[:, 0]) * 32 - .5, x, y) for i in names])
    m = np.concatenate([m, np.zeros((60 - len(m),) + m.shape[1:], "f4")])                # a strip meets under 60 cells
    u, v = (X + .5) / 32 % 1, (Y + .5) / 32 % 1
    return records(F, Y, X, x, y), m, np.stack([np.searchsorted(names, ids), 900 * (u * (1 - u) * v * (1 - v)) ** 2]).astype("f4")


if sys.argv[1] == "none":
    pass
elif sys.argv[1] == "cache":
    tile, w0, n0, seed, secs = sys.argv[2:7]
    out, t0 = {k: [] for k in "PQENTZYXMO"}, time.time()
    for x, y, e, n, h in windows(tile, float(w0), float(n0), seed=int(seed), count=9999):
        if time.time() - t0 > float(secs):
            break
        for p, q, ea, no, (Y, X, c) in traces(h, np.random.default_rng(int(x + y)), strips=True):
            for k, val in zip("PQENTZYXMO", (p, q, ea, no, (int(e // 1000) + int(n // 1000)) % 3 == 0, p.mean(), Y, X,
                                              h.reshape(16, 32, 16, 32).mean((1, 3)), (x, y))):
                out[k].append(val)
    np.savez(f"{D}/strip_{seed}.npz", **out)
    print(seed, "strips", len(out["P"]))
else:
    binary, split = sys.argv[2], sys.argv[3] == "test"
    z = [np.load(p) for p in sys.argv[4:]]
    pick = [a["T"] == split for a in z]
    a = {k: np.concatenate([q[k][m] for q, m in zip(z, pick)]) for k in "PQENTZYXMO"}
    order = np.random.default_rng(3).permutation(len(a["P"]))[:40]                    # 40 crests are enough
    a = {k: v[order] for k, v in a.items()}
    recs = f"{D}/recs40{'r' * RADAR}_{sys.argv[3]}.npz"                                              # once: takes a second a strip
    if not os.path.exists(recs):
        from multiprocessing import Pool
        with Pool(2) as pool:
            made = pool.starmap(strip, list(zip(a["M"], a["Y"], a["X"], a["O"])))
        np.savez(recs, **{k: np.stack([v[i] for v in made]) for i, k in enumerate("RMC")})
    a.update(np.load(recs))
    n = len(a["P"])
    path = f"{D}/strips_in_{sys.argv[3]}.bin"
    np.concatenate([a["R"].reshape(-1, 10), a["M"].reshape(-1, 10)]).tofile(path)
    r = subprocess.run([binary, "grid_from_file", "--nocapture"], env=dict(os.environ, STW_CRESTS_IN=path), capture_output=True, text=True)
    assert r.returncode == 0, r.stdout + r.stderr
    o = np.fromfile(path + ".out", "<f4")
    raw, mean = o[:a["Q"].size].reshape(a["Q"].shape), o[a["Q"].size:].reshape(n, 60, 64).mean(2)
    idx = a["C"][:, 0].astype(int)
    dh = raw - np.take_along_axis(mean, idx.reshape(n, -1), 1).reshape(idx.shape) * a["C"][:, 1]
    keep = {k: a[k] for k in "ENTZ"}
    if RADAR:
        a["Q"] = a["R"][..., 7]
    np.savez(f"{D}/real_{sys.argv[3]}.npz", P=a["P"], Q=a["Q"], **keep)
    np.savez(f"{D}/made_{sys.argv[3]}.npz", P=a["Q"] + dh, Q=a["Q"], **keep)
    print("strips", n, "cell means taken out: median", np.median(np.abs(mean[mean != 0])).round(2), "p95", np.quantile(np.abs(mean[mean != 0]), .95).round(2),
          "m,", *[ln for ln in r.stdout.splitlines() if "ns per" in ln])
