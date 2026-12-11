"""Tile and Package stages: `stw.hpage/1` height pages from a source, area-weighted pyramid up
to the cube-face roots, content-addressed packs with an index and a build manifest.

Layout of a build ($STW_DATA/builds/<name>/):

    manifest.json        build id, profile, code version, sources with checksums and datum
                         records, quantization, per-level page counts and bytes, index sha256
    ATTRIBUTION          generated from the catalog
    index.bin            one 64-byte record per page (INDEX struct), sorted by
                         (layer, level, face, i, j)
    packs/L<ll>_<task>.pack   concatenated page blobs; a blob's identity is sha256(bytes)
    work/                per-task index fragments (resume state; deletable after a build)

Quantization (decision recorded in pipeline/README.md): one power-of-two step per build and
layer, and every page offset is a multiple of it, so all pages of a build share one height
lattice. That is what makes border samples equal to the neighbour's samples bit for bit (a
per-page range-derived scale cannot do that). A page whose lattice range exceeds 65,534 steps
is stored as f32 holding the same lattice values exactly.

Pyramid: every sample of a level-L page (cells of level L + 8) is the area-weighted mean of
its four child cells, read from the decoded level-(L + 1) pages, weights = ellipsoid cell
areas (pipeline.geo.cell_area); no-data children get weight 0. Interior and border samples
are computed by the same function of the canonical cell key in a fixed child order, so a
border sample and the neighbour's interior sample are the same floating-point computation.
"""
import hashlib
import json
import os
import shutil
import struct
import subprocess
import time
from collections import OrderedDict
from multiprocessing import get_context
from pathlib import Path

import numpy as np

from .. import BUILDS, REPO
from .. import geo
from . import hpage

INDEX = struct.Struct("<BBBBIIHHIQ32s4x")  # layer, level, face, dtype, i, j, pack, codec, length, offset, sha256
assert INDEX.size == 64
SUB = ((0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75))
CHILD = ((0, 0), (1, 0), (0, 1), (1, 1))
MIN_FREE_BYTES = 4e9           # a build stops below this much free space on its disk (resumable)
MAX_Q = 65534


def code_version():
    try:
        rev = subprocess.run(["git", "-C", str(REPO), "rev-parse", "HEAD"], capture_output=True,
                             text=True, check=True).stdout.strip()
        dirty = subprocess.run(["git", "-C", str(REPO), "status", "--porcelain", "pipeline"],
                               capture_output=True, text=True, check=True).stdout.strip()
        return rev + ("+dirty" if dirty else "")
    except (OSError, subprocess.CalledProcessError):
        # no .git (e.g. a tools/remote copy on the pod): the caller states the revision
        return os.environ.get("STW_CODE_VERSION", "unknown")


def page_keys(face, plevel, pi, pj):
    """Canonical (face, i, j) of all (SIDE x SIDE) samples of a page (rows = j, outer)."""
    lv = plevel + 8
    r = np.arange(hpage.SIDE, dtype=np.int64) - hpage.BORDER
    I, J = np.meshgrid(pi * hpage.N + r, pj * hpage.N + r)
    return geo.canonical_cell(face, lv, I, J)


def quantize(v, scale):
    """Float heights (NaN = no data) -> (dtype, q, offset). Lattice h = k * scale."""
    k = np.rint(v / scale)
    valid = ~np.isnan(k)
    if not valid.any():
        return None
    kmin, kmax = k[valid].min(), k[valid].max()
    if kmax - kmin <= MAX_Q:
        q = np.full(v.shape, hpage.NODATA_U16, dtype=np.uint16)
        q[valid] = (k[valid] - kmin).astype(np.uint16)
        return hpage.DT_U16, q, kmin * scale
    f = np.full(v.shape, np.nan, dtype=np.float32)
    f[valid] = (k[valid] * scale).astype(np.float32)
    return hpage.DT_F32, f, 0.0


