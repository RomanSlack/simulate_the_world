"""Earth-inspired Olympus study. Replace selected cells at L23, propagate the
same mass to coarser pages, then derive all three close levels from the fractured surface.
"""
import argparse
import json
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter, map_coordinates, maximum_filter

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


def split_stone(h):
    """Cut the L26 surface first so even metre-wide cells inherit the ledges."""
    basis = oj.axes()
    dj, di = np.gradient(gaussian_filter(h, 1.25))
    de, dn = [a * di + b * dj for a, b in np.linalg.inv(basis.T)]
    exposed = oj.smooth((np.hypot(de, dn) - 0.45) / 0.75)
    n = oj.COUNT * P
    for _ in range(3):
        h = oj.expand(h)
        exposed = oj.expand(exposed)

    # Variations in resistance follow the rock through its full depth.
    # The same lattice at three scales bends, interrupts and chips the joints.
    keys = oj.rock_hash(np.arange(64**3), 10)
    stone = ((keys & 65535) / 32767.5 - 1).reshape(64, 64, 64)
    # A strip bounds the working set. Coordinates and hashes use global indices.
    i = (np.arange(len(h)) + 0.5) / 8 - P
    for start in range(8*P, len(h)-8*P, 128):
        sl = np.s_[start:start+128, 8*P:-8*P]
        j = i[start:start+128, None]
        east, north = [a * i[None, 8*P:-8*P] + b * j for a, b in basis]
        x = i[None, 8*P:-8*P]
        rim = np.minimum(np.minimum(x, j), n - np.maximum(x, j))
        z = h[sl] - 2500
        dip = 0.36*east - 0.48*north + 0.8*z
        strike = 0.84*east + 0.54*north - 0.06*z
        cross = -0.55*east + 0.77*north + 0.32*z
        def field(scale, phase):
            coords = [(strike + phase) / scale, cross / scale, dip / scale]
            return map_coordinates(stone, coords, order=1, mode="grid-wrap")

        fold = field(6.5, 0)
        split = field(2.3, 31)
        flake = field(0.75, 17)
        # Neighbouring patches favour different fracture families. A joint
        # tapers out where the block on its other side is resistant.
        bed = oj.joint(dip + 0.9*fold + 0.28*split, 3.8, 0.87, 6, angular=True)
        seam = oj.joint(strike - fold + 0.26*flake, 2.9, 0.64, 7, angular=True)
        cut = oj.joint(cross + 0.5*split, 1.7, 0.38, 8, angular=True)
        loss = 0.86*bed*oj.smooth(0.5 + split) + 0.75*seam*oj.smooth(0.4 - fold)
        loss += 0.45*cut*oj.smooth(0.4 - split) + 0.35*np.abs(split) + 0.20*np.abs(flake)
        h[sl] -= np.clip(exposed[sl], 0, 1) * oj.smooth((rim - 10) / 18) * loss
    return h


