"""data-pipeline-0015 (rock1): v2_assemble.py for terrain/lidar_cover/v1 (all front cells 1,450 to 2,700 m). From data-pipeline-0012: assemble lidar_canopy/v2 (cells.npz + index.json). Per cell: the 2013 Wasatch L4 values where
valid (closest to the 2008 vv014 photo, same source as v1), else the 2023 USFS R4 D23 values. Overlap step reported."""
import glob, json, numpy as np
OUT = '/workspace/stw/derived/terrain/lidar_cover/v1'
COLS = ['j', 'i', 'lat', 'lon', 'class1', 'f_sma', 'cliff', 'tree', 'shrub', 'bare', 'tree_unfiltered', 'coverage', 'ground_dev_max_m',
        'ground_dev_gt1m_share', 'dtm_epoch', 'tile_offset_m', 'h_0p5_1', 'h_1_2', 'h_2_3', 'h_3_6', 'h_gt6']
def load(c):
    R = [np.load(t)['rows'] for t in sorted(glob.glob(f'{OUT}/tiles_{c}/*.npz')) if 'rows' in np.load(t).files]
    return np.concatenate(R) if R else np.zeros((0, len(COLS)))
A, D = load('w13'), load('d23')
key = lambda R: (R[:, 0].astype(np.int64) * 100000 + R[:, 1].astype(np.int64))
okr = lambda R: (R[:, 11] > 0.5) & np.isfinite(R[:, 7])
ka, kd = key(A), key(D)
va, vd = okr(A), okr(D)
allk = np.union1d(ka, kd)
ia = {k: n for n, k in enumerate(ka)}; idd = {k: n for n, k in enumerate(kd)}
rows, src = [], []
for k in allk:
    a, d = ia.get(k), idd.get(k)
    if a is not None and va[a]: rows.append(A[a]); src.append(2013)
    elif d is not None and vd[d]: rows.append(D[d]); src.append(2023)
    else: rows.append(A[a] if a is not None else D[d]); src.append(0)
R = np.array(rows); src = np.array(src); C = {c: R[:, n] for n, c in enumerate(COLS)}
valid = src > 0; flag = C['ground_dev_gt1m_share'] > 0.1
np.savez_compressed(f'{OUT}/cells.npz', **C, source=src, valid=valid, flag_epoch_mix=flag)
# overlap step (2023 minus 2013) on cells valid in both
both = [(ia[k], idd[k]) for k in np.intersect1d(ka, kd) if va[ia[k]] and vd[idd[k]]]
def step(sel):
    if not sel: return {'cells': 0}
    a = A[[p for p, _ in sel]]; d = D[[q for _, q in sel]]; o = {'cells': len(sel)}
    for n in ['tree', 'shrub', 'bare', 'h_3_6', 'h_gt6']:
        x = COLS.index(n); df = d[:, x] - a[:, x]
        o[n] = {'mean_2013': round(float(a[:, x].mean()), 3), 'mean_2023': round(float(d[:, x].mean()), 3), 'mean_diff': round(float(df.mean()), 3), 'rms_diff': round(float(np.sqrt((df ** 2).mean())), 3)}
    return o
ov = {'all': step(both), 'class1': step([(p, q) for p, q in both if A[p, 4] > 0.5])}
def summ(m):
    return {'cells': int(m.sum()), **{n: round(float(C[n][m].mean()), 3) for n in ['f_sma', 'bare', 'tree', 'shrub', 'h_0p5_1', 'h_1_2', 'h_2_3', 'h_3_6', 'h_gt6']}} if m.any() else {'cells': 0}
def win(a0, a1, b0, b1):
    m = (A[:, 4] > 0.5) & va & (A[:, 2] > a0) & (A[:, 2] < a1) & (A[:, 3] > b0) & (A[:, 3] < b1)
    return {'cells': int(m.sum()), **{n: round(float(A[m, COLS.index(n)].mean()), 3) for n in ['f_sma', 'bare', 'tree', 'shrub']}}
idx = {'format': 'stw-lidar-canopy/2', 'task': 'data-pipeline-0015', 'grid': 'geology rock/v2 diag.npz level-18 grid (j, i), all land cells of the box at 1,450 to 2,700 m',
       'columns': COLS + ['source', 'valid', 'flag_epoch_mix'],
       'units': 'as v1 (shares per map-view area over the cell centre +- 19 m; tree: highest multi-return point > 3 m per 1 m column; shrub 0.5 to 3 m; bare <= 0.5 m). h_*: shares of 1 m columns by highest multi-return height in (0.5,1], (1,2], (2,3], (3,6], > 6 m; h_0p5_1 + h_1_2 + h_2_3 = shrub, h_3_6 + h_gt6 = tree',
       'points': {'2013': 'USGS_LPC_UT_Wasatch_L4_2013_LAS_2016', '2023': 'NV_USFSR4_2_D23 (USFS Region 4)'},
       'source': '2013 where valid, else 2023; 0 = no valid lidar',
       'ground': '3DEP 1 m DTM; 2013 points: 2013 > 2020 > 2023 tiles, 2023 points: 2023 > 2020 > 2013; datum per 5 m block (median ground-point height) removed',
       'valid': 'coverage (1 m columns with points / 1444) > 0.5', 'box': [40.555, 40.735, -111.845, -111.700],
       'cells_total': int(len(R)), 'cells_valid': int(valid.sum()), 'cells_by_source': {int(s): int((src == s).sum()) for s in (0, 2013, 2023)},
       'class1_by_source': {int(s): int(((src == s) & (C['class1'] > 0.5)).sum()) for s in (0, 2013, 2023)},
       'tiles': {'w13': len(glob.glob(f'{OUT}/tiles_w13/*.npz')), 'd23': len(glob.glob(f'{OUT}/tiles_d23/*.npz'))},
       'flag_epoch_mix_cells': int((valid & flag).sum()),
       'summary': {'class1': summ(valid & (C['class1'] > 0.5)), 'other_rock': summ(valid & (C['class1'] < 0.5))},
       'overlap_2023_minus_2013': ov,
       'check_windows_v1': {'w1 (v1: 324 cells, f 0.50, bare 0.667, tree 0.234)': win(40.6590, 40.6644, -111.7830, -111.7759),
                            'w2 (v1: 54 cells, f 0.658, bare 0.631, tree 0.261)': win(40.6487, 40.6541, -111.7502, -111.7431)}}
json.dump(idx, open(f'{OUT}/index.json', 'w'), indent=1)
print(json.dumps({k: v for k, v in idx.items() if k not in ('columns', 'units', 'points', 'ground')}, indent=1))
