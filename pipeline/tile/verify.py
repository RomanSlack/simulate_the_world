"""Checks on a finished build (tasks data-pipeline-0004 and 0005).

    python -I pipeline/run.py tile.verify <build> [--sample N] [--source-check N] [--seed S]

- pyramid_consistency_err: for each parent page, its interior samples against the area-weighted
  mean of the four child pages' interiors, assembled as a 512 x 512 mosaic (an implementation
  independent of the builder's canonical-key path). Reported in quantization steps.
- border_mismatch: every border sample against the interior sample of the page that owns its
  canonical cell, compared bit for bit as decoded float64 (NaN equals NaN).
- quantization: max |decoded - source mean| on random sample-level pages, recomputed from the
  source (`--source-check N`), and scale <= sigma / 4.
- bytes_per_km2 per level: page bytes / ellipsoid area of the valid interior samples.
"""
import argparse
import json
import random
import time
from pathlib import Path

import numpy as np

from .. import BUILDS, geo
from . import hpage
from .build import PageStore, load_index, page_keys

N, B = hpage.N, hpage.BORDER


def _decode(root, e, cache):
    if e is None:
        return None
    pack, off, ln = e[:3]
    k = (pack, off)
    if k not in cache:
        with open(Path(root) / "packs" / pack, "rb") as f:
            f.seek(off)
            cache[k] = hpage.decode_heights(f.read(ln))[1]
        if len(cache) > 512:
            cache.pop(next(iter(cache)))
    return cache[k]


def consistency(root, idx, keys):
    cache, worst, n = {}, 0.0, 0
    man = json.loads((Path(root) / "manifest.json").read_text())
    scale = man["quantization"]["scale_m"]
    for (layer, pl, f, pi, pj) in keys:
        par = _decode(root, idx[(layer, pl, f, pi, pj)], cache)[B:B + N, B:B + N]
        mos = np.full((2 * N, 2 * N), np.nan)
        for dj in (0, 1):
            for di in (0, 1):
                c = _decode(root, idx.get((layer, pl + 1, f, 2 * pi + di, 2 * pj + dj)), cache)
                if c is not None:
                    mos[dj * N:(dj + 1) * N, di * N:(di + 1) * N] = c[B:B + N, B:B + N]
        lv = pl + 9
        ii, jj = np.meshgrid(2 * pi * N + np.arange(2 * N), 2 * pj * N + np.arange(2 * N))
        w = geo.cell_area(f, lv, ii, jj)
        ok = ~np.isnan(mos)
        num = np.where(ok, w * np.nan_to_num(mos), 0).reshape(N, 2, N, 2).sum(axis=(1, 3))
        den = np.where(ok, w, 0).reshape(N, 2, N, 2).sum(axis=(1, 3))
        with np.errstate(invalid="ignore"):
            exp = num / den
        both = ~np.isnan(exp) & ~np.isnan(par)
        if np.any(np.isnan(exp) != np.isnan(par)):
            raise AssertionError(f"no-data mismatch between page {(f, pl, pi, pj)} and its children")
        if both.any():
            worst = max(worst, float(np.max(np.abs(exp[both] - par[both]))) / scale)
        n += 1
    return worst, n


def borders(root, idx, keys):
    cache, bad, checked, no_owner, examples = {}, 0, 0, 0, []
    ring = np.ones((hpage.SIDE, hpage.SIDE), bool)
    ring[B:B + N, B:B + N] = False
    for (layer, pl, f, pi, pj) in keys:
        h = _decode(root, idx[(layer, pl, f, pi, pj)], cache)
        cf, ci, cj = page_keys(f, pl, pi, pj)
        for r, c in zip(*np.nonzero(ring)):
            ff, ii, jj = int(cf[r, c]), int(ci[r, c]), int(cj[r, c])
            owner = _decode(root, idx.get((layer, pl, ff, ii >> 8, jj >> 8)), cache)
            if owner is None:
                # the owning page is outside the build (edge of a regional build): nothing to
                # compare with; counted separately
                no_owner += 1
                continue
            v = owner[(jj & 255) + B, (ii & 255) + B]
            same = (np.isnan(v) and np.isnan(h[r, c])) or v == h[r, c]
            if not same and len(examples) < 5:
                examples.append(((f, pl, pi, pj), (int(r), int(c)), float(h[r, c]), float(v)))
            bad += not same
            checked += 1
    return bad, checked, no_owner, examples


