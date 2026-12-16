"""terrain-0004: page borders that make the surface continuous across cube-face edges and
data-coverage edges. Turns build_pages.py's output (v1) into v2, which stw-terrain reads.

build_pages.py fills a page's 2-cell border from the neighbouring pages of the same face
and replicates the edge sample where the neighbour page is on another face or missing.
Catmull-Rom then reads different samples on the two sides of such an edge (each side
extrapolates its own last sample), so the two surfaces meet with a step of up to slope x
one cell: 27 m median, 892 m max along the face 4 / face 2 edge at level 11 (4.9 km cells),
the face-edge cracks of terrain-face-edge.

This pass rewrites two kinds of border cell:
- On another face: that face's sample, mirrored by index. The cell k cells beyond the edge
  is the neighbour's cell k - 1 cells inside it, in the same row along the edge
  (`cross_face_cells`; the first row from pipeline.geo.canonical_cell, cells line up 1:1
  across an edge). Mirroring by index, not by position (lines of constant face parameter
  bend by up to 30 degrees across an edge, ADR 0009, so the second row would land one
  column off), makes the two faces' stencils at the edge the same four samples with
  mirrored weights: equal heights on the edge. Cells beyond two edges (cube corners) take
  the cell containing the extrapolated direction.
- Whose page is missing (same face or not): the Catmull-Rom surface of the deepest
  coarser level there, so a finer page meets the coarser surface its neighbour draws
  instead of a replicated sample.
A page keeps its offset and scale when the new values fit its quantisation range
(interior samples untouched); otherwise it is requantised as in build_pages.write_level.
Levels run coarse to fine, so a level's fallback reads already processed coarser pages.
Level files with nothing to change, index.json and checkpoints.bin are copied (real files, never
symlinks: the output must survive deleting SRC_DIR; terrain-0018 lost v4's index that way).

Usage: python3 -I reborder_pages.py SRC_DIR OUT_DIR [--levels 6-23] [--dry-run]
       e.g. $STW_DATA/derived/terrain/v1 -> $STW_DATA/derived/terrain/v2
"""
import argparse
import shutil
import struct
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
from pipeline.geo import canonical_cell  # noqa: E402

PAGE, BORDER = 64, 2
SIDE = PAGE + 2 * BORDER
DIR = struct.Struct("<IIIffff")


def load(path):
    b = path.read_bytes()
    assert b[:8] == b"STWTPG01", path
    level, count, side = struct.unpack_from("<III", b, 8)
    assert side == SIDE
    o = 20
    dirs = [DIR.unpack_from(b, o + k * DIR.size) for k in range(count)]
    o += count * DIR.size
    q = np.frombuffer(b, dtype="<u2", count=count * SIDE * SIDE, offset=o).reshape(count, SIDE, SIDE).copy()
    return level, dirs, q


def save(path, level, dirs, q):
    tmp = path.with_suffix(".tmp")
    if path.is_symlink():
        path.unlink()
    with open(tmp, "wb") as fh:
        fh.write(b"STWTPG01" + struct.pack("<III", level, len(dirs), SIDE))
        for d in dirs:
            fh.write(DIR.pack(*d))
        fh.write(q.astype("<u2").tobytes())
    tmp.replace(path)


def cross_face_cells(face, level, I, J):
    """(face, i, j) of the cell that holds the sample for out-of-face cell indices I, J
    (arrays; I or J in [-2, n + 1]): mirrored by index across one edge, the extrapolated
    direction across two."""
    n = 1 << level
    I, J = np.asarray(I, np.int64), np.asarray(J, np.int64)
    oi, oj = (I < 0) | (I >= n), (J < 0) | (J >= n)
    one = oi ^ oj
    k = np.where(oi, np.where(I < 0, -I, I - n + 1), np.where(J < 0, -J, J - n + 1))
    I1 = np.where(oi & one, np.where(I < 0, -1, n), I)
    J1 = np.where(oj & one, np.where(J < 0, -1, n), J)
    f2, i2, j2 = canonical_cell(np.broadcast_to(face, I.shape), level, I1, J1)
    step = np.where(one, k - 1, 0)
    # step inwards on the neighbour face, perpendicular to the shared edge
    ei = (i2 == 0) | (i2 == n - 1)
    i2 = np.where(ei, np.where(i2 == 0, i2 + step, i2 - step), i2)
    j2 = np.where(~ei, np.where(j2 == 0, j2 + step, j2 - step), j2)
    return f2, i2, j2


