"""Blind sheets for form-creeks: python creek.py CREEKS.rs WIDTH_M E N [E N ...]   (E N near the creek)

The line is traced on the lidar: lowest path through the window from where most water enters to where it leaves."""
import os
import subprocess
import sys

import numpy as np
from scipy import ndimage
from scipy.spatial import cKDTree
from skimage.graph import route_through_array

import look


def sheet(form, width, e, n, size=300):
    name = "creeks"
    os.makedirs(f"{look.W}/build/creeks", exist_ok=True)
    d = f"{look.W}/build/creeks"
    here = os.path.dirname(form)
    open(f"{d}/site.rs", "w").write(open(f"{here}/site.rs").read())
    open(f"{d}/gen.rs", "w").write(open(form).read() + open(f"{look.HERE}/creek.rs").read())
    subprocess.run(["rustc", "--edition", "2024", "-O", "-A", "warnings", f"{d}/gen.rs", "-o", f"{d}/gen"], check=True)
    idx = look.index()
    r = next(r for r in idx if np.isfinite(look.crop(r, e, n, size / 2 + 4)).all())
    lid, dx = look.crop(r, e, n, size / 2 + 4), r[2]
    p = look.block(e, n, "quartzite")
    g = np.arange(lid.shape[0]) * dx - lid.shape[0] * dx / 2 + dx / 2
    E, N = np.meshgrid(g, -g)
    E, N = E + e - p.e, N + n - p.n
    co = p.coarse(E, N)
    # valley line: cheap where low against the surroundings and where much water comes together
    low = ndimage.gaussian_filter(lid, 1.0 / dx)
    rel = low - ndimage.percentile_filter(low[::2, ::2], 2, size=int(40 / dx / 2)).repeat(2, 0).repeat(2, 1)[:low.shape[0], :low.shape[1]]
    edge = np.concatenate([[(0, k), (len(g) - 1, k), (k, 0), (k, len(g) - 1)] for k in range(len(g))])
    area = 2**ndimage.map_coordinates(p.f[4], [c + p.k - .5 for c in p.cells(E, N, 8192.0)[::-1]], order=1)
    ez = np.array([low[a, b] + 60 * (area[a, b] < .3 * area.max()) for a, b in edge])
    top = max(edge[ez < np.quantile(low, .999) + 30], key=lambda t: low[tuple(t)])
    end = min(edge, key=lambda t: low[tuple(t)])
    path, _ = route_through_array(.02 + np.maximum(rel, 0)**1.5, top, end, geometric=True)
    path = np.array(path, float)
    line = np.stack([E[0, 0] + path[:, 1] * dx, N[0, 0] - path[:, 0] * dx], 1)
    line = ndimage.gaussian_filter1d(line, 4 / dx, axis=0, mode="nearest")
    s = np.concatenate([[0], np.cumsum(np.hypot(*np.diff(line, axis=0).T))])
    t = np.arange(0, s[-1], .5)
    line = np.stack([np.interp(t, s, line[:, k]) for k in (0, 1)], 1)
    at = lambda h: ndimage.map_coordinates(h, [(N[0, 0] - line[:, 1]) / dx, (line[:, 0] - E[0, 0]) / dx], order=1, mode="nearest")
    wz = np.minimum.accumulate(ndimage.minimum_filter1d(at(lid), 9))
    wz = ndimage.gaussian_filter1d(wz, 40, mode="nearest")
    slope = np.clip(-np.gradient(ndimage.gaussian_filter1d(wz, 60, mode="nearest"), .5), .002, .3)
    tan = np.gradient(line, axis=0); tan /= np.hypot(*tan.T)[:, None]
    fill = np.maximum(ndimage.gaussian_filter1d(at(co) - wz, 20), 0)
    step = np.where(slope > .025, 1.5, 6) * width
    step = ndimage.gaussian_filter1d(step, 60, mode="nearest")
    cyc = np.cumsum(.5 / step) + 100
    tree = cKDTree(line)
    _, k = tree.query(np.stack([E.ravel(), N.ravel()], 1))
    q = np.stack([E.ravel(), N.ravel()], 1) - line[k]
    across = q[:, 0] * tan[k, 1] - q[:, 1] * tan[k, 0]
    across = np.copysign(np.hypot(*q.T), across)
    ch = [cyc[k], step[k], across, np.full(k.size, width / 2), np.full(k.size, .063 * width), slope[k], co.ravel() - wz[k], fill[k]]
    pts = p.points(E, N).reshape(-1, 13)[:, :12]
    full = np.concatenate([pts, np.stack([c.astype(np.float32).view(np.uint32) for c in ch], 1)], 1)
    head = np.concatenate([np.array([p.face], np.uint32), p.M.astype(np.float32).ravel().view(np.uint32)])
    open(f"{look.W}/tmp/creek.in", "wb").write(head.tobytes() + full.tobytes())
    subprocess.run([f"{d}/gen", f"{look.W}/tmp/creek.in", f"{look.W}/tmp/creek.out"], check=True)
    o = np.fromfile(f"{look.W}/tmp/creek.out", np.float32).reshape(E.shape + (2,))
    look.draw(form, name, e, n, dx, lid, co, o[..., 0], o[..., 1], E, N, os.path.basename(r[0]) + f"; slope of the creek {np.median(slope):.3f}, fill {np.median(fill):.1f} m")


if __name__ == "__main__":
    v = list(map(float, sys.argv[2:]))
    for k in range(1, len(v), 2):
        sheet(sys.argv[1], v[0], v[k], v[k + 1])
