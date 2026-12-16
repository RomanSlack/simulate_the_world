"""geology-0006: 1 m labels and feature DTM per 1 km UTM tile, for the calibrated sub-cell rock rule.

Label: the 2013 lidar (USGS_LPC_UT_Wasatch_L4_2013, EPT on AWS), highest multi-return height above
ground per 1 m column, as forest1's chm_tile (trees-conifer-0029, crown_shape_chm.py): classes 7 and
18 (noise) dropped, ground = the 1 m DTM sampled bilinearly at each point, less the tile's median
ground-return offset. bare = can <= 0.5 m, canopy = can > 3 m (ADR 0025 decision 7).
Label ground DTM: 2013 L4 (same epoch as the points) > 2020 StatewideNCentral > 2023 SLCo.
Feature DTM: 2020 > 2023 > 2018 Central QL1 > 2013 > 2013 L3 > 2014 L5, terrain's page priority
(build_pages.py LIDAR) first, so the rule is fitted on the heights it is applied to. Both read as COG windows over /vsicurl (no downloads).

Writes $OUT/<tx>_<ty>.npz (pod: /workspace/stw/derived/geology/lidar_canopy/v2/chm1m), resumable:
  can  f16 [1080][1080]  highest multi-return height above ground, 0 where none (tile + 40 m margin)
  have bool             any point in the column
  gcount u8             ground returns per column
  dtm  f32              feature DTM (NaN where no 1 m source), rows north to south
  ux0, uy1              west and north edges of the grid (UTM 12N, m)
Usage: subcell_labels.py nodes TX_TY [TX_TY ...]  (walks the EPT hierarchy over the tiles' box once)
       subcell_labels.py run TX_TY [TX_TY ...]
Pod: PYTHONPATH=/workspace/pylib, under nice."""
import sys, os, json, urllib.request
from concurrent.futures import ThreadPoolExecutor
import numpy as np, laspy, rasterio
from rasterio.windows import from_bounds
from scipy.ndimage import map_coordinates
from pyproj import Transformer

OUT = os.environ.get("STW_CHM1M", "/workspace/stw/derived/geology/lidar_canopy/v2/chm1m")
# STW_EPT: another collection, e.g. USGS_LPC_UT_Central_QL1_B1_2018_LAS_2019 (Lone Peak validation)
EPT = f"https://s3-us-west-2.amazonaws.com/usgs-lidar-public/{os.environ.get('STW_EPT', 'USGS_LPC_UT_Wasatch_L4_2013_LAS_2016')}/"
TNM = "/vsicurl/https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/1m/Projects/"
M = 40  # margin, m: the 30 m TPI window plus slack
SRC = {  # name -> path pattern by 10 km tile (x, y: UTM km / 10, y the north edge)
    "2013": TNM + "UT_Wasatch_L4_2013/TIFF/USGS_one_meter_x{x}y{y}_UT_Wasatch_L4_2013.tif",
    "2020": TNM + "UT_StatewideNCentral_2020_A20/TIFF/USGS_1M_12_x{x}y{y}_UT_StatewideNCentral_2020_A20.tif",
    "2023": TNM + "UT_2023SaltLakeCo_C24/TIFF/USGS_1M_12_x{x}y{y}_UT_2023SaltLakeCo_C24.tif",
    # south of the Salt Lake County line (Lone Peak): no 2023 SLCo, the 2020 tiles stop short
    "2018": TNM + "UT_Central_QL1_B1_2018/TIFF/USGS_one_meter_x{x}y{y}_UT_Central_QL1_B1_2018.tif",
    "2013L3": TNM + "UT_Wasatch_L3_2013/TIFF/USGS_one_meter_x{x}y{y}_UT_Wasatch_L3_2013.tif",
    "2014L5": TNM + "UT_Wasatch_L5_2014/TIFF/USGS_one_meter_x{x}y{y}_UT_Wasatch_L5_2014.tif",
}
LABEL_ORDER = ("2018", "2020", "2023", "2013", "2013L3", "2014L5") if "2018" in EPT else ("2013", "2020", "2023", "2018", "2013L3", "2014L5")
FEATURE_ORDER = ("2020", "2023", "2018", "2013", "2013L3", "2014L5")
os.environ.setdefault("GDAL_DISABLE_READDIR_ON_OPEN", "EMPTY_DIR")
os.environ.setdefault("CPL_VSIL_CURL_ALLOWED_EXTENSIONS", ".tif")
to3857 = Transformer.from_crs(26912, 3857, always_xy=True)
fromw = Transformer.from_crs(3857, 26912, always_xy=True)


def grid(arg):
    tx, ty = map(int, arg.split("_"))
    return tx * 1000 - M, ty * 1000 + 1000 + M, 1000 + 2 * M  # ux0, uy1 (north), n