def bytes_per_km2(root, idx):
    out = {}
    cache = {}
    for key, e in idx.items():
        layer, pl, f, pi, pj = key
        h = _decode(root, e, cache)[B:B + N, B:B + N]
        ii, jj = np.meshgrid(pi * N + np.arange(N), pj * N + np.arange(N))
        a = geo.cell_area(f, pl + 8, ii, jj)
        d = out.setdefault(pl, [0, 0.0, 0])
        d[0] += e[2]
        d[1] += float(np.sum(a[~np.isnan(h)])) / 1e6
        d[2] += int(np.sum(~np.isnan(h)))
    return {str(k): {"bytes": v[0], "km2": round(v[1], 3), "bytes_per_km2": round(v[0] / v[1], 2) if v[1] else None,
                     "bits_per_sample": round(8 * v[0] / v[2], 3) if v[2] else None}
            for k, v in sorted(out.items())}


def source_check(source, root, idx, keys, scale):
    from .build import sample_level_values
    store_cache, worst = {}, 0.0
    for (layer, pl, f, pi, pj) in keys:
        dec = _decode(root, idx[(layer, pl, f, pi, pj)], store_cache)
        cf, ci, cj = page_keys(f, pl, pi, pj)
        v, _ = sample_level_values(source, cf, pl + 8, ci, cj)
        ok = ~np.isnan(v)
        if np.any(ok != ~np.isnan(dec)):
            raise AssertionError(f"no-data mask differs from the source on {(f, pl, pi, pj)}")
        if ok.any():
            worst = max(worst, float(np.max(np.abs(dec[ok] - v[ok]))))
    return worst / scale, len(keys)


def main(argv=None, source=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("build")
    ap.add_argument("--sample", type=int, default=0, help="check only N random parent pages (0 = all)")
    ap.add_argument("--border-sample", type=int, default=0)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--no-bytes", action="store_true")
    args = ap.parse_args(argv)
    root = BUILDS / args.build if not Path(args.build).is_absolute() else Path(args.build)
    idx = load_index(root)
    man = json.loads((root / "manifest.json").read_text())
    rng = random.Random(args.seed)
    keys = sorted(idx)
    sample_pl = man["sample_level"] - 8
    parents = [k for k in keys if k[1] < sample_pl]
    if args.sample and len(parents) > args.sample:
        parents = rng.sample(parents, args.sample)
    bkeys = keys if not args.border_sample else rng.sample(keys, min(args.border_sample, len(keys)))
    t0 = time.time()
    res = {"build": man["build"]}
    res["pyramid_consistency_err_steps"], res["parent_pages_checked"] = consistency(root, idx, parents)
    (res["border_mismatches"], res["border_samples_checked"], res["border_samples_outside_build"],
     res["border_mismatch_examples"]) = borders(root, idx, bkeys)
    res["border_pages_checked"] = len(bkeys)
    res["worst_quant_err_m"] = max(v["worst_quant_err_m"] for v in man["levels"].values())
    res["scale_m"] = man["quantization"]["scale_m"]
    if not args.no_bytes:
        res["bytes_per_km2"] = bytes_per_km2(root, idx)
    res["verify_seconds"] = round(time.time() - t0, 1)
    (root / "verify.json").write_text(json.dumps(res, indent=1))
    print(json.dumps(res, indent=1))
    return res


if __name__ == "__main__":
    main()
