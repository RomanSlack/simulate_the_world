"""The shipped split on real ground nobody fitted: Olympus beyond the fitted crop, 1 m lidar and NAIP classes.
  python cover_edges_real.py export DIR_WITH_PACKS OUT      then run the ignored test real_ground with EDGES=OUT
  python cover_edges_real.py picture OUT PICTURE.jpg
"""
import sys
from cover_edges_fit import *
import cover_edges_fit as F
M, SIDE = 64, 512
F.CROP = (slice(300, 1836), slice(1840, 2976))  # the fit used columns 300 to 1836
if sys.argv[1] == "export":
    os.chdir(sys.argv[2]); out = sys.argv[3]; z = np.load("pack_olympus.npz"); d = (z["d"][F.CROP] / 50.0).astype("f4")
    x, y, ok = load("pack_olympus.npz"); best = None
    for r in range(64, d.shape[0] - SIDE - 64, 64):  # the window with most mixed blocks of bare ground
        for c in range(64, d.shape[1] - SIDE - 64, 64):
            b = (y[r:r + SIDE, c:c + SIDE] < 2) & ok[r:r + SIDE, c:c + SIDE]; k = b.reshape(16, 32, 16, 32).mean((1, 3)); v = ((k > .15) & (k < .7)).sum() * ok[r:r + SIDE, c:c + SIDE].mean() ** 2
            if best is None or v > best[0]: best = (v, r, c)
    _, r, c = best; print("window row, column in the crop", r, c)
    d[r - M:r + SIDE + M, c - M:c + SIDE + M].tofile(out + ".ground"); np.where(ok, y, 255)[r:r + SIDE, c:c + SIDE].astype("u1").tofile(out + ".cover")
else:
    from PIL import Image
    n = SIDE + 2 * M; h = np.fromfile(sys.argv[2] + ".ground", "f4").reshape(n, n); y = np.fromfile(sys.argv[2] + ".cover", "u1").reshape(SIDE, SIDE); p = np.fromfile(sys.argv[2] + ".split", "f4").reshape(SIDE, SIDE, 5)
    gy, gx = np.gradient(h); s = np.clip((0.5 * gx + 0.5 * gy + 0.7) / np.sqrt(1 + gx**2 + gy**2), 0.05, 1)[M:-M, M:-M, None]
    C = np.array([[205, 190, 180], [190, 150, 100], [200, 185, 110], [130, 160, 80], [50, 90, 40]]) / 255.0
    a = np.where((y < 5)[..., None], C[np.minimum(y, 4)], 0.0); im = np.concatenate([a, np.ones((SIDE, 8, 3)), p @ C, np.ones((SIDE, 8, 3)), np.ones((SIDE, SIDE, 3)) * 0.8], 1); sh = np.concatenate([s, np.ones((SIDE, 8, 1)), s, np.ones((SIDE, 8, 1)), s], 1)
    Image.fromarray((np.clip(im * (0.25 + 0.95 * sh), 0, 1) * 255).astype("u1")).save(sys.argv[3], quality=88)
