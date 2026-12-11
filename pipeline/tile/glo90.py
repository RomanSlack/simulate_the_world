"""Global (or regional) Copernicus GLO-90 height pages (task data-pipeline-0005).

    python -I pipeline/run.py tile.glo90 --name glo90-global [--workers 12]
    python -I pipeline/run.py tile.glo90 --name glo90-test --box 10 13 37 40 --scale 0.0625

Sample level 17 (pipeline/README.md sample level rule: level-17 cells are 52 to 95 m across a
face, mean 70 m, against 92.6 m GLO-90 posts; level 16 would be 140 m mean). Pages are level 9.
Pyramid to the face roots (page level 0). Resumable per task (pipeline.tile.build).
"""
import argparse
import json
import re
import time

import numpy as np

from .. import RAW, catalog
from ..ingest import check_free
from . import build
from .sources import CopernicusTiles

SAMPLE_LEVEL = 17
TILE_RE = re.compile(r"Copernicus_DSM_COG_30_([NS])(\d\d)_00_([EW])(\d\d\d)_00_DEM\.tif$")


def available_tiles():
    man = RAW / "copernicus_glo90/manifest.jsonl"
    out = {}
    for line in man.read_text().splitlines():
        if not line.strip():
            continue
        name = json.loads(line)["name"]
        m = TILE_RE.match(name)
        lat = int(m.group(2)) * (1 if m.group(1) == "N" else -1)
        lon = int(m.group(4)) * (1 if m.group(3) == "E" else -1)
        out[(lat, lon)] = RAW / "copernicus_glo90/tiles" / name
    return out


def sample_pages(tiles):
    plevel = SAMPLE_LEVEL - 8
    pages = set()
    for (la, lo) in tiles:
        # tile rows span (la, la + 1]; posts at the north edge, plus a half-post margin
        pages |= build.pages_for_latlon_box(la - 0.001, la + 1.001, lo - 0.001, lo + 1.001, plevel,
                                            step=0.02)
    return pages


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--name", required=True)
    ap.add_argument("--box", type=float, nargs=4, metavar=("LAT0", "LAT1", "LON0", "LON1"))
    ap.add_argument("--scale", type=float, default=0.125)
    ap.add_argument("--workers", type=int, default=build.workers_default())
    ap.add_argument("--profile", default="open")
    args = ap.parse_args()
    check_free(min_gb=build.MIN_FREE_BYTES / 1e9)   # the 20 GB rule is for downloads; builds use their own guard
    item = catalog.load("copernicus-glo90")
    geoid = catalog.load("egm2008-2_5")
    items = catalog.gate([item, geoid], args.profile)
    tiles = available_tiles()
    if args.box:
        la0, la1, lo0, lo1 = args.box
        tiles = {k: v for k, v in tiles.items() if la0 <= k[0] < la1 and lo0 <= k[1] < lo1}
        # the source may read neighbours across the box edge; the pages are limited to the box
    src = CopernicusTiles(available_tiles(), item.datum, res_code="30")
    t0 = time.time()
    pages = sample_pages(tiles)
    print(f"{len(tiles)} tiles -> {len(pages)} level-{SAMPLE_LEVEL - 8} pages ({time.time() - t0:.0f} s)", flush=True)
    sigma = item.p["stw:vertical_sigma_m"]
    if args.scale > sigma / 4:
        raise SystemExit(f"scale {args.scale} m exceeds source sigma / 4 = {sigma / 4:.3f} m")
    b = build.Builder(args.name, src, SAMPLE_LEVEL, args.scale, items, args.profile,
                      {"source": "copernicus-glo90", "tiles": len(tiles), "box": args.box,
                       "subsamples": "2x2 bilinear", "geoid": "EGM2008 2.5' bicubic at knot cells every 4 samples, bilinear between (build._lattice_field)"},
                      workers=args.workers, chunk=16, log=lambda s: print(s, flush=True))
    levels = b.run(pages)
    tot = sum(sum(e[7] for e in lv["entries"]) for lv in levels.values())
    print(f"done: {tot / 1e9:.3f} GB in {time.time() - t0:.0f} s", flush=True)
    for pl, lv in sorted(levels.items()):
        es = lv["entries"]
        n = sum(e[9] for e in es)
        print(f"  L{pl:02d} pages {len(es):7d}  bytes {sum(e[7] for e in es) / 1e6:10.1f} MB  "
              f"bits/sample {8 * sum(e[7] for e in es) / max(n, 1):.2f}  worst q err {lv['worst_quant_err_m']:.4f}")


if __name__ == "__main__":
    np.seterr(invalid="ignore")
    main()