class PageStore:
    """Reads decoded pages of one level from a build via its in-memory index (LRU cache)."""

    def __init__(self, root, entries, cache=256):
        self.root = Path(root)
        self.entries = entries  # (face, i, j) -> (pack name, offset, length)
        self.cache = OrderedDict()
        self.size = cache
        self.files = {}

    def raw(self, key):
        e = self.entries.get(key)
        if e is None:
            return None
        pack, off, ln = e
        f = self.files.get(pack)
        if f is None:
            f = open(self.root / "packs" / pack, "rb")
            self.files[pack] = f
        f.seek(off)
        return f.read(ln)

    def heights(self, key):
        if key in self.cache:
            self.cache.move_to_end(key)
            return self.cache[key]
        b = self.raw(key)
        h = None if b is None else hpage.decode_heights(b)[1]
        self.cache[key] = h
        if len(self.cache) > self.size:
            self.cache.popitem(last=False)
        return h

    def cells(self, f, i, j):
        """Decoded heights of cells (f, i, j) at this store's sample level (NaN if absent)."""
        out = np.full(np.shape(i), np.nan)
        f = np.broadcast_to(f, np.shape(i)).ravel().astype(np.int64)
        pi, pj = (i >> 8).ravel().astype(np.int64), (j >> 8).ravel().astype(np.int64)
        code = (f << 50) | (pi << 25) | pj      # 1-D key (page indices < 2^24)
        flat_i, flat_j = (i & 255).ravel() + hpage.BORDER, (j & 255).ravel() + hpage.BORDER
        of = out.reshape(-1)
        for cv in np.unique(code):
            cv = int(cv)
            h = self.heights((cv >> 50, (cv >> 25) & 0x1FFFFFF, cv & 0x1FFFFFF))
            if h is None:
                continue
            m = code == cv
            of[m] = h[flat_j[m], flat_i[m]]
        return out


def _lattice_field(fn, f, lv, i, j, step=4):
    """A smooth field fn(lat, lon) (geoid undulation) at canonical cells (f, lv, i, j):
    evaluated exactly at the knot cells whose i and j are multiples of `step` on the same face
    and bilinear in cell index between them. A pure function of the cell key, so a border
    sample and the owner page's interior sample get the same value bit for bit. Knots past the
    face's last cell use the extended face plane (cell_point_normal extrapolates). EGM2008 at
    level-17 cells: max difference from per-cell evaluation 0.2 mm at mid latitudes, 2.9 mm
    at 89.5 N (quantization step 125 mm); geoid cost per page drops about 10x."""
    f = np.broadcast_to(f, np.shape(i)).astype(np.int64)
    i, j = np.asarray(i, dtype=np.int64), np.asarray(j, dtype=np.int64)
    ki, kj = i // step, j // step
    tx, ty = (i - ki * step) / step, (j - kj * step) / step
    out = np.empty(np.shape(i))
    for face in range(6):
        m = f == face
        if not m.any():
            continue
        a, b = ki[m], kj[m]
        ia, ja = int(a.min()), int(b.min())
        gi, gj = np.meshgrid(np.arange(ia, int(a.max()) + 2), np.arange(ja, int(b.max()) + 2))
        lat, lon = geo.normal_to_latlon(*geo.cell_point_normal(face, lv, gi * step, gj * step))
        g = fn(lat, lon)          # knot values on this face's bounding box, [kj, ki]
        x, y, u, v = a - ia, b - ja, tx[m], ty[m]
        out[m] = ((g[y, x] * (1 - u) + g[y, x + 1] * u) * (1 - v)
                  + (g[y + 1, x] * (1 - u) + g[y + 1, x + 1] * u) * v)
    return out


