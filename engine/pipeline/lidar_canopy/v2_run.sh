#!/bin/bash
# data-pipeline-0012 driver: hard cap 2 h from start. Pass 1 w13 on all tiles (3 workers), pass 2 d23 on tiles
# where any cell has 2013 coverage <= 0.5 (3 workers).
export PYTHONPATH=/workspace/pylib OMP_NUM_THREADS=4
cd /workspace; L=/workspace/stw/derived/geology/lidar_canopy/v2; mkdir -p $L
START=$(date +%s); END=$((START + 7200))
python3 v2_tiles.py nodes w13 && python3 v2_tiles.py nodes d23
for k in 0 1 2; do python3 v2_tiles.py work w13 $k 3 $((START + 5400)) > $L/w13_$k.log 2>&1 & done; wait
python3 - <<'PY'
import glob, json, numpy as np
L = '/workspace/stw/derived/geology/lidar_canopy/v2'; need = []
for t in sorted(glob.glob(f'{L}/tiles_w13/*.npz')):
    z = np.load(t); tx, ty = map(int, t.split('/')[-1][:-4].split('_'))
    if 'rows' not in z.files or (z['rows'][:, 11] <= 0.5).any(): need.append((tx, ty))
json.dump(need, open(f'{L}/d23_tiles.json', 'w')); print('d23 tiles', len(need), flush=True)
PY
for k in 0 1 2; do python3 v2_tiles.py work d23 $k 3 $END $L/d23_tiles.json > $L/d23_$k.log 2>&1 & done; wait
echo ALLDONE $(( ($(date +%s) - START) / 60 )) min
