"""Reference data of the stand module (src/stand).

  stand_lidar.py export OUT    1 m lidar canopy and ground tiles for `cargo run --example stand_lidar -- OUT`
  stand_lidar.py terrain       how much landform says about where trees stand inside a 36 m block
  stand_lidar.py plots         density, size and clustering in the Utah inventory plots

Inputs under $STW_DATA: derived/geology/lidar_canopy/v2/chm1m (USGS 3DEP Wasatch 2013),
raw/ecology/fia (USFS FIA DataMart, Utah).
"""
import collections, csv, io, os, struct, sys, zipfile
import numpy as np

DATA = os.environ.get("STW_DATA", "/data/stw")
CHM = f"{DATA}/derived/geology/lidar_canopy/v2/chm1m"
TILES = ["433_4500", "433_4501", "434_4500", "434_4501", "435_4500", "435_4501"]


def export(out):
    os.makedirs(out, exist_ok=True)
    for n in TILES:
        z = np.load(f"{CHM}/{n}.npz")
        with open(f"{out}/{n}.bin", "wb") as f:
            f.write(struct.pack("<ii", *z["can"].shape))
            f.write(z["can"].astype("<f4").tobytes() + z["dtm"].astype("<f4").tobytes())


def terrain():
    from scipy.ndimage import gaussian_filter, uniform_filter
    can, dtm = np.zeros((2080, 3080), np.float32), np.zeros((2080, 3080), np.float32)
    for n in TILES:
        z = np.load(f"{CHM}/{n}.npz")
        x, y = int(z["ux0"]) - 432960, 4502040 - int(z["uy1"])
        can[y:y + 1080, x:x + 1080], dtm[y:y + 1080, x:x + 1080] = z["can"], z["dtm"]
    k = 4
    blocks = lambda a, f: f(a.reshape(a.shape[0] // k, k, a.shape[1] // k, k), axis=(1, 3))
    g, top = blocks(dtm, np.mean), blocks(can, np.max)
    gy, gx = np.gradient(g, k)
    fy, fx = np.gradient(gaussian_filter(g, 3.5), k)
    slope, face = (np.degrees(np.arctan(np.hypot(a, b))) for a, b in ((gx, gy), (fx, fy)))
    conc = lambda r, s: np.clip((uniform_filter(g, 2 * r + 1) - g) * np.cos(np.radians(face)) / s, -1.5, 1.5)
    terms = {"hollow 8 m": conc(2, 0.5), "hollow 30 m": conc(7, 2.5), "hollow 100 m": conc(24, 9.0),
             "ledge": np.clip((face - slope) / 12, -1.5, 1.5), "north": np.clip(fy, -1, 1), "slope": slope}
    ok = np.zeros(g.shape, bool)
    ok[30:-30, 30:-30] = True
    ok &= (slope < 48) & (face < 50)  # steeper ground reads as canopy in a 1 m raster
    for name, y in (("5 m and more", top >= 5), ("14 m and more", top >= 14)):
        near = uniform_filter(y.astype(float), 9)  # share in the 36 m block: the offset
        for label, lo, hi in (("sparse", 0.02, 0.2), ("middling", 0.2, 0.6)):
            s = ok & (near > lo) & (near < hi)
            X = np.stack([(t[s] - t[s].mean()) / t[s].std() for t in terms.values()] + [np.ones(s.sum())], 1)
            Y, base = y[s].astype(float), np.log(near[s])
            b = np.zeros(X.shape[1])
            for _ in range(20):
                m = np.exp(np.clip(X @ b + base, -20, 1))
                b += np.clip(np.linalg.solve((X * m[:, None]).T @ X + 1e-3 * np.eye(len(b)), X.T @ (Y - m)), -1, 1)
            ll = lambda q: (Y * np.log(q) - q).sum()
            m, full = np.exp(X @ b + base), -Y.sum()
            print(f"{name}, {label} cover: deviance explained {1 - (full - ll(m)) / (full - ll(np.exp(base))):.3f};",
                  " ".join(f"{n} {v:+.2f}" for n, v in zip(terms, b)), "(per standard deviation)")


def plots():
    num = lambda x: float(x) if x else np.nan
    fia = f"{DATA}/raw/ecology/fia/"
    cond = {(r["PLT_CN"], r["CONDID"]): r for r in csv.DictReader(open(fia + "UT_COND.csv"))}
    trees = collections.defaultdict(list)
    for t in csv.DictReader(io.TextIOWrapper(zipfile.ZipFile(fia + "UT_TREE.zip").open("UT_TREE.csv"))):
        if t["STATUSCD"] == "1" and num(t["DIA"]) >= 5 and t["TPA_UNADJ"]:
            trees[(t["PLT_CN"], t["CONDID"])].append((num(t["DIA"]) * 2.54, num(t["HT"]) * 0.3048, num(t["TPA_UNADJ"]) * 2.471, t["SUBP"]))
    for name, a, b in (("spruce-fir", 260, 270), ("Douglas fir", 200, 204), ("aspen", 901, 902), ("pinyon-juniper", 180, 186), ("woodland hardwoods", 970, 980)):
        per_ha, dbh, cv, mean, var = [], [], [], 0.0, 0.0
        for k, c in cond.items():
            v = trees.get(k, [])
            if not a <= num(c["FORTYPCD"]) < b or num(c["CONDPROP_UNADJ"]) < 0.99 or int(c["INVYR"]) < 2000 or len(v) < 8:
                continue
            w, d, h = (np.array([t[q] for t in v]) for q in (2, 0, 1))
            per_ha.append(w.sum())
            dbh.append(np.sqrt((w * d * d).sum() / w.sum()))
            cv.append(np.nanstd(h) / np.nanmean(h))
            n = np.array([sum(t[3] == s for t in v) for s in "1234"], float)
            mean, var = mean + n.mean(), var + n.var(ddof=1)
        print(f"{name}: {len(per_ha)} plots, stems of 12.7 cm and more per ha {np.percentile(per_ha, [10, 50, 90]).round()},"
              f" quadratic mean diameter {np.median(dbh):.1f} cm, spread of height {np.median(cv):.2f}, subplot variance over mean {var / mean:.2f}")


if __name__ == "__main__":
    dict(export=export, terrain=terrain, plots=plots)[sys.argv[1]](*sys.argv[2:])