def cr_weights(t):
    t2, t3 = t * t, t * t * t
    return np.array([(-t + 2 * t2 - t3) / 2, (2 - 5 * t2 + 3 * t3) / 2, (t + 4 * t2 - 3 * t3) / 2, (-t2 + t3) / 2])


class Store:
    """All levels of a page directory: u16 samples, directory, key index; samples of a
    page dequantised on demand."""

    def __init__(self):
        self.levels = {}

    def add(self, level, dirs, q):
        self.levels[level] = (dirs, q, {(d[0], d[1], d[2]): k for k, d in enumerate(dirs)})

    def page(self, level, key):
        lv = self.levels.get(level)
        k = None if lv is None else lv[2].get(key)
        if k is None:
            return None
        d = lv[0][k]
        return d[3] + d[4] * lv[1][k].astype(np.float64)

    def coarse(self, level, f, i, j):
        """Catmull-Rom surface of the deepest coarser level with a page at the centre of
        level-`level` cell (f, i, j)."""
        for lq in range(level - 1, 5, -1):
            sc = float(1 << (level - lq))
            x, y = (i + 0.5) / sc - 0.5, (j + 0.5) / sc - 0.5
            cx, cy = int(np.floor(x)), int(np.floor(y))
            nq = 1 << lq
            pi, pj = min(max(cx, 0), nq - 1) >> 6, min(max(cy, 0), nq - 1) >> 6
            h = self.page(lq, (f, pi, pj))
            if h is None:
                continue
            lx, ly = cx - pi * PAGE + BORDER, cy - pj * PAGE + BORDER
            win = h[ly - 1:ly + 3, lx - 1:lx + 3]
            return float(cr_weights(y - cy) @ win @ cr_weights(x - cx))
        raise ValueError(f"no coarser page for level {level} cell {(f, i, j)}")


FEATHER = 4  # interior cells blended toward the coarser surface next to a missing page


