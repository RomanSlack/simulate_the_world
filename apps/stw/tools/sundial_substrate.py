"""Lake Blanche study. Convert 1 m USGS DTM and canopy tiles into terrain weights."""
from pathlib import Path
import sys

import numpy as np
from scipy.ndimage import distance_transform_edt, gaussian_filter as blur

from olympus_substrate import ramp


def weights(h, canopy, valid):
    # Work across tile boundaries. Fade only on missing data and the outer rim.
    h = h[tuple(distance_transform_edt(~valid, return_distances=False, return_indices=True))]
    relief = h - blur(h, 3)
    rough = np.sqrt(blur(relief*relief, 4))
    slope = np.hypot(*np.gradient(blur(h, 3)))
    trees = ramp(blur(canopy.astype('f'), 4), .04, .50)
    broken = ramp(rough / np.hypot(1, slope), .07, .38)
    # Loose material tends to collect below crags, on moderate slopes.
    gravel = ramp(slope, .21, .49) * (1 - ramp(slope, .73, 1.06)) * (1 - .58*broken)
    confidence = ramp(distance_transform_edt(np.pad(valid, 1))[1:-1, 1:-1], 1, 35)
    return np.stack((gravel, broken, trees, confidence), axis=-1)


def bake(root, dst):
    h = np.zeros((2000, 3000), 'f')
    valid = np.zeros(h.shape, bool)
    canopy = np.zeros_like(valid)
    for x, y in [(441, 4494), (442, 4494), (441, 4495)]:
        j, i = (4495-y)*1000, (x-440)*1000
        region = np.s_[j:j+1000, i:i+1000]
        tile = np.s_[40:1040, 40:1040]
        with np.load(root / f'{x}_{y}.npz') as data:
            h[region] = data['dtm'][tile]
            valid[region] = data['have'][tile]
            canopy[region] = data['can'][tile] > 2.5
    field = np.rint(255 * weights(h, canopy, valid)).astype('u1')
    tmp = dst.with_suffix('.partial')
    with tmp.open('wb') as f:
        field.tofile(f)
        for step in (2, 4, 8):
            avg = field.reshape(len(h)//step, step, -1, step, 4).mean(axis=(1, 3))
            np.rint(avg).astype('u1').tofile(f)
    tmp.replace(dst)


if __name__ == '__main__':
    src, out = map(Path, sys.argv[1:])
    if not out.exists():
        bake(src, out)
