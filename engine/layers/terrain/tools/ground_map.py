"""What lies at the surface of Utah, as level-18 cells of cube face 4 (ADR 0351): the USGS State Geologic
Map Compilation (Horton et al. 2017, 1:500,000), the same map as geology's build_rock.py, but with the
unconsolidated units kept apart (alluvium, lake beds, glacial drift, sand, mud flats).

    python ground_map.py SGMC_DIR OUT.ground      SGMC_DIR: UT_geol_poly.shp/.dbf, UT_units.csv from
                                                  https://mrdata.usgs.gov/geology/state/shp/UT.zip
File: "STWGRD01", u32 level, i0, j0, w, h, runs; h + 1 u32 first run per row; runs u32 first cell << 8 | code.
Code: 0 no unit or water, else 1 + index into fields.rs KINDS. Read by fields.rs GroundMap.
"""
import csv
import struct
import sys

import numpy as np
from PIL import Image, ImageDraw

LEVEL = 18
QUARTZITE, GRANITE, LIMESTONE, SHALE, TILL, COLLUVIUM, ALLUVIUM, LAKE, PLAYA, SAND = range(1, 11)
ROCK = {
    GRANITE: "granodiorite;quartz monzonite;granitoid;diorite;granite",
    LIMESTONE: "limestone;dolostone (dolomite);carbonate",
    SHALE: "shale;mudstone;siltstone;fine-grained mixed clastic;evaporite",
    TILL: "glacial drift", COLLUVIUM: "landslide", ALLUVIUM: "alluvium", LAKE: "clay or mud",
    PLAYA: "playa;mud flat;biogenic sediment", SAND: "eolian;dune sand",
}  # all else: quartzite, sandstone, and by estimate volcanic and metamorphic rock (hard, jointed)
CODE = {n: c for c, v in ROCK.items() for n in v.split(";")}


def cells(lon, lat):
    """Level-18 cell coordinates (i, j) on face 4, as planet-shape's cube.rs."""
    la, lo = np.radians(lat), np.radians(lon)
    x, y, z = np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)
    st = lambda u: np.where(u >= 0, .5 * np.sqrt(1 + 3 * np.abs(u)), 1 - .5 * np.sqrt(1 + 3 * np.abs(u)))
    return st(z / y) * 2**LEVEL, st(-x / y) * 2**LEVEL


def main(src, out):
    kind = {}
    for r in csv.DictReader(open(f"{src}/UT_units.csv", encoding="latin1")):
        t = r["rocktype1"].strip()
        kind[r["unit_link"].strip()] = 0 if t == "water" else CODE.get(t, QUARTZITE)
    b = open(f"{src}/UT_geol_poly.dbf", "rb").read()
    # units of the map that the table lacks
    kind |= {"UTJi;4": GRANITE, "UTM3;3": LIMESTONE, "UTO;3": LIMESTONE}
    n, head, size = struct.unpack("<IHH", b[4:12])
    at, o = 1, 32
    while b[o] != 13:
        name, width = b[o:o + 11].split(b"\0")[0].decode(), b[o + 16]
        if name == "UNIT_LINK":
            f0, f1 = at, at + width
        at, o = at + width, o + 32
    links = [b[head + k * size + f0:head + k * size + f1].decode("latin1").strip() for k in range(n)]
    s = open(f"{src}/UT_geol_poly.shp", "rb").read()
    polys, o, k = [], 100, 0
    while o < len(s):
        length = struct.unpack(">I", s[o + 4:o + 8])[0] * 2
        if struct.unpack("<I", s[o + 8:o + 12])[0] in (5, 15):
            parts, points = struct.unpack("<II", s[o + 44:o + 52])
            first = list(np.frombuffer(s, "<u4", parts, o + 52)) + [points]
            xy = np.frombuffer(s, "<f8", 2 * points, o + 52 + 4 * parts).reshape(-1, 2)
            i, j = cells(xy[:, 0], xy[:, 1])
            for a, e in zip(first, first[1:]):
                area = .5 * float(np.sum(xy[a:e - 1, 0] * xy[a + 1:e, 1] - xy[a + 1:e, 0] * xy[a:e - 1, 1]))
                if area < 0:  # outer rings run clockwise; holes are filled by the units that lie in them
                    polys.append((area, i[a:e], j[a:e], links[k]))
        o, k = o + 8 + length, k + 1
    i0, j0 = (int(min(p[q].min() for p in polys)) - 1 for q in (1, 2))
    w, h = (int(max(p[q].max() for p in polys)) + 2 - c for q, c in ((1, i0), (2, j0)))
    print("polygons", len(polys), "window", i0, j0, w, h, "unknown units", sorted({p[3] for p in polys} - set(kind)))
    im = Image.new("L", (w, h))
    d = ImageDraw.Draw(im)
    for _, i, j, unit in sorted(polys, key=lambda p: p[0]):  # large first
        d.polygon(list(zip((i - i0 - .5).tolist(), (j - j0 - .5).tolist())), fill=kind.get(unit, QUARTZITE))
    g = np.asarray(im)
    turn = np.ones((h, w), bool)
    turn[:, 1:] = g[:, 1:] != g[:, :-1]
    y, x = np.nonzero(turn)
    row = np.concatenate([[0], np.cumsum(turn.sum(1))]).astype("<u4")
    with open(out, "wb") as f:
        f.write(b"STWGRD01" + struct.pack("<6I", LEVEL, i0, j0, w, h, len(x)))
        f.write(row.tobytes() + ((x.astype("<u4") << 8) | g[y, x]).astype("<u4").tobytes())
    print("runs", len(x), "share of cells by code", (np.bincount(g.ravel(), minlength=11) / g.size).round(4).tolist())


if __name__ == "__main__":
    main(*sys.argv[1:3])
