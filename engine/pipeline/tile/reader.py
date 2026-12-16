"""Python API for bench and tools (pipeline/README.md, Outputs): read_page and height_at.

height_at is bilinear on cell means: a reference for tests only, not the engine's interpolant.
"""
from functools import lru_cache
from pathlib import Path

import numpy as np

from .. import BUILDS, geo
from . import hpage
from .build import load_index

LAYERS = {"height": hpage.LAYER_HEIGHT, "roughness": hpage.LAYER_ROUGHNESS,
          "provenance": hpage.LAYER_PROVENANCE}


@lru_cache(maxsize=8)
def _index(root):
    return load_index(root)


def _root(build):
    p = Path(build)
    return p if p.is_absolute() else BUILDS / build


def read_raw(build, layer, key):
    root = _root(build)
    lid = LAYERS.get(layer, layer)
    e = _index(str(root)).get((lid, key[1], key[0], key[2], key[3]))
    if e is None:
        return None
    pack, off, ln, _ = e
    with open(root / "packs" / pack, "rb") as f:
        f.seek(off)
        return f.read(ln)


def read_page(build, layer, key):
    """key = (face, level, i, j) page key. Returns the (260, 260) float64 heights (NaN = no
    data) for the height layer, raw samples otherwise; None if the page does not exist."""
    b = read_raw(build, layer, key)
    if b is None:
        return None
    if LAYERS.get(layer, layer) == hpage.LAYER_HEIGHT:
        return hpage.decode_heights(b)[1]
    return hpage.decode(b)[1]


def height_at(build, lat, lon, level):
    """Bilinear interpolation of the level-`level` cell means (level = sample level, i.e. page
    level + 8) at (lat, lon) degrees, within the containing page using its border samples."""
    face, i, j, fi, fj = geo.latlon_to_cell(np.atleast_1d(lat), np.atleast_1d(lon), level)
    out = []
    for f, ii, jj, a, b in zip(face, i, j, fi, fj):
        # sample centres are at +0.5; pick the 2x2 block around the point
        x, y = ii + a - 0.5, jj + b - 0.5
        x0, y0 = int(np.floor(x)), int(np.floor(y))
        tx, ty = x - x0, y - y0
        pk = (int(f), level - 8, int(ii) >> 8, int(jj) >> 8)
        h = read_page(build, "height", pk)
        if h is None:
            out.append(np.nan)
            continue
        c = x0 - (pk[2] << 8) + hpage.BORDER
        r = y0 - (pk[3] << 8) + hpage.BORDER
        v = ((h[r, c] * (1 - tx) + h[r, c + 1] * tx) * (1 - ty)
             + (h[r + 1, c] * (1 - tx) + h[r + 1, c + 1] * tx) * ty)
        out.append(v)
    out = np.array(out)
    return out[0] if np.ndim(lat) == 0 else out
