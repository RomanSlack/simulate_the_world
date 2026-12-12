"""Camera pose of a valley mountain photo (bench/mountains): terrain's skyline resection
(layers/terrain/tools/resect_photo.py) with a skyline finder that works on hazy distant ridges,
where sky and mountain are both blue and differ only in brightness (vv009: sky G+B 371, ridge 332).

Per column, from the top: the skyline is the first row where the 6-row mean of G+B drops more than
DROP below the mean of the 30 rows above it and the next 20 rows stay below too (a wire does not). Columns whose skyline is within 8 rows of the top
(summit cut by the frame) or below --max-row (foreground: trees, roofs) or outside --cols are
dropped. --roll R fixes the roll (deg) instead of fitting it: with a short or flat skyline a free
roll trades against the eye position (vv009 and vv001 came out at 8 to 11 deg roll, while their
poles and wall posts are vertical). Everything else is resect_photo.py's arguments.

  /data/stw/.venv/bin/python bench/mountains/resect.py --cols 0 1650 --max-row 230 -- \
      --photo vv009.jpg --dem truth_dem_5m.tif --focal-mm 10.8 --sensor-mm 6.17 --box ... --target ... --out pose.json
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "layers/terrain/tools"))
import resect_photo as R  # noqa: E402

DROP = 10.0


def skyline(path, c0, c1, max_row):
    img = np.asarray(Image.open(path).convert("RGB")).astype(np.float64)
    H, W = img.shape[:2]
    L = ndimage.uniform_filter1d(img[..., 1] + img[..., 2], 5, axis=1)
    cols, rows = [], []
    for x in range(max(c0, 0), min(c1, W)):
        col = L[:, x]
        cs = np.concatenate([[0.0], np.cumsum(col)])
        for y in range(8, min(max_row, H - 26)):
            above = (cs[y] - cs[max(y - 30, 0)]) / (y - max(y - 30, 0))
            below = (cs[y + 6] - cs[y]) / 6
            deep = (cs[y + 26] - cs[y + 6]) / 20  # thin wires and poles' tops do not hold the drop
            if below < above - DROP and deep < above - DROP:
                cols.append(x + 0.5); rows.append(float(y))
                break
    cols, rows = np.array(cols), np.array(rows)
    keep = rows > 8
    return W, H, cols[keep], rows[keep], None


def fixed_roll_fit(roll):
    import math
    from scipy import optimize

    def fit(cols, rows, W, H, f0, az_grid, hz, x0, free_focal):
        def res(p):
            az, el = R.rays(cols, rows, W, H, f0, p[0], p[1], roll)
            return (el - np.interp(az, az_grid, hz)) * math.radians(1) * f0
        r = optimize.least_squares(res, list(x0[:2]), loss="soft_l1", f_scale=3.0, x_scale=[0.1, 0.1])
        e = res(r.x)
        return [r.x[0], r.x[1], roll], float(np.sqrt(np.mean(e ** 2))), float(np.median(np.abs(e))), float(np.percentile(np.abs(e), 95))
    return fit


def main():
    a = sys.argv[1:]
    k = a.index("--")
    own, rest = a[:k], a[k + 1:]
    c0, c1 = int(own[own.index("--cols") + 1]), int(own[own.index("--cols") + 2])
    max_row = int(own[own.index("--max-row") + 1])
    R.photo_skyline = lambda p: skyline(p, c0, c1, max_row)
    if "--roll" in own:
        R.fit_angles = fixed_roll_fit(float(own[own.index("--roll") + 1]))
    sys.argv = [sys.argv[0]] + rest
    R.main()


if __name__ == "__main__":
    main()
