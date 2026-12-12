"""data-pipeline-0011: assemble the per-tile rows into cells.npz + index.json, reproduce windows 1 and 2."""
import glob, json, numpy as np
OUT = '/workspace/stw/derived/geology/lidar_canopy/v1'
COLS = ['j', 'i', 'lat', 'lon', 'class1', 'f_sma', 'cliff', 'tree', 'shrub', 'bare', 'tree_unfiltered', 'coverage', 'ground_dev_max_m', 'ground_dev_gt1m_share', 'dtm_epoch', 'tile_offset_m']
R = [np.load(t)['rows'] for t in sorted(glob.glob(f'{OUT}/tiles/*.npz')) if 'rows' in np.load(t).files]
R = np.concatenate(R); C = {c: R[:, k] for k, c in enumerate(COLS)}
good = (C['coverage'] > 0.5) & np.isfinite(C['tree'])
flag_epoch = (C['ground_dev_gt1m_share'] > 0.1)
np.savez_compressed(f'{OUT}/cells.npz', **{c: C[c] for c in COLS}, valid=good, flag_epoch_mix=flag_epoch)
def win(a0, a1, b0, b1, cls1=True):
    m = good & (C['lat'] > a0) & (C['lat'] < a1) & (C['lon'] > b0) & (C['lon'] < b1) & ((C['class1'] > 0.5) if cls1 else True)
    return {'cells': int(m.sum()), 'f_sma': round(float(C['f_sma'][m].mean()), 3), 'bare': round(float(C['bare'][m].mean()), 3), 'tree': round(float(C['tree'][m].mean()), 3), 'shrub': round(float(C['shrub'][m].mean()), 3)}
c1 = good & (C['class1'] > 0.5); c2 = good & (C['class1'] < 0.5)
summ = {k: {'cells': int(m.sum()), 'f_sma': round(float(C['f_sma'][m].mean()), 3), 'bare': round(float(C['bare'][m].mean()), 3), 'tree': round(float(C['tree'][m].mean()), 3), 'shrub': round(float(C['shrub'][m].mean()), 3),
            'bare_minus_f_by_rms': round(float(np.sqrt(((C['bare'][m] - C['f_sma'][m]) ** 2).mean())), 3)} for k, m in [('class1', c1), ('other_rock', c2)]}
ep = {int(e): int((good & (C['dtm_epoch'] == e)).sum()) for e in np.unique(C['dtm_epoch'])}
idx = {'format': 'stw-lidar-canopy/1', 'task': 'data-pipeline-0011', 'grid': 'geology rock/v2 level-18 cells (diag.npz j, i)',
       'columns': COLS, 'units': 'shares per map-view (horizontal) area over the cell centre +- 19 m; tree: highest multi-return point > 3 m above ground per 1 m cell; shrub 0.5 to 3 m; bare <= 0.5 m (includes grass, soil: an upper bound on rock)',
       'points': 'USGS 3DEP EPT USGS_LPC_UT_Wasatch_L4_2013_LAS_2016 (public domain), EPSG:3857, ellipsoidal Z',
       'ground': '3DEP 1 m DTM tiles (NAVD88), priority 2013 > 2020 > 2023, bilinear; datum: median ground-point height per 5 m block removed (about -16 m, geoid)',
       'epoch_mix': 'points 2013; DTM epoch per cell in dtm_epoch. ground_dev: departure of a 5 m block ground offset from its tile median; flag_epoch_mix where over 10% of the cell blocks depart > 1 m (real ground change between epochs, rockfall, or DTM error)',
       'valid': 'coverage (1 m cells with points / 1444) > 0.5',
       'box': [40.615, 40.685, -111.815, -111.735], 'cells_total': int(len(R)), 'cells_valid': int(good.sum()), 'flag_epoch_mix_cells': int((good & flag_epoch).sum()), 'dtm_epoch_cells': ep,
       'summary': summ,
       'check_windows': {'w1_west_face (was 324 cells: f 0.50, bare 0.667, tree 0.234, shrub 0.098)': win(40.6590, 40.6644, -111.7830, -111.7759),
                         'w2_east_face (was 54 cells: f 0.658, bare 0.631, tree 0.261, shrub 0.107)': win(40.6487, 40.6541, -111.7502, -111.7431)}}
json.dump(idx, open(f'{OUT}/index.json', 'w'), indent=1)
print(json.dumps({k: idx[k] for k in ['cells_total', 'cells_valid', 'flag_epoch_mix_cells', 'dtm_epoch_cells', 'summary', 'check_windows']}, indent=1))
