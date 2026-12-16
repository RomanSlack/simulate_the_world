"""Gallery figures for the data-pipeline chain (read from the packaged pages only).

    python -I pipeline/run.py tile.figures <out_dir> [global|coverage|wasatch ...]

Every pixel is the nearest cell mean at the stated pyramid level, read through
build.level_store, so the images show exactly what terrain would read.
"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

from .. import BUILDS, RAW, geo
from . import build

TWIN_PEAKS = (40.5958, -111.7311)


def sample(root, idx, plevel, lat, lon):
    """Bilinear between the four nearest cell means (canonical keys across face edges), so a
    hillshade at more pixels than cells shows the surface, not the cell staircase."""
    st = build.level_store(root, idx, plevel)
    lv = plevel + 8
    f, i, j, fi, fj = geo.latlon_to_cell(lat.ravel(), lon.ravel(), lv)
    x, y = i + fi - 0.5, j + fj - 0.5
    x0, y0 = np.floor(x).astype(np.int64), np.floor(y).astype(np.int64)
    tx, ty = x - x0, y - y0
    acc = np.zeros(x.shape)
    for dx, dy, w in ((0, 0, (1 - tx) * (1 - ty)), (1, 0, tx * (1 - ty)), (0, 1, (1 - tx) * ty), (1, 1, tx * ty)):
        cf, ci, cj = geo.canonical_cell(f, lv, x0 + dx, y0 + dy)
        acc += w * st.cells(cf, ci, cj)
    return acc.reshape(lat.shape)


def hillshade(h, dx, dy, az=315.0, alt=40.0, z=1.0):
    gy, gx = np.gradient(np.nan_to_num(h, nan=np.nanmin(h) if np.isfinite(h).any() else 0.0))
    gx, gy = z * gx / dx, -z * gy / dy          # rows run north to south
    a, e = np.radians(az), np.radians(alt)
    slope = np.arctan(np.hypot(gx, gy))
    aspect = np.arctan2(-gx, gy)
    s = np.sin(e) * np.cos(slope) + np.cos(e) * np.sin(slope) * np.cos(a - aspect)
    return np.clip(s, 0, 1)


def tint(h, lo, hi):
    """Hypsometric colours (low green, mid tan, high grey-white), generated, no colormap file."""
    t = np.clip((h - lo) / (hi - lo), 0, 1)[..., None]
    stops = np.array([[0.00, 70, 120, 70], [0.25, 150, 160, 95], [0.55, 175, 140, 100],
                      [0.80, 160, 150, 145], [1.00, 245, 245, 245]])
    out = np.zeros(h.shape + (3,))
    for k in range(3):
        out[..., k] = np.interp(t[..., 0], stops[:, 0], stops[:, k + 1])
    return out


def render(h, dx, dy, lo, hi, z=1.0, nodata=(40, 48, 60)):
    rgb = tint(h, lo, hi) * (0.35 + 0.75 * hillshade(h, dx, dy, z=z))[..., None]
    rgb[np.isnan(h)] = nodata
    return Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8))


def save_small(img, path, limit=1_000_000):
    for colors in (256, 192, 128, 96, 64):
        q = img.convert("RGB").quantize(colors=colors, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE)
        q.save(path, optimize=True)
        if Path(path).stat().st_size < limit:
            return Path(path).stat().st_size
    raise RuntimeError(f"{path} over {limit} bytes")


def label(img, text, xy=(6, 4)):
    d = ImageDraw.Draw(img)
    for dxy in ((1, 1), (-1, -1), (1, -1), (-1, 1)):
        d.text((xy[0] + dxy[0], xy[1] + dxy[1]), text, fill=(0, 0, 0))
    d.text(xy, text, fill=(255, 255, 255))
    return img


def fig_global(out, name="glo90-global", w=2000, plevel=3):
    root = BUILDS / name
    idx = build.load_index(root)
    h_ = w // 2
    lat = 90 - (np.arange(h_) + 0.5) * 180 / h_
    lon = -180 + (np.arange(w) + 0.5) * 360 / w
    LO, LA = np.meshgrid(lon, lat)
    h = sample(root, idx, plevel, LA, LO)
    dy = 180 / h_ * 111_000.0
    dx = 360 / w * 111_000.0 * np.maximum(np.cos(np.radians(LA)), 0.05)
    img = render(h, dx, dy, -100, 5000, z=12.0)
    label(img, f"Copernicus GLO-90 re-encoded (stw.hpage/1), pyramid level {plevel} pages, level {plevel + 8} cells; "
               "dark = no data (ocean, missing tiles); hillshade x12 vertical", (8, h_ - 16))
    return save_small(img, Path(out) / "300-pipeline-global-hillshade.png")


def fig_coverage(out, w=1440):
    listing = [json.loads(l) for l in open(RAW / "copernicus_glo90/listing.jsonl")]
    have = {json.loads(l)["name"] for l in open(RAW / "copernicus_glo90/manifest.jsonl")}
    grid = np.zeros((180, 360), np.uint8)   # 0 no tile in the bucket, 1 listed, 2 downloaded+verified
    import re
    rx = re.compile(r"Copernicus_DSM_COG_30_([NS])(\d\d)_00_([EW])(\d\d\d)_00_DEM")
    for r in listing:
        m = rx.search(r["key"])
        la = int(m.group(2)) * (1 if m.group(1) == "N" else -1)
        lo = int(m.group(4)) * (1 if m.group(3) == "E" else -1)
        name = r["key"].rsplit("/", 1)[-1]
        grid[89 - la, lo + 180] = 2 if name in have else 1
    pal = np.array([[22, 30, 44], [220, 60, 50], [120, 190, 120]], np.uint8)
    img = Image.fromarray(pal[grid]).resize((w, w // 2), Image.NEAREST)
    d = ImageDraw.Draw(img)
    for lo in range(-180, 181, 30):
        x = (lo + 180) * w // 360
        d.line([(x, 0), (x, w // 2)], fill=(60, 70, 90))
    for la in range(-90, 91, 30):
        y = (90 - la) * (w // 2) // 180
        d.line([(0, y), (w, y)], fill=(60, 70, 90))
    n2, n1 = int((grid == 2).sum()), int((grid == 1).sum())
    label(img, f"GLO-90 1x1 degree tiles: green {n2:,} downloaded and md5-verified, red {n1:,} listed but missing, "
               "dark = no tile in the bucket (ocean; Armenia and Azerbaijan withheld by the producer)", (8, w // 2 - 16))
    return save_small(img, Path(out) / "300-pipeline-coverage.png")


def panel(root, plevel, centre, half_m, px=360):
    lat0, lon0 = centre
    ys = (np.arange(px) + 0.5) / px * 2 * half_m - half_m
    la = lat0 - ys / 111_000.0
    lo = lon0 + ys / (111_320.0 * np.cos(np.radians(lat0)))
    LO, LA = np.meshgrid(lo, la)
    idx = build.load_index(root)
    h = sample(root, idx, plevel, LA, LO)
    d = 2 * half_m / px
    return h, d


def fig_wasatch(out, glo90="glo90-global"):
    # top row: one 26 km box at three pyramid levels (the pyramid coarsening);
    # bottom row: zoom with one pixel per cell at each source's levels
    specs = [
        (glo90, 5, 13_000, "GLO-90, page level 5 (cells ~1.06 km)"),
        (glo90, 7, 13_000, "GLO-90, page level 7 (cells ~265 m)"),
        (glo90, 9, 13_000, "GLO-90, page level 9 = sample level (cells ~66 m)"),
        ("s4-glo30-n40w112", 10, 6_600, "GLO-30, page level 10 = sample level (cells ~33 m)"),
        ("s4-lidar1m-x43y450", 13, 820, "3DEP lidar, page level 13 (cells ~4.1 m)"),
        ("s4-lidar1m-x43y450", 15, 206, "3DEP lidar, page level 15 = sample level (cells ~1.03 m)"),
    ]
    px = 400
    tiles = []
    for name, pl, half, text in specs:
        root = BUILDS / name
        if not (root / "index.bin").exists():
            raise SystemExit(f"missing build {name}")
        h, d = panel(root, pl, TWIN_PEAKS, half, px)
        lo, hi = np.nanpercentile(h, 1), np.nanpercentile(h, 99.5)
        img = render(h, d, d, lo, hi + 1e-3, z=1.0)
        label(img, text)
        label(img, f"{2 * half / 1000:g} km wide around Twin Peaks, {lo:.0f} to {hi:.0f} m ellipsoidal", (6, px - 16))
        tiles.append(img)
    sheet = Image.new("RGB", (3 * px + 8, 2 * px + 4), (0, 0, 0))
    for k, t in enumerate(tiles):
        sheet.paste(t, ((k % 3) * (px + 4), (k // 3) * (px + 4)))
    return save_small(sheet, Path(out) / "300-pipeline-wasatch-zoom.png")


if __name__ == "__main__":
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    which = sys.argv[2:] or ["global", "coverage", "wasatch"]
    for w in which:
        size = {"global": fig_global, "coverage": fig_coverage, "wasatch": fig_wasatch}[w](out)
        print(w, size, "bytes")
