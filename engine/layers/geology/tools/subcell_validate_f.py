"""geology-0006: independent check of the rock fraction f against a lidar collection the field did not use.

Per level-18 cell whose centre falls in the given tiles: the lidar's bare share (1 m columns with the
highest multi-return at or below 0.5 m) and tree share (above 3 m) over the centre +-19 m, as ADR 0025
decision 7, from chm1m-style tiles (subcell_labels.py with STW_EPT, e.g. the 2018 Central QL1 at
Lone Peak). Compares two fields' f on the same cells: f is rock and so at most bare (rock is bare), and
rock should avoid canopy. Reports the means, the share of cells breaking f <= bare + 0.1, f on
canopy cells (tree > 0.5), the rank correlation of f with bare, and f by bare-share bin.
Usage: subcell_validate_f.py CHM_DIR FIELD_A FIELD_B TILE [TILE ...]"""
import sys
import numpy as np
from pyproj import Transformer


def rank(a):
    r = np.empty(len(a)); r[np.argsort(a, kind="stable")] = np.arange(len(a)); return r


def main():
    chm, fa_dir, fb_dir, tiles = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
    A, B = np.load(f"{fa_dir}/diag.npz"), np.load(f"{fb_dir}/diag.npz")
    lat, lon, li = A["lat"], A["lon"], A["lith"]
    t = Transformer.from_crs(4326, 26912, always_xy=True)
    rows = []
    for tile in tiles:
        z = np.load(f"{chm}/{tile}.npz")
        if "empty" in z:
            print(f"{tile}: no points"); continue
        can, have = z["can"].astype(np.float32), z["have"]
        ux0, uy1 = float(z["ux0"]), float(z["uy1"])
        tx, ty = map(int, tile.split("_"))
        m = (lat > 40.4) & (lat < 40.7) & (lon > -111.9) & (lon < -111.6)
        J, I = np.nonzero(m)
        E, N = t.transform(lon[m], lat[m])
        k = (E >= tx * 1000) & (E < tx * 1000 + 1000) & (N >= ty * 1000) & (N < ty * 1000 + 1000)
        for j, i, e, n in zip(J[k], I[k], E[k], N[k]):
            c, r = int(e - ux0), int(uy1 - n)
            s = (slice(r - 19, r + 19), slice(c - 19, c + 19))
            h = have[s]
            if h.mean() < 0.5:
                continue
            cv = can[s][h]
            rows.append((A["f"][j, i], B["f"][j, i], (cv <= 0.5).mean(), (cv > 3).mean(), li[j, i]))
    R = np.array(rows)
    print(f"cells {len(R)} (bedrock {int((R[:, 4] >= 2).sum())})")
    for name, col in (("A " + fa_dir.rstrip("/").split("/")[-1], 0), ("B " + fb_dir.rstrip("/").split("/")[-1], 1)):
        f, bare, tree = R[:, col], R[:, 2], R[:, 3]
        rc = np.corrcoef(rank(f), rank(bare))[0, 1] if f.std() > 0 else float("nan")
        bins = [(0, .3), (.3, .6), (.6, .8), (.8, .95), (.95, 1.01)]
        fb = " ".join(f"{lo:.2f}-{min(hi, 1):.2f}:{f[(bare >= lo) & (bare < hi)].mean():.3f}" for lo, hi in bins if ((bare >= lo) & (bare < hi)).any())
        print(f"{name}: f mean {f.mean():.3f} (bare {bare.mean():.3f}, tree {tree.mean():.3f}); f > bare + 0.1 on "
              f"{(f > bare + 0.1).mean():.3f} of cells; f on canopy cells (tree > 0.5) {f[tree > 0.5].mean() if (tree > 0.5).any() else float('nan'):.3f}; "
              f"rank corr(f, bare) {rc:.3f}\n   f by bare share: {fb}")


if __name__ == "__main__":
    main()
