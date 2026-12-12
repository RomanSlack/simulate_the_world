"""geology-0006: the sub-cell rock score that ranks a cell's 16 x 16 sub-cells (2.4 m) for its mask.

Per 1 km UTM tile, at 1 m: s = P(bare | terrain shape), the model fitted by subcell_fit.py on the
feature DTM (2020 > 2023 > 2013 1 m, as terrain's pages); where the 2013 lidar measured the column
(chm1m/<tile>.npz from subcell_labels.py), s = 0.8 x the measured bare share (3 x 3 m mean) + 0.2 P
(P breaks ties between equally bare columns). The score handed to build_rock.py is
S = SCALE x logit(s averaged over the 2.4 m sub-cell): logit units scaled into the masks' 4-bit
margin range (2 deg steps, +-16), so P = 0.12 / 0.88 sit at the ends.
The masks still place the cell's n = round(256 f) highest-scoring sub-cells: f, and so the cell
mean (rule 4), is untouched; only the placement inside the cell changes.

score_cells(face, cells, ...) returns {(cj, ci): q16 [16][16]} for box cells (box-relative cj, ci),
sampling the tiles at the sub-cell centres (level 22 cell centres, ITRF2014 -> NAD83(2011) UTM 12N
as terrain's build_pages.py). Cells whose sub-cells leave the 1 m DTM get no entry."""
import os, sys
from concurrent.futures import ProcessPoolExecutor
import numpy as np
from scipy.ndimage import uniform_filter, map_coordinates
from pyproj import Transformer

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import subcell_fit as fitmod  # noqa: E402
import subcell_labels as labmod  # noqa: E402

SCALE = 8.0
EPOCH = 2020.0
D = labmod.OUT


def load_model(path):
    z = np.load(path)
    fitmod.ROUGH = "rough5" in [str(n) for n in z["names"]]  # the model's feature set
    return [np.asarray(k) for k in z["knots"]], z["w"], float(z["b"])


CLIFF = (42.0, 52.0)  # build_rock.py Q_CLIFF -+ Q_RAMP


def cliff_raster(q):
    """build_rock.py's per-sample cliff weight, smoothstep of q over CLIFF, at 1 m."""
    t = np.clip((q - CLIFF[0]) / (CLIFF[1] - CLIFF[0]), 0.0, 1.0)
    return (t * t * (3 - 2 * t)).astype(np.float32)


def tile_score(arg, model, measured=True, rank="p"):
    """1 m score S over the tile plus margin (rows north to south), its ux0, uy1, and the measured share."""
    path = f"{D}/{arg}.npz"
    lab = None
    if os.path.exists(path):
        z = np.load(path)
        if "empty" not in z:
            lab, dtm, ux0, uy1 = z, z["dtm"], float(z["ux0"]), float(z["uy1"])
    if lab is None:
        ux0, uy1, n = labmod.grid(arg)
        cache = os.environ.get("STW_SUBCELL_DTM_CACHE", "")
        cp = f"{cache}/{arg}.npy"
        if cache and os.path.exists(cp):
            dtm = np.load(cp)
        else:
            dtm = labmod.read_dtm(ux0, uy1, n, labmod.FEATURE_ORDER)
            if cache:
                os.makedirs(cache, exist_ok=True)
                np.save(cp + f".{os.getpid()}.npy", dtm)
                os.replace(cp + f".{os.getpid()}.npy", cp)
    if not np.isfinite(dtm).any():
        return None
    F, q, ok = fitmod.features(dtm)
    if rank == "q":  # control: rock1's q (degrees) from the same 1 m DTM, masks extended everywhere
        S = uniform_filter(q.astype(np.float64), 3).astype(np.float32)
        S[~ok] = np.nan
        return S, ux0, uy1, 0.0, cliff_raster(q)
    knots, w, b = model
    n = dtm.shape[0]
    P = fitmod.predict(fitmod.basis(F.reshape(-1, F.shape[-1]), knots), w, b).reshape(n, n)
    s = P
    mshare = 0.0
    if measured and lab is not None:
        have = lab["have"].astype(np.float64)
        bare = ((lab["can"].astype(np.float32) <= 0.5) & lab["have"]).astype(np.float64)
        hv = uniform_filter(have, 3)
        share = uniform_filter(bare, 3) / np.maximum(hv, 1e-6)
        mm = hv > 0.5
        s = np.where(mm, 0.8 * share + 0.2 * P, P)
        mshare = float(mm[labmod.M:-labmod.M, labmod.M:-labmod.M].mean())
    s = uniform_filter(s, 3)  # about the 2.4 m sub-cell
    S = SCALE * np.log(np.clip(s, 1e-3, 1 - 1e-3) / np.clip(1 - s, 1e-3, 1))
    S[~ok] = np.nan
    return S.astype(np.float32), ux0, uy1, mshare, cliff_raster(q)


