"""Bake the Olympus study's substrate estimates from measured 1 m DTM and canopy height."""
from pathlib import Path
import sys

import numpy as np
from scipy.ndimage import gaussian_filter as blur


def ramp(x, lo, hi):
    t = np.clip((x - lo) / (hi - lo), 0, 1)
    return t*t*(3-2*t)


def weights(a):
    h = a['dtm'].astype('f')
    cover = blur(((a['can'] > 2.5) & a['have']).astype('f'), 2)
    dy, dx = np.gradient(blur(h, 2))
    slope = np.hypot(dy, dx)
    # Cross-slope curvature. A positive value indicates a hollow.
    n = np.maximum(slope, .1)
    along = np.gradient(dx, axis=1)*(dy/n)**2 + np.gradient(dy, axis=0)*(dx/n)**2
    along -= 2*np.gradient(dx, axis=0)*dx*dy/(n*n)
    hollow = ramp(blur(along, 2), .006, .07)
    relief = blur(h, 11) - blur(h, 2)
    uneven = np.sqrt(blur((h - blur(h, 2))**2, 4)) / np.hypot(1, slope)
    fracture = ramp(uneven, .17, .58)
    steep = ramp(slope, .52, .96)
    bare = 1 - ramp(cover, .04, .6)
    channel = np.maximum(hollow, ramp(relief, .3, 3.5))
    # Accumulation on sheltered slopes, taper on steep walls and summits.
    soil = (.35 + .65*channel) * (1-ramp(slope,.71,1.12)) * ramp(slope,.15,.43)
    # Measured dominant normal of the continuous NW-dipping faces.
    # Compare at a larger scale than the fragments on those faces.
    sy, sx = np.gradient(blur(h, 6))
    norm = np.sqrt(1 + sx*sx + sy*sy)
    alignment = (.30*sx + .71*sy + .64) / norm
    slab = ramp(alignment, .74, .97) * steep * (1 - .27*fracture)
    crag = ramp(-sy / norm, .05, .55) * steep * (.33 + .67*fracture)
    attr = np.stack((soil, slab, crag, (1 - steep) * ramp(h, 2290, 2600)), axis=-1) * bare[:,:,None]
    attr *= (a['have'] * ramp(h, 1900, 2280))[:,:,None]
    return attr


def bake(root, dst):
    field = np.zeros((2000, 3000, 4), 'u1')
    for x in (433, 434, 435):
        for y in (4500, 4501):
            a = np.load(root / f'{x}_{y}.npz')
            attr = weights(a)
            j, i = (4501-y)*1000, (x-433)*1000
            field[j:j+1000,i:i+1000] = np.rint(255*attr[40:1040,40:1040]).astype('u1')
            print(x,y,field[j:j+1000,i:i+1000].mean((0,1)).round(1),flush=True)
    tmp = dst.with_suffix('.partial')
    # Linear area fractions at 1, 2, 4 and 8 m. Average the original
    # bytes each time so rounding errors do not propagate up the chain.
    with tmp.open('wb') as f:
        field.tofile(f)
        for step in (2, 4, 8):
            n = len(field) // step
            avg = field.reshape(n, step, -1, step, 4).mean(axis=(1, 3))
            np.rint(avg).astype('u1').tofile(f)
    tmp.replace(dst)


if __name__ == '__main__':
    src, out = map(Path, sys.argv[1:])
    if not out.exists():
        bake(src, out)