def settle_blocks(h):
    """Break narrow pinnacles and seat angular fragments on supported benches."""
    edge = 8 * (P + 12)
    a = h[edge:-edge, edge:-edge]
    # Opposed neighbours distinguish an isolated spike from a steep plane.
    # Preserve wide ridges. The untouched margin keeps the page fit intact.
    z = a[4:-4, 4:-4]
    peak = np.minimum(np.minimum(z - a[:-8, 4:-4], z - a[8:, 4:-4]),
                      np.minimum(z - a[4:-4, :-8], z - a[4:-4, 8:]))
    z -= np.maximum(peak - 0.24, 0)
    bed = gaussian_filter(a, 3)
    dj, di = np.gradient(bed)
    de, dn = [u * di + v * dj for u, v in np.linalg.inv(oj.axes().T / 8)]
    slope = np.hypot(de, dn)
    # The amount of material available follows nearby steep source rock.
    source = maximum_filter(slope, size=65)
    support = oj.smooth((source - 0.85) / 0.8) * oj.smooth((1.05 - slope) / 0.55)
    # Integer addresses choose the candidates. Only their exposed height
    # varies with local support. Combine overlapping fragments by union.
    for step in (16, 8):
        y, x = np.mgrid[step:len(a)-2*step:step, step:len(a)-2*step:step]
        key = oj.rock_hash(((y + PJ*P*8 + 96) << 32) | (x + PI*P*8 + 96), 12 + step)
        y += (key % step).astype(int)
        x += ((key >> 8) % step).astype(int)
        radius = step * (0.24 + 0.32 * ((key >> 16) & 255) / 255)
        angle = ((key >> 24) & 255) * (np.pi / 256)
        c, s = np.cos(angle) / radius, np.sin(angle) / radius
        top = support[y, x] * radius * (0.06 + 0.04 * ((key >> 32) & 255) / 255)
        for j in range(-step//2, step//2+1):
            for i in range(-step//2, step//2+1):
                u, v = i*c + j*s, j*c - i*s
                face = np.maximum(np.abs(u), np.maximum(1.4*np.abs(v), 0.8*np.abs(u-v)))
                shape = np.minimum(0.85 + 0.23*u - 0.15*v, 2.4*(1-face))
                base = bed[y, x] + 0.4 * (i*di[y, x] + j*dj[y, x])
                cell = a[y+j, x+i]
                a[y+j, x+i] = np.maximum(cell, np.minimum(base + top*shape, cell + top*np.maximum(shape, 0)))
    return h


def add_region(src, row, i, j, delta, changed):
    """Apply the same cell delta to every stencil that reads it, including
    neighbouring page borders. Keep untouched pages in the base file.
    """
    level = row["level"]
    b = bp.BORDER
    x0, y0 = (i - b) // P, (j - b) // P
    x1, y1 = (i + delta.shape[1] + b - 1) // P, (j + delta.shape[0] + b - 1) // P
    pages = oj.read_patch(src / row["file"], level, x0, y0, max(x1-x0, y1-y0)+1)
    for y in range(y0, y1+1):
        for x in range(x0, x1+1):
            col, r = x*P - b - i, y*P - b - j
            left, top = max(0, col), max(0, r)
            right, bottom = min(delta.shape[1], col+bp.SIDE), min(delta.shape[0], r+bp.SIDE)
            d = delta[top:bottom, left:right]
            if d.any():
                page = changed.setdefault((bp.FACE, x, y), pages[y-y0, x-x0])
                page[top-r:bottom-r, left-col:right-col] += d


def overlay(src, out, row, regions):
    # Distant patches can share a page once their displacements are reduced.
    changed = {}
    for i, j, delta in regions:
        if delta.any():
            add_region(src, row, i, j, delta, changed)
    if not changed:
        return
    name = f"rock{row['level']:02d}.pages"
    bp.write_samples(out, name, row["level"], list(changed), changed.__getitem__)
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
    index = json.loads((src / "index.json").read_text())
    if max(row["level"] for row in index["levels"]) != 23 or any(
            "overlay" in row for row in index["levels"]):
        raise ValueError("Expected original terrain pages through L23")
    out.mkdir(parents=True, exist_ok=False)
    i, j = PI * P, PJ * P
    fine = settle_blocks(split_stone(h + formations(h)))
    l25 = oj.reduce2(fine)
    l24 = oj.reduce2(l25)
    rebuilt = oj.reduce2(l24)
    delta = (rebuilt - h)[P:-P, P:-P]
    delta[np.abs(delta) < 1e-9] = 0
    for row in sorted(index["levels"], key=lambda r: -r["level"]):
        level = row["level"]
        (out / row["file"]).symlink_to((src / row["file"]).resolve())
        if level < 17 and np.abs(delta).max() < 0.001 * 2**(23-level):
            continue
        overlay(src, out, row, [(i, j, delta)])
        delta = coarser(delta, i, j, level)
        i, j = i // 2, j // 2
    for level, samples in [(24, l24), (25, l25), (26, fine)]:
        index["levels"].append(oj.write_patch(out, level, samples, rebuilt))
    index.pop("checkpoints", None)
    index["study"] = {"name": "terrain-0047-formations", "measured_source": src.name,
                      "generated_levels": [24, 25, 26]}
    (out / "index.json").write_text(json.dumps(index, indent=1) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    build(args.source, args.out)