def _work(args):
    arg, keys, E, N, model_path, measured, rank = args
    r = tile_score(arg, load_model(model_path), measured, rank)
    if r is None:
        return arg, keys, None, 0.0, None
    S, ux0, uy1, msh, C = r
    col, row = E - ux0 - 0.5, uy1 - N - 0.5
    v = map_coordinates(np.nan_to_num(S, nan=np.inf), [row, col], order=1, mode="constant", cval=np.inf)
    c = map_coordinates(C, [row, col], order=1, mode="nearest")
    return arg, keys, v.reshape(-1, 16, 16), msh, c.reshape(-1, 256).mean(-1)


def score_cells(face, ci0, cj0, cells, model_path, measured=True, workers=16, log=print, rank="p"):
    """cells: array [k][2] of box-relative (cj, ci) at level 18. Returns ({(cj, ci): q16}, {(cj, ci): cliff share
    of the cell from the 1 m DTM})."""
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../terrain/tools"))
    from build_pages import cell_latlon
    itrf_to_nad = Transformer.from_crs("EPSG:7912", "EPSG:6319", always_xy=True, only_best=True)
    nad_to_utm = Transformer.from_crs("EPSG:6318", "EPSG:6341", always_xy=True)
    cj, ci = cells[:, 0], cells[:, 1]
    # cell centres -> tile, then every sub-cell of the cell sampled from that tile (+-40 m margin covers
    # the 19 m half-cell)
    la, lo = cell_latlon(face, 18, ci0 + ci, cj0 + cj)
    lo83, la83, _, _ = itrf_to_nad.transform(lo, la, np.full(la.shape, 2500.0), np.full(la.shape, EPOCH))
    E, N = nad_to_utm.transform(lo83, la83)
    tile = (np.floor(E / 1000).astype(int), np.floor(N / 1000).astype(int))
    sub = np.arange(16)
    jobs = []
    for t in sorted(set(zip(*tile))):
        k = np.nonzero((tile[0] == t[0]) & (tile[1] == t[1]))[0]
        I = (ci0 + ci[k])[:, None, None] * 16 + sub[None, None, :]
        J = (cj0 + cj[k])[:, None, None] * 16 + sub[None, :, None]
        I, J = np.broadcast_arrays(I, J)
        sla, slo = cell_latlon(face, 22, I.ravel(), J.ravel())
        a83, b83, _, _ = itrf_to_nad.transform(slo, sla, np.full(sla.shape, 2500.0), np.full(sla.shape, EPOCH))
        e, nn = nad_to_utm.transform(a83, b83)
        jobs.append((f"{t[0]}_{t[1]}", k, e, nn, model_path, measured, rank))
    out, cliff, msum, nt = {}, {}, 0.0, 0
    with ProcessPoolExecutor(workers) as ex:
        for arg, k, v, msh, cl in ex.map(_work, jobs):
            nt += 1
            if v is None:
                continue
            msum += msh
            good = np.isfinite(v).all((1, 2))
            for kk, vv, cc in zip(k[good], v[good], cl[good]):
                out[(int(cj[kk]), int(ci[kk]))] = vv
                cliff[(int(cj[kk]), int(ci[kk]))] = float(cc)
            if nt % 25 == 0:
                log(f"subcell: {nt}/{len(jobs)} tiles, {len(out)} cells scored")
    log(f"subcell: {len(out)} of {len(cells)} cells scored over {len(jobs)} tiles; measured-label area {msum:.1f} km2")
    return out, cliff