def sample_level_values(source, f, lv, i, j):
    """Area-weighted cell means at the source's sample level: mean of the source's bilinear
    surface at 2 x 2 sub-cell points (exact for a bilinear patch), plus the vertical datum term
    at the cell centre when the source separates it. Returns (heights, source index or -1)."""
    if hasattr(source, "orthometric"):
        acc = np.zeros(np.shape(i))
        cnt = np.zeros(np.shape(i))
        for di, dj in SUB:
            lat, lon = geo.normal_to_latlon(*geo.cell_point_normal(f, lv, i, j, di, dj))
            H = source.orthometric(lat, lon)
            ok = ~np.isnan(H)
            acc += np.where(ok, H, 0.0)
            cnt += ok
        with np.errstate(invalid="ignore"):
            Hm = acc / cnt
        h = Hm + _lattice_field(source.vertical, f, lv, i, j)
        return h, np.where(np.isnan(h), -1, 0)
    acc = np.zeros(np.shape(i))
    cnt = np.zeros(np.shape(i))
    srcbits = np.zeros(np.shape(i), dtype=np.int64)
    for di, dj in SUB:
        lat, lon = geo.normal_to_latlon(*geo.cell_point_normal(f, lv, i, j, di, dj))
        h, idx = source.heights_src(lat, lon)
        ok = ~np.isnan(h)
        acc += np.where(ok, h, 0.0)
        cnt += ok
        srcbits |= np.where(idx >= 0, 1 << np.maximum(idx, 0), 0)
    with np.errstate(invalid="ignore"):
        return acc / cnt, srcbits


def parent_values(store, f, lv, i, j):
    """Area-weighted mean of the four children (level lv + 1) of canonical cells (f, lv, i, j)."""
    acc = np.zeros(np.shape(i))
    wsum = np.zeros(np.shape(i))
    for di, dj in CHILD:
        ci, cj = 2 * i + di, 2 * j + dj
        h = store.cells(f, ci, cj)
        w = geo.cell_area(f, lv + 1, ci, cj)
        ok = ~np.isnan(h)
        acc += np.where(ok, w * h, 0.0)
        wsum += np.where(ok, w, 0.0)
    with np.errstate(invalid="ignore"):
        return acc / wsum


# ---- worker side (fork start method: globals are inherited) ----------------------------
_W = {}


def _task(args):
    plevel, tid, pages = args
    cfg = _W["cfg"]
    root = Path(cfg["root"])
    done = root / "work" / f"L{plevel:02d}_{tid:06d}.json"
    if done.exists():
        return json.loads(done.read_text())
    if shutil.disk_usage(root).free < MIN_FREE_BYTES:
        # stop the build (resumable: finished tasks are kept) rather than fill /data
        raise RuntimeError(f"under {MIN_FREE_BYTES / 1e9:.0f} GB free on {root}; build stopped")
    pack = f"L{plevel:02d}_{tid:06d}.pack"
    tmp = root / "packs" / (pack + ".part")
    entries, off = [], 0
    worst_q = 0.0
    with open(tmp, "wb") as out:
        for face, pi, pj in pages:
            f, i, j = page_keys(face, plevel, pi, pj)
            lv = plevel + 8
            if plevel == cfg["sample_plevel"]:
                v, bits = sample_level_values(_W["source"], f, lv, i, j)
                mask = int(np.bitwise_or.reduce(bits[bits >= 0].ravel())) if (bits >= 0).any() else 0
            else:
                v = parent_values(_W["store"], f, lv, i, j)
                mask = cfg["all_sources_mask"]
            qd = quantize(v, cfg["scale"])
            if qd is None:
                continue
            dtype, q, offset = qd
            blob = hpage.encode((face, plevel, pi, pj), q, offset, cfg["scale"], dtype=dtype,
                                build_id=cfg["build_id"], source_mask=mask)
            # quantization check against the unquantized values, on every page
            _, dec = hpage.decode_heights(blob)
            ok = ~np.isnan(v)
            if not np.array_equal(ok, ~np.isnan(dec)):
                raise RuntimeError(f"no-data mask changed on page {(face, plevel, pi, pj)}")
            if ok.any():
                worst_q = max(worst_q, float(np.max(np.abs(dec[ok] - v[ok]))))
            out.write(blob)
            entries.append([face, pi, pj, dtype, hpage.CODEC_LORENZO_ZSTD if dtype == 1 else 1,
                            pack, off, len(blob), hashlib.sha256(blob).hexdigest(),
                            int(ok.sum()), float(np.nanmin(v)), float(np.nanmax(v))])
            off += len(blob)
    tmp.rename(root / "packs" / pack)
    res = {"entries": entries, "worst_q": worst_q}
    done.write_text(json.dumps(res))
    return res


