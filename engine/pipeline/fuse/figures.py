"""Gallery figures for the Fuse stage (data-pipeline-0006).

    python -I pipeline/run.py fuse.figures <out_dir> [<row> <col> ...]

1. seam: 1 m hillshades across the 2020/2023 boundary, read from the packaged pages (what
   terrain reads): the unfused priority build `s4-lidar1m-x43y450` (2023 where present, else
   2020, no bias removal) against `s4-lidar1m-x43y450-fused`, plus their difference. One
   500 m window per (row, col) centre on the 10,012 x 10,012 grid of tile x43y450.
2. steps: |step| per 250 m square between collections on stable ground, before and after
   (cross-validated), from fuse.json / segments.npz.
3. overview: dominant collection, correction fields of 2020 and 2013, epoch-change mask.
"""
import json
import sys
from pathlib import Path

import numpy as np
import rasterio
from PIL import Image, ImageDraw
from pyproj import Transformer

from .. import BUILDS, STW
from ..tile import build
from ..tile.figures import hillshade, sample

FZ = STW / "derived/fuse/x43y450"
BLUE, ORANGE, INK, INK2 = "#257de0", "#f47230", "#191919", "#666666"


def page_window(name, e0, n1, size, plevel=15):
    """Heights from build `name` on a 1 m UTM grid (size x size from the NW corner e0, n1)."""
    root = BUILDS / name
    idx = build.load_index(root)
    e = e0 + np.arange(size) + 0.5
    n = n1 - np.arange(size) - 0.5
    E, N = np.meshgrid(e, n)
    t = Transformer.from_crs("EPSG:6341", "EPSG:9989", always_xy=True)   # display only
    lon, lat = t.transform(E, N)
    return sample(root, idx, plevel, lat, lon)


