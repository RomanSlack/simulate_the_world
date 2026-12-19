"""Earth-inspired Olympus study. Replace selected cells at L23, propagate the
same mass to coarser pages, then grow the two close joint levels on top.
"""
import argparse
import json
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter

import olympus_joints as oj
from olympus_joints import P, PI, PJ, bp


def rockfall(h, exposed, basis):
    """Relax oversteep ledges by moving debris to lower neighbours.

    A short thermal erosion pass, with intact rock holding a steep face.
    Each pair exchanges equal and opposite height on this local grid.
    """
    h = h.copy()
    for _ in range(6):
        delta = np.zeros_like(h)
        for x, y in ((1, 0), (0, 1), (1, 1), (-1, 1)):
            a = np.s_[0:len(h)-y, max(0, -x):len(h)-max(0, x)]
            b = np.s_[y:, max(0, x):len(h)-max(0, -x)]
            drop = h[a] - h[b]
            limit = 2 * np.linalg.norm(basis @ [x, y])
            flux = (drop - np.clip(drop, -limit, limit)) * np.minimum(exposed[a], exposed[b]) / 8
            delta[a] -= flux
            delta[b] += flux
        h += delta
    return h


def formations(h):
    """Signed metres of change. The local basis and guard match the joint study."""
    n = oj.COUNT * P
    j, i = np.ogrid[:len(h), :len(h)]
    i, j = i + 0.5 - P, j + 0.5 - P
    basis = oj.axes()
    east, north = [a * i + b * j for a, b in basis]
    # Hold the large slopes. Replace some of the rounded relief between ribs
    # with retreat along weak beds and intersecting, steeper joint sets.
    mass = gaussian_filter(h, 3)
    dj, di = np.gradient(mass)
    de, dn = [a * di + b * dj for a, b in np.linalg.inv(basis.T)]
    steep = oj.smooth((np.hypot(de, dn) - 0.55) / 0.65)
    broken = oj.smooth(np.hypot(de - gaussian_filter(de, 9), dn - gaussian_filter(dn, 9)) / 0.6)
    z = mass - 2500
    beds = oj.joint(0.36*east - 0.48*north + 0.8*z, 24, 4.6, 3)
    clefts = oj.joint(0.84*east + 0.54*north - 0.06*z, 36, 5.3, 4)
    cross = oj.joint(-0.55*east + 0.77*north + 0.32*z, 17, 2.6, 5)
    weakness = 4*beds + 7*clefts + 2*cross + 4*beds*clefts
    # Resistant ribs emerge relative to the local average rate of retreat.
    retreat = weakness * (0.25 + 0.75*broken)
    relief = gaussian_filter(retreat, 12) - retreat
    # Draw exposed, resistant rock toward the interior of tilted beds.
    # Smooth the transition through the riser so a ledge has finite slope.
    surface = 0.6*h + 0.4*mass + relief
    phase = (0.36*east - 0.48*north + 0.8*(surface - 2500)) / 6
    t = phase - np.floor(phase)
    ledge = 7.5 * (oj.smooth((t - 0.28) / 0.44) - t)
    surface += ledge * (0.8 - 0.5*broken) * (1 - clefts)
    rim = np.minimum(np.minimum(i, j), n - np.maximum(i, j))
    exposed = steep * oj.smooth((rim - 12) / 32)
    return rockfall(h + exposed * (surface - h), exposed, basis) - h


def overlay(src, out, row, i, j, delta):
    """Apply the same cell delta to every stencil that reads it, including
    neighbouring page borders. Keep untouched pages in the base file.
    """
    level = row["level"]
    b = bp.BORDER
    x0, y0 = (i - b) // P, (j - b) // P
    x1, y1 = (i + delta.shape[1] + b - 1) // P, (j + delta.shape[0] + b - 1) // P
    pages = oj.read_patch(src / row["file"], level, x0, y0, max(x1-x0, y1-y0)+1)
    keys = []
    for y in range(y0, y1+1):
        for x in range(x0, x1+1):
            col, r = x*P - b - i, y*P - b - j
            left, top = max(0, col), max(0, r)
            right, bottom = min(delta.shape[1], col+bp.SIDE), min(delta.shape[0], r+bp.SIDE)
            d = delta[top:bottom, left:right]
            if d.any():
                pages[y-y0, x-x0, top-r:bottom-r, left-col:right-col] += d
                keys.append((bp.FACE, x, y))
    name = f"rock{level:02d}.pages"
    bp.write_samples(out, name, level, keys, lambda k: pages[k[2]-y0, k[1]-x0])
    row["overlay"] = name


def coarser(delta, i, j, level):
    """Area-average displacement, including zero change outside the study."""
    dh, dw = delta.shape
    a = np.pad(delta, ((j % 2, (j + dh) % 2), (i % 2, (i + dw) % 2)))
    y, x = np.ogrid[:a.shape[0], :a.shape[1]]
    w = bp.cell_area_weight(level, x + (i & ~1), y + (j & ~1))
    return oj.reduce2(a*w) / oj.reduce2(w)


def build(src, out):
    h = oj.mosaic(oj.read_patch(src / "L23.pages", 23, PI-1, PJ-1, oj.COUNT+2))
    change = formations(h)
    index = json.loads((src / "index.json").read_text())
    if max(row["level"] for row in index["levels"]) != 23 or any(
            "overlay" in row for row in index["levels"]):
        raise ValueError("Expected original terrain pages through L23")
    out.mkdir(parents=True, exist_ok=False)
    i, j = PI * P, PJ * P
    delta = change[P:-P, P:-P]
    for row in sorted(index["levels"], key=lambda r: -r["level"]):
        level = row["level"]
        (out / row["file"]).symlink_to((src / row["file"]).resolve())
        if level < 17 and np.abs(delta).max() < 0.001 * 2**(23-level):
            continue
        overlay(src, out, row, i, j, delta)
        delta = coarser(delta, i, j, level)
        i, j = i // 2, j // 2
    h += change
    _, fine = oj.reconstruct(h)
    index["levels"].extend([oj.write_patch(out, 24, oj.reduce2(fine), h),
                            oj.write_patch(out, 25, fine, h)])
    index.pop("checkpoints", None)
    index["study"] = {"name": "terrain-0047-formations", "measured_source": src.name,
                      "generated_levels": [24, 25]}
    (out / "index.json").write_text(json.dumps(index, indent=1) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    build(args.source, args.out)
