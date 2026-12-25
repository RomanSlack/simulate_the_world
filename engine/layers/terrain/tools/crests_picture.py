"""Hillshade of a 512 m window: coarse, coarse + generator, lidar; and the skyline of one crest strip.

    python crests_picture.py BINARY TILE.npy WEST NORTH E N OUT.jpg KIND_test.npz   (or STRIPS.npz RANK for E N)
"""
import os
import subprocess
import sys

import numpy as np

sys.argv, args = [sys.argv[0], "none", "", ""], sys.argv[1:]
from crests_measure import coarse                                     # noqa: E402
from PIL import Image, ImageDraw                                      # noqa: E402


def shade(h):
    gy, gx = np.gradient(h)
    n = 1 / np.sqrt(gx * gx + gy * gy + 1)
    l = np.array([-.55, .55, .63])                                    # from the north-west
    v = np.clip((-gx * l[0] + gy * l[1] + l[2]) * n, 0, 1)
    return (30 + 215 * v).astype(np.uint8)


if __name__ == "__main__":
    import crests_strips as cs
    binary, tile, w0, n0, e, n, out, strips = args
    H = np.load(tile, mmap_mode="r")
    if e.endswith(".npz"):                                            # middle of the N-th sharpest test strip in it
        z = np.load(e)
        q = z["Q"]
        k = (2 * q[:, :, 24] - q[:, :, 16] - q[:, :, 32]).mean(1) * z["T"]
        i = np.argsort(-k)[int(n)]
        e, n = float(w0) + z["O"][i][0] + z["X"][i, 64, 24], float(n0) - z["O"][i][1] - z["Y"][i, 64, 24]
        print("window centre", round(e), round(n))
    x, y = int((float(e) - float(w0)) // 32 * 32) - 256, int((float(n0) - float(n)) // 32 * 32) - 256
    h = np.asarray(H[y:y + 512, x:x + 512], float)
    c = coarse(h)
    Y, X = np.mgrid[0:512, 0:512].astype(float)
    cs.records(cs.fields(c, x, y), Y, X, x, y).reshape(-1, 10).tofile("/root/l6/form-crests/pic.bin")
    subprocess.run([binary, "grid_from_file"], env=dict(os.environ, STW_CRESTS_IN="/root/l6/form-crests/pic.bin"), check=True, capture_output=True)
    raw = np.fromfile("/root/l6/form-crests/pic.bin.out", "<f4").reshape(512, 512)
    m = raw.reshape(16, 32, 16, 32).mean((1, 3))
    t = (np.arange(32) + .5) / 32
    b = 30 * t * t * (1 - t) ** 2
    made = c + raw - np.kron(m, np.outer(b, b))
    im = Image.fromarray(np.hstack([shade(a)[64:448, 64:448] for a in (c, made, h)])).resize((1536, 512), 1).convert("RGB")
    page = Image.new("RGB", (1536, 900), "white")
    page.paste(im, (0, 0))
    d = ImageDraw.Draw(page)
    for i, s in enumerate(("32 m cell means", "with crests.rs", "lidar 1 m")):
        d.text((i * 512 + 8, 8), s, fill="yellow")
    r, g = np.load(strips.replace("KIND", "real")), np.load(strips.replace("KIND", "made"))
    k = ((2 * r["Q"][:, :, 24] - r["Q"][:, :, 16] - r["Q"][:, :, 32]) / 64).mean(1)
    for row, i in enumerate(np.argsort(-k)[[1, 4, 9]]):               # skylines, same scale up and along
        lines = [a[i][:, 12:37].max(1) for a in (r["Q"], g["P"], r["P"])]
        base = np.mean(lines[0])
        for j, a in enumerate(lines):
            pts = [(j * 512 + 4 + q * 3.95, 585 + row * 115 - (v - base - 0) * 3.95) for q, v in enumerate(a)]
            d.line(pts, fill="black", width=2)
    d.text((8, 520), "Skylines of three crests, 128 m long, height not exaggerated: coarse, made, lidar", fill="black")
    page.save(out, quality=88)