def seam(out, centres, size=500, zoom=1):
    with rasterio.open(FZ / "source.tif") as s:
        tr = s.transform
        src = s.read(1)
    tiles = []
    for r, c in centres:
        e0 = tr.c + (c - size // 2) * tr.a
        n1 = tr.f + (r - size // 2) * tr.e
        before = page_window("s4-lidar1m-x43y450", e0, n1, size)
        after = page_window("s4-lidar1m-x43y450-fused", e0, n1, size)
        hs = [hillshade(z, 1.0, 1.0, az=270.0, alt=25.0, z=3.0) for z in (before, after)]
        diff = after - before
        dimg = np.clip(diff / 0.2, -1, 1)
        rgb = np.empty(diff.shape + (3,))
        rgb[..., 0] = np.where(dimg > 0, 1.0, 1.0 + dimg)
        rgb[..., 2] = np.where(dimg < 0, 1.0, 1.0 - dimg)
        rgb[..., 1] = 1.0 - np.abs(dimg)
        rgb[np.isnan(diff)] = 0.5
        panels = [np.dstack([h] * 3) for h in hs] + [rgb]
        sw = src[r - size // 2:r + size // 2, c - size // 2:c + size // 2]
        edge = np.zeros(sw.shape, bool)
        edge[:, 1:] |= sw[:, 1:] != sw[:, :-1]
        edge[1:, :] |= sw[1:, :] != sw[:-1, :]
        panels[2][edge] = (0, 0, 0)
        if zoom > 1:
            panels = [np.repeat(np.repeat(p, zoom, 0), zoom, 1) for p in panels]
        row = np.concatenate([np.pad(p, ((0, 0), (0, 6), (0, 0)), constant_values=1.0) for p in panels], 1)
        tiles.append((row, e0, n1))
    W = tiles[0][0].shape[1]
    canvas = Image.new("RGB", (W, sum(t[0].shape[0] + 46 for t in tiles) + 40), "white")
    d = ImageDraw.Draw(canvas)
    d.text((6, 6), "Tile x43y450, 1 m hillshade from the packaged pages (sun from the west, 25 deg, 3x relief). "
                   "Left: unfused (2023 else 2020). Middle: fused. Right: fused minus unfused (+-0.2 m, black = "
                   "dominant-collection edge)", fill=INK)
    y = 40
    for row, e0, n1 in tiles:
        d.text((6, y), f"{size} m window, NW corner UTM 12N E {e0:.0f} N {n1:.0f}"
                       + (f", each 1 m sample shown as {zoom} x {zoom} pixels" if zoom > 1 else ""), fill=INK2)
        canvas.paste(Image.fromarray((row * 255).astype(np.uint8)), (0, y + 16))
        y += row.shape[0] + 46
    canvas.save(out)
    print("wrote", out)


def steps(out):
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    res = json.loads((FZ / "fuse.json").read_text())
    sg = np.load(FZ / "segments.npz")
    pairs = list(res["pairs"])
    fig, axes = plt.subplots(1, len(pairs), figsize=(4.2 * len(pairs), 3.4), sharey=True)
    for ax, p in zip(np.atleast_1d(axes), pairs):
        for k, (when, col, lab) in enumerate((("before", ORANGE, "before"), ("after_cv", BLUE, "after (cross-validated)"))):
            v = np.sort(np.abs(sg[f"{p}/{when}/flat_ground"][:, 2]))
            if v.size:
                ax.plot(v * 100, np.arange(1, v.size + 1) / v.size, color=col, lw=2, label=lab)
        ax.axvline(2.0, color=INK2, lw=1, ls=":")
        pv = res["pairs"][p]
        ax.set_title(f"{p}: pavement median {pv['before']['pavement']['median_m'] * 100:+.1f} -> "
                     f"{pv['after_cv']['pavement']['median_m'] * 100:+.1f} cm", fontsize=9, color=INK)
        ax.set_xlabel("|step| per 250 m square, flat ground (cm)", fontsize=8, color=INK2)
        ax.set_xlim(0, 30)
        ax.grid(alpha=0.25)
    np.atleast_1d(axes)[0].set_ylabel("fraction of squares", fontsize=8, color=INK2)
    np.atleast_1d(axes)[0].legend(fontsize=8, frameon=False, loc="lower right")
    fig.suptitle("Step between lidar collections on stable ground, tile x43y450 (dotted: 2 cm target)",
                 fontsize=10, color=INK)
    fig.tight_layout()
    fig.savefig(out, dpi=110)
    print("wrote", out)


def overview(out):
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    from matplotlib.colors import ListedColormap
    with rasterio.open(FZ / "source.tif") as s:
        src = s.read(1, out_shape=(1001, 1001), resampling=rasterio.enums.Resampling.nearest)
    with rasterio.open(FZ / "change.tif") as s:
        c = s.read(1)
    ch = np.bitwise_or.reduce(np.bitwise_or.reduce(c[:10010, :10010].reshape(1001, 10, 1001, 10), axis=3), axis=1)
    f20 = np.load(FZ / "field_2020.npy")
    f13 = np.load(FZ / "field_2013.npy")
    res = json.loads((FZ / "fuse.json").read_text())
    fig, ax = plt.subplots(1, 4, figsize=(18, 5.0))
    ext = (430, 440, 4490, 4500)
    s = np.where(src == 255, np.nan, src)
    ax[0].imshow(s, cmap=ListedColormap(["#ee7fac", "#00b894", BLUE]), vmin=-0.5, vmax=2.5, extent=ext,
                 interpolation="nearest")
    ax[0].set_title("dominant collection after the blend\naqua 2020, blue 2023 (2013 never wins)", fontsize=9)
    for a, f, name in ((ax[1], f20, "2020"), (ax[2], f13, "2013")):
        t = res["bias_table"][name]
        fv = f[np.isfinite(f)] * 100
        im = a.imshow(f * 100, cmap="viridis", vmin=np.floor(fv.min()), vmax=np.ceil(fv.max()), extent=ext,
                      interpolation="nearest")
        a.set_title(f"{name}: vertical correction (cm, own scale)\nplus shift E {t['shift_e_m']:+.2f} m, "
                    f"N {t['shift_n_m']:+.2f} m", fontsize=9)
        fig.colorbar(im, ax=a, shrink=0.8)
    cm = np.zeros(ch.shape + (3,)) + 1.0
    cm[(ch & 1) > 0] = (0.93, 0.27, 0.28)
    cm[(ch & 2) > 0] = (0.95, 0.65, 0.0)
    ax[3].imshow(cm, extent=ext, interpolation="nearest")
    ax[3].set_title("epoch-change mask (> 1.5 m)\nred: 2013 vs newer, yellow: 2020 vs 2023", fontsize=9)
    for a in ax:
        a.set_xlabel("UTM 12N E (km)", fontsize=8)
    fig.suptitle("Fuse stage, tile x43y450: what each collection contributes and how it was corrected", fontsize=10)
    fig.tight_layout()
    fig.savefig(out, dpi=90)
    print("wrote", out)


if __name__ == "__main__":
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    nums = [int(x) for x in sys.argv[2:]]
    centres = list(zip(nums[0::2], nums[1::2]))
    prefix = out / "321-data-fuse"
    overview(f"{prefix}-overview.png")
    steps(f"{prefix}-steps.png")
    if centres:
        seam(f"{prefix}-seam-hillshade.png", centres)
        seam(f"{prefix}-seam-zoom.png", centres[:2], size=150, zoom=3)