def reborder(level, dirs, q, store):
    """One level, in two passes. (1) Next to a missing neighbour page (same face or not),
    the interior blends into the coarser levels' Catmull-Rom surface over FEATHER cells
    (the two nearest rows equal it). (2) Borders: from the neighbour page's interior,
    mirrored by index across a face edge; the coarser surface where the page is missing.
    Then a finer page meets the coarser surface its neighbour draws, up to the
    Catmull-Rom upsampling error. `store` holds the coarser levels, already processed."""
    n = 1 << level
    index = {(d[0], d[1], d[2]): k for k, d in enumerate(dirs)}
    last = n // PAGE - 1
    nbs = [(di, dj) for dj in (-1, 0, 1) for di in (-1, 0, 1) if di or dj]
    a = np.arange(SIDE) - BORDER
    inner = np.zeros((SIDE, SIDE), bool)
    inner[BORDER:BORDER + PAGE, BORDER:BORDER + PAGE] = True
    stats = dict(pages=0, requantised=0, feathered_pages=0, cross_cells=0, coarse_cells=0, max_change_m=0.0)
    new = {}  # page index -> 68 x 68 float samples, modified

    def samples(k):
        if k in new:
            return new[k]
        d = dirs[k]
        return d[3] + d[4] * q[k].astype(np.float64)

    def source(f, I, J):
        """(face, i, j) holding the sample of level cell (f, I, J), I or J possibly off the face."""
        if 0 <= I < n and 0 <= J < n:
            return f, I, J
        f2, i2, j2 = cross_face_cells(f, level, np.array([I]), np.array([J]))
        return int(f2[0]), int(i2[0]), int(j2[0])

    def missing_dirs(d):
        f, pi, pj = d[0], d[1], d[2]
        if 0 < pi < last and 0 < pj < last and all((f, pi + di, pj + dj) in index for di, dj in nbs):
            return []
        m = []
        for di, dj in nbs:
            I = pi * PAGE + (-1 if di < 0 else PAGE if di > 0 else PAGE // 2)
            J = pj * PAGE + (-1 if dj < 0 else PAGE if dj > 0 else PAGE // 2)
            ff, ii, jj = source(f, I, J)
            if (ff, ii >> 6, jj >> 6) not in index:
                m.append((di, dj))
        return m

    # pass 1: feather interiors next to missing pages
    rr, cc = np.mgrid[0:PAGE, 0:PAGE]
    touched = set()
    for k, d in enumerate(dirs):
        f, pi, pj = d[0], d[1], d[2]
        if min(pi, pj) == 0 or max(pi, pj) == last:
            touched.add(k)
        miss = missing_dirs(d)
        if not miss:
            continue
        dmin = np.full((PAGE, PAGE), 1 << 30)
        for di, dj in miss:
            dist_i = cc if di < 0 else PAGE - 1 - cc
            dist_j = rr if dj < 0 else PAGE - 1 - rr
            dd = dist_i if dj == 0 else dist_j if di == 0 else np.maximum(dist_i, dist_j)
            dmin = np.minimum(dmin, dd)
        w = np.clip((dmin - 1) / (FEATHER - 1), 0.0, 1.0)
        full = samples(k).copy()
        for r, c in zip(*np.nonzero(w < 1.0)):
            cv = store.coarse(level, f, pi * PAGE + int(c), pj * PAGE + int(r))
            full[BORDER + r, BORDER + c] = w[r, c] * full[BORDER + r, BORDER + c] + (1.0 - w[r, c]) * cv
        new[k] = full
        stats["feathered_pages"] += 1
        touched.add(k)
        for di, dj in nbs:
            kk = index.get((f, pi + di, pj + dj))
            if kk is not None:
                touched.add(kk)
    # pass 2: borders of every page next to a changed page, a missing page or a face edge
    for k in sorted(touched):
        f, pi, pj, lo, scale, mn, mx = dirs[k]
        full = samples(k).copy()
        before = full.copy()
        for r, c in zip(*np.nonzero(~inner)):
            I, J = pi * PAGE + int(a[c]), pj * PAGE + int(a[r])
            ff, ii, jj = source(f, I, J)
            kk = index.get((ff, ii >> 6, jj >> 6))
            if kk is not None:
                full[r, c] = samples(kk)[BORDER + (jj & 63), BORDER + (ii & 63)]
                stats["cross_cells"] += int(ff != f)
            else:
                full[r, c] = store.coarse(level, ff, ii, jj)
                stats["coarse_cells"] += 1
        if k not in new and np.array_equal(full, before):
            continue
        stats["max_change_m"] = max(stats["max_change_m"], float(np.abs(full - before).max()))
        new[k] = full
    for k, full in new.items():
        f, pi, pj, lo, scale, mn, mx = dirs[k]
        stats["pages"] += 1
        body = full[inner]
        mn, mx = float(body.min()), float(body.max())
        if full.min() >= lo and full.max() <= lo + scale * 65534.0:
            q[k] = np.clip(np.rint((full - lo) / scale), 0, 65534).astype(np.uint16)
            dirs[k] = (f, pi, pj, lo, scale, mn, mx)
        else:
            lo2, hi2 = float(full.min()), float(full.max())
            s2 = max(hi2 - lo2, 1e-3) / 65534.0
            q[k] = np.clip(np.rint((full - lo2) / s2), 0, 65534).astype(np.uint16)
            dirs[k] = (f, pi, pj, lo2, s2, mn, mx)
            stats["requantised"] += 1
    return stats


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("src")
    ap.add_argument("out")
    ap.add_argument("--levels", default="6-23")
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()
    src, out = Path(args.src).resolve(), Path(args.out)
    lo, hi = (int(x) for x in args.levels.split("-"))
    redo = {f"L{level:02d}.pages" for level in range(lo, hi + 1)}
    if not args.dry_run:
        out.mkdir(parents=True, exist_ok=True)
        for f in sorted(src.iterdir()):
            if f.name not in redo and not (out / f.name).exists():
                shutil.copy2(f, out / f.name)
    store = Store()
    for name in sorted(redo):
        if not (src / name).exists():
            continue
        lv, dirs, q = load(src / name)
        st = reborder(lv, dirs, q, store)
        store.add(lv, dirs, q)
        print(f"level {lv}: {st}", flush=True)
        if args.dry_run:
            continue
        if st["pages"]:
            save(out / name, lv, dirs, q)
        elif not (out / name).exists():
            shutil.copy2(src / name, out / name)


if __name__ == "__main__":
    main()
