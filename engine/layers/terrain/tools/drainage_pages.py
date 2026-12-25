"""Do channels keep falling on baked height pages? As drainage.py counts it, on the L23 pages of a square region.

    python drainage_pages.py PAGES_WITHOUT PAGES_CIRQUES PAGES_WITH [..]     numbers with and without the cells cirques touch

Split by the slope of the level-18 cell a place lies in. A window is 16 x 16 such cells (about 540 m). The coarse surface is the spline through the level-18 means of
the pages without forms. A level-23 cell is taken as 1.06 m for the slope; depths do not depend on it.
"""
import pathlib
import struct
import sys

import numpy as np
from scipy import ndimage

from drainage import CELL, N, PAD, Coarse, blocks, flood, stations

DX = 1.06


def read(path):
    """All level-23 pages of a square region as one grid, rows along j."""
    entry = np.dtype([("key", "<u4", 3), ("v", "<f4", 4)])
    with open(pathlib.Path(path) / "L23.pages", "rb") as f:
        magic, _, n, side = struct.unpack("<8sIII", f.read(20))
        assert magic == b"STWTPG01"
        ix = np.frombuffer(f.read(n * entry.itemsize), entry)
        q = np.frombuffer(f.read(), "<u2").reshape(n, side, side)[:, 2:-2, 2:-2]
    x, y = (ix["key"][:, k].astype(int) - int(ix["key"][:, k].min()) for k in (1, 2))
    out = np.full(((y.max() + 1), (x.max() + 1), 64, 64), np.nan)
    out[y, x] = ix["v"][:, 0, None, None].astype(float) + ix["v"][:, 1, None, None].astype(float) * q
    return out.transpose(0, 2, 1, 3).reshape((y.max() + 1) * 64, (x.max() + 1) * 64)


def places(co, h, skip):
    """Read at 2 cells. Channel places as (slope of the ground there, dammed, in a skipped level-18 cell), pits as (slope, depth, skipped)."""
    z = blocks(h, 2)
    f, to, _ = flood(z)
    rise, _ = stations(z, f, to, co.cy, co.cx, co.dy, co.dx, co.near, 2)
    y, x = co.cy.astype(int), co.cx.astype(int)
    slope = np.degrees(np.arctan(blocks(co.slope, CELL) / DX))
    at = lambda a, b: (slope[a, b], skip[a, b])
    s, k = at(y // CELL, x // CELL)
    ok = np.isfinite(rise)
    d = f - z
    lab, n = ndimage.label(d > .1, np.ones((3, 3)))
    p = np.array(ndimage.maximum_position(d, lab, range(1, n + 1)), int).reshape(-1, 2) // (CELL // 2)
    ps, pk = at(p[:, 0], p[:, 1])
    deep = np.array(ndimage.maximum(d, lab, range(1, n + 1))).reshape(-1)
    return np.c_[s, rise > .1, k][ok], np.c_[ps, deep, pk], np.c_[slope.ravel(), skip.ravel()]


if __name__ == "__main__":
    without, cirques, *others = sys.argv[1:]
    base = read(without)
    raised = np.abs(read(cirques) - base).reshape(base.shape[0] // CELL, CELL, -1, CELL).max((1, 3))
    P, ha, ground = PAD * CELL, (CELL * DX) ** 2 / 1e4, {}
    print(f"{base.shape}, {base.min():.0f} to {base.max():.0f} m. Cirques move {np.mean(raised > .05):.0%} of the level-18 cells by over 0.05 m, "
          f"{np.mean(raised > 3):.1%} by over 3 m, most {raised.max():.1f} m", flush=True)
    for name in ["coarse surface", without, *others]:
        h, got = None if name == "coarse surface" else read(name), []
        for y in range(P, base.shape[0] - N - P + 1, N):
            for x in range(P, base.shape[1] - N - P + 1, N):
                if (y, x) not in ground:  # the coarse surface of the pages without forms, the same for all
                    ground[y, x] = Coarse(blocks(base[y - P:y + N + P, x - P:x + N + P], CELL))
                co, skip = ground[y, x], raised[y // CELL:(y + N) // CELL, x // CELL:(x + N) // CELL] > 3
                got.append(places(co, co.h if h is None else h[y:y + N, x:x + N], skip))
        c, p, a = (np.concatenate(v) for v in zip(*got))
        for lo, hi in ((0, 30), (30, 40), (40, 90)):
            line = []
            for left_out in (False, True):
                g, q, r = (v[(v[:, 0] >= lo) & (v[:, 0] < hi) & ~(left_out & (v[:, -1] > 0))] for v in (c, p, a))
                line.append(f"{len(g)} places, dammed {g[:, 1].mean() if len(g) else 0:.1%}, {len(q) / (len(r) * ha):.2f} pits/ha on {len(r) * ha:.0f} ha, deepest {q[:, 1].max() if len(q) else 0:.1f} m")
            print(f"{pathlib.Path(name).name:>16} {lo}-{hi} | {line[0]} | without cells cirques move over 3 m: {line[1]}", flush=True)
