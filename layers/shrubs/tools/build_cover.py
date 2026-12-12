"""shrubs-0004: per-cell shrub placement statistics for the engine (CPU, desktop or pod).

Input: data-pipeline-0015's lidar cover per level-18 cell (about 38 m) of the front box,
$STW_DATA/derived/terrain/lidar_cover/v1/cells_filled.npz (2013 Wasatch L4 lidar where valid,
the BpS / aspect / slope prior elsewhere; grid: terrain-0017's HLS June grid, face 4, cell
(ci0 + i, cj0 + j) at level 18, ci0 6528, cj0 66496).

Output $STW_DATA/derived/shrubs/cover/v1/:
  cover.bin    u8 x 4 per cell, row-major over the bounding box of the cells (j rows, i columns):
               R shrub share (0.5 to 3 m, map view), G h_3_6 share (3 to 6 m), B h_gt6 share
               (over 6 m), shares x 255; A bit 7: measured lidar (else prior fill), bits 0-6:
               h_2_3 share x 127; a texel of 0 is no data
  index.json   face, level, ci0, cj0 (of the box), ni, nj, and summary statistics

The 3 to 6 m class is shrub canopy in oak, maple and mahogany communities (ADR 0031, proposed);
the shader decides that per pixel from ecology's community, so both are stored.
"""
import json, os, sys
import numpy as np

DATA = os.environ.get('STW_DATA', '/data/stw')
SRC = f'{DATA}/derived/terrain/lidar_cover/v1'
OUT = f'{DATA}/derived/shrubs/cover/v2'
GRID = {'level': 18, 'face': 4, 'ci0': 6528, 'cj0': 66496}  # terrain-0017 grid.json

def main():
    z = np.load(f'{SRC}/cells_filled.npz')
    i, j = z['i'].astype(np.int64), z['j'].astype(np.int64)
    i0, j0 = int(i.min()), int(j.min())
    ni, nj = int(i.max() - i0 + 1), int(j.max() - j0 + 1)
    img = np.zeros((nj, ni, 4), np.uint8)
    q = lambda a: np.clip(np.round(np.nan_to_num(a) * 255.0), 0, 255).astype(np.uint8)
    src = z['source']
    img[j - j0, i - i0, 0] = q(z['shrub'])
    img[j - j0, i - i0, 1] = q(z['h_3_6'])
    img[j - j0, i - i0, 2] = q(z['h_gt6'])
    h23 = np.clip(np.round(np.nan_to_num(z['h_2_3']) * 127.0), 0, 127).astype(np.uint8)
    img[j - j0, i - i0, 3] = np.where(src >= 2000, 128, 0).astype(np.uint8) | h23 | 1  # bit 7 lidar (else prior); 0-6 h_2_3; never 0 with data
    os.makedirs(OUT, exist_ok=True)
    img.tofile(f'{OUT}/cover.bin')
    meas = src >= 2000
    idx = {'format': 'stw-shrubs-cover/2', 'task': 'shrubs-0004', 'source': SRC + '/cells_filled.npz (data-pipeline-0015)',
           'face': GRID['face'], 'level': GRID['level'], 'ci0': GRID['ci0'] + i0, 'cj0': GRID['cj0'] + j0, 'ni': ni, 'nj': nj,
           'texel': 'u8 RGBA: R shrub 0.5-3 m, G h_3_6, B h_gt6 (shares x 255); A bit 7 lidar, bits 0-6 h_2_3 x 127 (low bit forced 1 so data is never 0)',
           'cells': int(len(i)), 'cells_measured': int(meas.sum()),
           'mean': {k: round(float(np.nanmean(z[k])), 4) for k in ['shrub', 'h_3_6', 'h_2_3', 'tree', 'bare']}}
    json.dump(idx, open(f'{OUT}/index.json', 'w'), indent=1)
    print(json.dumps(idx, indent=1))

if __name__ == '__main__':
    main()
