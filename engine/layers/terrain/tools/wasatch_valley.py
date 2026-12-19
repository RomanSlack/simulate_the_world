"""Opt-in valley study. Carry Wasatch ribs and cuts through the measured pyramid."""
import argparse
import json
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter

import olympus_joints as oj
from olympus_formations import coarser, overlay
from olympus_joints import P, bp

# L21 page centres and full widths. Stay inside the survey even at L23.
WINDOWS = {"olympus": (938, 8478, 16), "twin": (968, 8494, 16), "lone": (996, 8482, 10)}
# Include the west-facing slopes below the summits in the Millcreek view.
FRONT = {"olympus": (938, 8475, 22), "twin": (963, 8482, 28), "lone": WINDOWS["lone"]}


def relief(h, i, j, strength, joints, broad=False):
    """Metres of change at L21. Derive the ribs from the measured drainage."""
    basis = oj.axes() * 4
    smooth = gaussian_filter(h, 1.25)
    mass = gaussian_filter(h, 6)
    dj, di = np.gradient(smooth)
    de, dn = [a*di + b*dj for a, b in np.linalg.inv(basis.T)]
    slope = np.hypot(de, dn)
    # The valley camera resolves tens of metres. Separate the existing ribs
    # from their flanks without rescaling the height of the whole mountain.
    rib = smooth - mass
    shoulder = mass - gaussian_filter(h, 18)
    change = 9*np.tanh(rib / 10) + 5*np.tanh(shoulder / 22)
    if joints:
        # Dipping beds and cross joints bend with the larger folds, as in
        # the Olympus study. Break up the cuts with local relief.
        y, x = np.ogrid[:len(h), :len(h)]
        east, north = [a*(x+i-938*P) + b*(y+j-8478*P) for a, b in basis]
        z = smooth - 2500
        bed = oj.joint(0.36*east - 0.48*north + 0.8*z + shoulder, 80, 16, 3, angular=True)
        cross = oj.joint(0.84*east + 0.54*north - 0.06*z + 0.6*shoulder, 115, 21, 4, angular=True)
        loss = (8*bed + 12*cross + 6*bed*cross) * oj.smooth((4-rib)/10)
        change += gaussian_filter(loss, 6) - loss
    edge = np.minimum(np.arange(len(h)), np.arange(len(h))[::-1])
    fade = oj.smooth((np.minimum.outer(edge, edge) - 8) / 48)
    exposed = oj.smooth((slope - 0.32) / 0.65) * oj.smooth((mass - 1700) / 500)
    # Leave the measured small-scale surface intact. Blur only the extra
    # displacement before the boundary fade, then restore quiet ground.
    if broad:
        change = gaussian_filter(exposed * change, 2)
        exposed = oj.smooth(exposed / 0.1)
    return strength * fade * exposed * change


def displacements(src, strength, joints, windows, broad):
    result = []
    for x, y, count in windows.values():
        pi, pj = x-count//2, y-count//2
        h = oj.mosaic(oj.read_patch(src / "L21.pages", 21, pi, pj, count))
        delta = relief(h, pi*P, pj*P, strength, joints, broad)
        result.append((pi*P, pj*P, delta))
    return result


def build(src, out, strength, joints, peak=None, broad=False, front=False):
    index = json.loads((src / "index.json").read_text())
    if max(row["level"] for row in index["levels"]) != 23 or any(
            "overlay" in row for row in index["levels"]):
        raise ValueError("Expected original terrain pages through L23")
    windows = FRONT if front else WINDOWS
    if peak:
        windows = {peak: windows[peak]}
    regions = displacements(src, strength, joints, windows, broad)
    out.mkdir(parents=True, exist_ok=False)
    for row in sorted(index["levels"], key=lambda r: -r["level"]):
        level = row["level"]
        (out / row["file"]).symlink_to((src / row["file"]).resolve())
        if level >= 22:
            fine = regions
            for _ in range(level - 21):
                fine = [(2*i, 2*j, oj.expand(d)) for i, j, d in fine]
            overlay(src, out, row, fine)
            del fine
        elif level >= 17 or max(np.abs(d).max() for _, _, d in regions) > 0.001 * 2**(23-level):
            overlay(src, out, row, regions)
            regions = [(i//2, j//2, coarser(d, i, j, level)) for i, j, d in regions]
        if "overlay" in row:
            print(f"L{level} saved", flush=True)
    index.pop("checkpoints", None)
    index["study"] = dict(name="terrain-0047-valley", measured_source=src.name,
                          strength=strength, joints=joints, peaks=list(windows), broad=broad, front=front)
    (out / "index.json").write_text(json.dumps(index, indent=1) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--strength", type=float, default=0.6)
    parser.add_argument("--joints", action="store_true")
    parser.add_argument("--peak", choices=WINDOWS, help="Limit the comparison to one massif")
    parser.add_argument("--broad", action="store_true", help="Soften only the new displacement at 8 m")
    parser.add_argument("--front", action="store_true", help="Include the west slopes seen from Millcreek")
    args = parser.parse_args()
    build(args.source, args.out, args.strength, args.joints, args.peak, args.broad, args.front)
