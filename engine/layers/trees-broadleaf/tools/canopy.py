"""Bake measured Wasatch crown surfaces for the bounded Olympus study.

Input is data-pipeline-0012's CHM, UTM 12N, 1 m with a 40 m apron.
Only derived measurements are written. Use a new directory for a new recipe.
"""
import sys
import struct
from pathlib import Path

import numpy as np
from pyproj import Transformer
from scipy.ndimage import gaussian_filter, maximum_filter, uniform_filter

ecef = Transformer.from_crs(26912, 4978, always_xy=True)


def bake(src, dst):
    data = np.load(src)
    can = data['can'].astype('f')
    height = np.where(data['have'] & (can < 40), can, 0)
    ground = data['dtm'] + float(data['ground_offset'])
    # Suppress isolated tall returns on bare cliffs.
    support = uniform_filter((height > 2).astype('f'), 5)
    # Multi-return lidar also catches vertical rock. Reject unsupported
    # edges and use the slope over a crown width, not a single DTM pixel.
    slope = np.hypot(*np.gradient(gaussian_filter(ground, 3)))
    weight = np.clip((1.02-slope)/.32, 0, 1)
    height = np.where((support > .24) & (height > 2.5), height*weight, 0)
    # Keep open channels. A compact upper envelope on a two metre lattice.
    top = .42 * maximum_filter(height, 3) + .58 * gaussian_filter(height, .65)
    roof = ground + top
    dy, dx = np.gradient(gaussian_filter(roof, .7))
    ambient = np.clip((roof - gaussian_filter(roof, 6)) / 9 + .6, .12, 1)
    # Four directional horizon slopes of the outer surface, quantized
    # as angles. Rotate the light at runtime, do not bake a time of day.
    horizon = np.zeros_like(roof, dtype=np.uint32)
    for k, offset in enumerate(((0,-1), (1,0), (0,1), (-1,0))):
        obstruction = np.zeros_like(roof)
        for dist in (2, 4, 7, 12, 20, 32):
            neighbor = np.roll(roof, (offset[0]*dist,offset[1]*dist),(0,1))
            np.maximum(obstruction, (neighbor-roof)/dist, out=obstruction)
        horizon |= np.rint(np.arctan(obstruction)*(510/np.pi)).astype('u4') << (8*k)
    north = int(data['uy1'])
    west = int(data['ux0'])
    # A two-cell overlap of input, shared boundary vertices in the output.
    with dst.with_suffix('.partial').open('wb') as out:
        for y in range(40, 1040, 200):
            for x in range(40, 1040, 200):
                r, c = np.mgrid[y:y+201:2, x:x+201:2]
                h = top[r,c]
                # Sink the edge into the understory. No triangles span bare ground.
                z = ground[r,c] + np.where(h > 1.8, h, -.35)
                xyz = np.stack(ecef.transform(west+c+.5, north-r-.5, z), -1)
                center = xyz[50,50]
                q = np.arange(h.size, dtype='u4').reshape(h.shape)[:-1,:-1]
                active = maximum_filter(h, 2)[1:,1:] > 2.8
                if not active.any():
                    continue
                ix = (q[active,None] + np.array([0,101,1,1,101,102], 'u4')).ravel()
                keep, ix = np.unique(ix, return_inverse=True)
                attr = np.dstack((xyz-center, -dx[r,c], dy[r,c], ambient[r,c], h, support[r,c]))
                v = attr.reshape(-1, 8)[keep]
                radius = np.linalg.norm(v[:,:3],axis=1).max()+1
                out.write(struct.pack('<3dfII', *center, radius, len(v), ix.size))
                out.write(v.astype('<f4').tobytes())
                out.write(horizon[r,c].ravel()[keep].astype('<u4').tobytes())
                out.write(ix.astype('<u4').tobytes())
        out.write(bytes(36))
        # Nearby stems use the same top returns. Resolve ties by integer address.
        j, i = np.where((height == maximum_filter(height,5)) & (height >= 3)
                        & (support > .25))
        blocked = np.zeros_like(height, bool)
        for r, c in zip(j,i):
            if blocked[r,c]:
                continue
            blocked[max(0,r-2):r+3,max(0,c-2):c+3] = True
            if not (40<=r<1040 and 40<=c<1040):
                continue
            east, n = west+int(c), north-int(r)
            seed = (east * 73856093 ^ n * 19349663) & 0xffffffff
            p = ecef.transform(east+.5, n-.5, ground[r,c])
            out.write(struct.pack('<3dfI', *p, height[r,c], seed))
    dst.with_suffix('.partial').replace(dst)


if __name__ == '__main__':
    root, out = map(Path, sys.argv[1:])
    out.mkdir(exist_ok=True, parents=True)
    for src in sorted(root.glob('[0-9]*_[0-9]*.npz')):
        e, n = map(int, src.stem.split('_'))
        dst = out / (src.stem + '.roof')
        if 433 <= e <= 436 and 4499 <= n <= 4502 and not dst.exists():
            bake(src, dst)
            print(dst.name, dst.stat().st_size, flush=True)