def read_dtm(ux0, uy1, n, order):
    """1 m DTM over [ux0, ux0 + n] x [uy1 - n, uy1], rows north to south, first source wins."""
    out = np.full((n, n), np.nan, np.float32)
    tiles = {(x // 10000, -(-y // 10000)) for x in (ux0, ux0 + n - 1) for y in (uy1 - n + 1, uy1)}
    for name in order:
        for (x, y) in sorted(tiles):
            try:
                with rasterio.open(SRC[name].format(x=x, y=y)) as r:
                    w = from_bounds(ux0, uy1 - n, ux0 + n, uy1, r.transform)
                    a = r.read(1, window=w, boundless=True, fill_value=-999999.0, out_shape=(n, n)).astype(np.float32)
            except rasterio.errors.RasterioIOError:
                continue
            a[(a < -1e4) | (a > 1e4)] = np.nan
            m = np.isnan(out) & np.isfinite(a)
            out[m] = a[m]
            if np.isfinite(out).all():
                return out
    return out


def nodes_mode(args):
    B = json.load(urllib.request.urlopen(EPT + "ept.json"))["bounds"]
    xs, ys = [], []
    for arg in args:
        ux0, uy1, n = grid(arg)
        for a in (ux0, ux0 + n):
            for b in (uy1 - n, uy1):
                p = to3857.transform(a, b); xs.append(p[0]); ys.append(p[1])
    X0, X1, Y0, Y1 = min(xs) - 50, max(xs) + 50, min(ys) - 50, max(ys) + 50

    def nbox(k):
        D, X, Y, _ = map(int, k.split("-")); s = (B[3] - B[0]) / 2 ** D
        return [B[0] + X * s, B[1] + Y * s, B[0] + (X + 1) * s, B[1] + (Y + 1) * s]
    found = {}

    def walk(h):
        for k, v in json.load(urllib.request.urlopen(EPT + f"ept-hierarchy/{h}.json")).items():
            a, b, c, d = nbox(k)
            if not (a < X1 and c > X0 and b < Y1 and d > Y0):
                continue
            if v == -1:
                if k != h:
                    walk(k)
            elif v > 0:
                found[k] = nbox(k)
    walk("0-0-0-0")
    os.makedirs(OUT, exist_ok=True)
    path = f"{OUT}/ept_nodes.json"
    old = json.load(open(path)) if os.path.exists(path) else {}
    old.update(found)
    json.dump(old, open(path, "w"))
    print(f"{len(found)} EPT nodes over {len(args)} tiles ({len(old)} cached)", flush=True)


def run(arg, nodes):
    path = f"{OUT}/{arg}.npz"
    if os.path.exists(path):
        return
    ux0, uy1, n = grid(arg)
    cs = [to3857.transform(a, b) for a in (ux0, ux0 + n) for b in (uy1 - n, uy1)]
    bx0, bx1 = min(c[0] for c in cs) - 5, max(c[0] for c in cs) + 5
    by0, by1 = min(c[1] for c in cs) - 5, max(c[1] for c in cs) + 5
    sel = [k for k, b in nodes.items() if b[0] < bx1 and b[2] > bx0 and b[1] < by1 and b[3] > by0]

    def fetch(k):
        las = laspy.read(urllib.request.urlopen(EPT + f"ept-data/{k}.laz", timeout=120))
        x, y = np.asarray(las.x), np.asarray(las.y)
        m = (x > bx0) & (x < bx1) & (y > by0) & (y < by1)
        return x[m], y[m], np.asarray(las.z)[m], np.asarray(las.classification)[m], np.asarray(las.number_of_returns)[m]
    with ThreadPoolExecutor(16) as ex:
        parts = list(ex.map(fetch, sel))
    if not parts or sum(len(p[0]) for p in parts) == 0:
        print(f"tile {arg}: no points", flush=True)
        np.savez_compressed(path, empty=np.array(1))
        return
    x, y, z, c, nr = (np.concatenate([p[i] for p in parts]) for i in range(5))
    k = (c != 7) & (c != 18)
    x, y, z, c, nr = x[k], y[k], z[k], c[k], nr[k]
    ux, uy = fromw.transform(x, y)
    col, row = ux - ux0, uy1 - uy
    m = (col >= 0) & (col < n) & (row >= 0) & (row < n)
    col, row, z, c, nr = col[m], row[m], z[m], c[m], nr[m]
    lab_dtm = read_dtm(ux0, uy1, n, LABEL_ORDER)
    g = map_coordinates(np.nan_to_num(lab_dtm, nan=-1e9), [row - 0.5, col - 0.5], order=1, mode="nearest")
    hag = z - g
    hag[(g < -1e8) | ~np.isfinite(hag)] = np.nan
    gr = (c == 2) & np.isfinite(hag)
    off = float(np.nanmedian(hag[gr])) if gr.any() else 0.0
    hag -= off
    I, J = col.astype(int), row.astype(int)
    v = np.isfinite(hag) & (nr > 1)
    can = np.zeros((n, n), np.float32)
    np.maximum.at(can, (J[v], I[v]), np.clip(hag[v], 0, 60))
    have = np.zeros((n, n), bool)
    have[J, I] = True
    gcount = np.zeros((n, n), np.int32)
    np.add.at(gcount, (J[gr], I[gr]), 1)
    dtm = read_dtm(ux0, uy1, n, FEATURE_ORDER)
    np.savez_compressed(path, can=can.astype(np.float16), have=have, gcount=np.minimum(gcount, 255).astype(np.uint8),
                        dtm=dtm, ux0=ux0, uy1=uy1, ground_offset=off)
    inner = (slice(M, M + 1000), slice(M, M + 1000))
    h = have[inner]
    print(f"tile {arg}: {len(sel)} nodes, coverage {h.mean():.2f}, bare {(can[inner][h] <= 0.5).mean():.2f}, "
          f"canopy {(can[inner][h] > 3).mean():.2f}, ground offset {off:+.2f} m, dtm valid {np.isfinite(dtm).mean():.2f}", flush=True)


if __name__ == "__main__":
    mode, args = sys.argv[1], sys.argv[2:]
    if mode == "nodes":
        nodes_mode(args)
    else:
        nodes = json.load(open(f"{OUT}/ept_nodes.json"))
        for a in args:
            run(a, nodes)
