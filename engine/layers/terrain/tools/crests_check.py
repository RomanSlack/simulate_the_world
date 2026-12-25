"""The generator on the coarse surface of real windows, measured like the lidar beside it.

    python crests_check.py BINARY OUT.npy WEST NORTH SEED COUNT TAG [fit|test]
"""
import os
import subprocess
import sys

import numpy as np
from scipy import ndimage

from crests_along import HALF, REACH, traces  # noqa: F401
from crests_measure import L, coarse, fields, windows


def generate(binary, h, x0, y0, tag, twist=True):
    """Coarse surface, generator, mean of each 32 m cell taken out as form-sum does."""
    c = coarse(h)
    gy, gx = np.gradient(c)
    gy = -gy
    hxx, hyy, hxy = np.gradient(gx, axis=1), -np.gradient(gy, axis=0), -np.gradient(gx, axis=0)
    g = np.hypot(gx, gy) + 1e-9
    dx, dy = -gx / g, -gy / g
    al = hxx * dx * dx + 2 * hxy * dx * dy + hyy * dy * dy
    ac = hxx * dy * dy - 2 * hxy * dx * dy + hyy * dx * dx
    tw = (hyy - hxx) * dx * dy + hxy * (dx * dx - dy * dy)
    n = h.shape[0]
    Y, X = np.mgrid[0:n, 0:n]
    k = -(al + ac) / 2 + np.hypot((al - ac) / 2, tw)
    s = np.clip((15 * k - .4) / .5, 0, 1)
    rock = s * s * (3 - 2 * s)
    # rows run south, north is up: y = -(y0 + row) - 0.5, whole cells stay whole
    rec = np.stack([x0 + X + .5, -(y0 + Y) - .5, gx, gy, al, ac, tw * twist, c, rock, 0 * c], -1).astype("<f4")
    path = f"/root/l6/form-crests/in_{tag}.bin"
    rec.tofile(path)
    r = subprocess.run([binary, "grid_from_file", "--nocapture"], env=dict(os.environ, STW_CRESTS_IN=path), capture_output=True, text=True)
    assert r.returncode == 0, r.stdout + r.stderr
    raw = np.fromfile(path + ".out", "<f4").reshape(n, n).astype(np.float64)
    m = raw.reshape(n // L, L, n // L, L).mean((1, 3))
    t = (np.arange(L) + .5) / L
    b = 30 * t * t * (1 - t) ** 2
    dh = raw - np.kron(m, np.outer(b, b))
    return c, dh, m, [ln for ln in r.stdout.splitlines() if "ns per" in ln]


if __name__ == "__main__":
    binary, tile, w0, n0, seed, count, tag = sys.argv[1:8]
    want = dict(fit=0, test=1).get(sys.argv[8] if len(sys.argv) > 8 else "", None)
    keys = "PQENTZ"
    real, made = {k: [] for k in keys}, {k: [] for k in keys}
    means, say = [], []
    for x, y, e, n, h in windows(tile, float(w0), float(n0), seed=int(seed), count=int(count)):
        split = (int(e // 1000) + int(n // 1000)) % 3 == 0
        if want is not None and split != want:
            continue
        a = traces(h, np.random.default_rng(int(x + y)))
        if not a:
            continue
        c, dh, m, say = generate(binary, h, x, y, tag)
        means.append(np.abs(m).max())
        b = traces(c + dh, np.random.default_rng(int(x + y)))
        for dst, t in ((real, a), (made, b)):
            for p, q, ea, no in t:
                for k, v in zip(keys, (p, q, ea, no, split, p.mean())):
                    dst[k].append(v)
    np.savez(f"/root/l6/form-crests/real_{tag}.npz", **real)
    np.savez(f"/root/l6/form-crests/made_{tag}.npz", **made)
    print(tag, "windows", len(means), "worst cell mean before removal", f"{max(means):.2f} m, median {np.median(means):.2f}", *say)