def morton(a, b):
    a = np.asarray(a, dtype=np.uint64)
    b = np.asarray(b, dtype=np.uint64)
    out = np.zeros_like(a)
    for k in range(32):
        out |= ((a >> np.uint64(k)) & np.uint64(1)) << np.uint64(2 * k)
        out |= ((b >> np.uint64(k)) & np.uint64(1)) << np.uint64(2 * k + 1)
    return out


def order_pages(pages):
    p = np.asarray(sorted(pages), dtype=np.int64).reshape(-1, 3)
    if len(p) == 0:
        return []
    m = morton(p[:, 1], p[:, 2])
    o = np.lexsort((m, p[:, 0]))
    return [tuple(int(x) for x in r) for r in p[o]]


class Builder:
    def __init__(self, name, source, sample_level, scale, items, profile, params, workers=8,
                 chunk=32, top_level=0, log=print, fuse=None):
        self.root = BUILDS / name
        self.name, self.source = name, source
        self.sample_level, self.scale = sample_level, scale
        if scale <= 0 or 2.0 ** round(np.log2(scale)) != scale:
            raise ValueError("scale must be a power of two (shared lattice)")
        self.items, self.profile, self.params = items, profile, params
        self.workers, self.chunk, self.top_level, self.log = workers, chunk, top_level, log
        self.fuse = fuse        # Fuse stage record: bias table, un-human mask version (manifest)
        ident = {"name": name, "params": params, "scale": scale, "sample_level": sample_level,
                 "items": [it.checksum_digest() for it in items]}
        if fuse is not None:
            ident["fuse"] = fuse
        ident = json.dumps(ident, sort_keys=True)
        self.build_hash = hashlib.sha256(ident.encode()).hexdigest()
        self.build_id = int(self.build_hash[:16], 16)
        for d in ("packs", "work"):
            (self.root / d).mkdir(parents=True, exist_ok=True)

    def _run_level(self, plevel, pages, store):
        cfg = {"root": str(self.root), "sample_plevel": self.sample_level - 8, "scale": self.scale,
               "build_id": self.build_id, "all_sources_mask": (1 << len(self.items)) - 1}
        _W.clear()
        _W.update(cfg=cfg, source=self.source, store=store)
        pages = order_pages(pages)
        tasks = [(plevel, t, pages[k:k + self.chunk])
                 for t, k in enumerate(range(0, len(pages), self.chunk))]
        entries, worst = [], 0.0
        t0 = time.time()
        if self.workers <= 1:
            results = map(_task, tasks)
        else:
            pool = get_context("fork").Pool(self.workers)
            results = pool.imap_unordered(_task, tasks)
        for n, r in enumerate(results):
            entries.extend(r["entries"])
            worst = max(worst, r["worst_q"])
            if (n + 1) % max(1, len(tasks) // 20) == 0:
                self.log(f"  L{plevel:02d}: {n + 1}/{len(tasks)} tasks, {time.time() - t0:.0f} s")
        if self.workers > 1:
            pool.close()
            pool.join()
        return entries, worst, time.time() - t0

    def run(self, sample_pages):
        levels = {}
        pages = set(sample_pages)
        store = None
        t_all = time.time()
        for plevel in range(self.sample_level - 8, self.top_level - 1, -1):
            self.log(f"level {plevel}: {len(pages)} pages")
            entries, worst, dt = self._run_level(plevel, pages, store)
            levels[plevel] = {"entries": entries, "worst_quant_err_m": worst, "seconds": dt}
            store = PageStore(self.root, {(e[0], e[1], e[2]): (e[5], e[6], e[7]) for e in entries})
            pages = {(e[0], e[1] >> 1, e[2] >> 1) for e in entries}
        self.write_index_and_manifest(levels, time.time() - t_all)
        return levels

    def write_index_and_manifest(self, levels, seconds):
        recs = []
        packs = sorted({e[5] for lv in levels.values() for e in lv["entries"]})
        pid = {p: k for k, p in enumerate(packs)}
        for plevel, lv in levels.items():
            for e in lv["entries"]:
                recs.append((hpage.LAYER_HEIGHT, plevel, e[0], e[3], e[1], e[2], pid[e[5]], e[4], e[7], e[6],
                             bytes.fromhex(e[8])))
        recs.sort(key=lambda r: (r[0], r[1], r[2], r[4], r[5]))
        idx = b"".join(INDEX.pack(*r) for r in recs)
        (self.root / "index.bin").write_bytes(idx)
        (self.root / "packs.json").write_text(json.dumps(packs))
        per_level = {}
        for plevel, lv in sorted(levels.items()):
            es = lv["entries"]
            per_level[str(plevel)] = {
                "sample_level": plevel + 8, "pages": len(es), "bytes": int(sum(e[7] for e in es)),
                "valid_samples": int(sum(e[9] for e in es)),
                "f32_pages": int(sum(1 for e in es if e[3] == hpage.DT_F32)),
                "worst_quant_err_m": lv["worst_quant_err_m"], "seconds": round(lv["seconds"], 1)}
        from ..catalog import attribution
        att = attribution(self.items)
        (self.root / "ATTRIBUTION").write_text(att)
        man = {
            "format": "stw.hpage/1", "build": self.name, "build_hash": self.build_hash,
            "build_id_u64": self.build_id, "profile": self.profile, "code_version": code_version(),
            "params": self.params, "layer": "height", "sample_level": self.sample_level,
            "quantization": {"scale_m": self.scale, "lattice": "h = k * scale, offsets on the lattice",
                             "nodata_u16": hpage.NODATA_U16},
            "world_frame": "ITRF2020 @ 2020.0, heights above WGS84 along the geodetic normal",
            "sources": [it.manifest_record() for it in self.items],
            **({"fuse": self.fuse} if self.fuse is not None else {}),
            "levels": per_level,
            "total_pages": len(recs), "total_bytes": int(sum(r[8] for r in recs)),
            "index": {"file": "index.bin", "record": "<BBBBIIHHIQ32s4x layer,level,face,dtype,i,j,pack,codec,length,offset,sha256",
                      "sha256": hashlib.sha256(idx).hexdigest(), "packs": "packs.json"},
            "seconds": round(seconds, 1),
            "attribution": att,
        }
        (self.root / "manifest.json").write_text(json.dumps(man, indent=1))
        return man


def load_index(root):
    root = Path(root)
    packs = json.loads((root / "packs.json").read_text())
    b = (root / "index.bin").read_bytes()
    out = {}
    for r in INDEX.iter_unpack(b):
        layer, level, face, dtype, i, j, pack, codec, length, offset, sha = r
        out[(layer, level, face, i, j)] = (packs[pack], offset, length, sha.hex())
    return out


def level_store(root, index, level, layer=hpage.LAYER_HEIGHT, cache=256):
    ent = {(k[2], k[3], k[4]): v[:3] for k, v in index.items() if k[0] == layer and k[1] == level}
    return PageStore(root, ent, cache)


def pages_for_latlon_box(lat0, lat1, lon0, lon1, plevel, step=None):
    """Page keys at plevel touching a lat/lon box (dense point sampling, conservative)."""
    if step is None:
        edge_deg = 9220e3 / (1 << plevel) / 111e3 / 2.1   # under half the smallest page edge
        step = min(edge_deg / 4, 0.05)
    la = np.arange(lat0, lat1 + step, step).clip(lat0, lat1)
    lo = np.arange(lon0, lon1 + step, step).clip(lon0, lon1)
    LA, LO = np.meshgrid(la, lo)
    f, i, j, _, _ = geo.latlon_to_cell(LA.ravel(), LO.ravel(), plevel)
    code = np.unique((f.astype(np.int64) << 50) | (i.astype(np.int64) << 25) | j.astype(np.int64))
    return {(int(c >> 50), int((c >> 25) & 0x1FFFFFF), int(c & 0x1FFFFFF)) for c in code}


def workers_default():
    return max(1, min(12, (os.cpu_count() or 4) - 4))
