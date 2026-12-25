"""Hillshades of one steep reach: lidar, coarse (16 m Gaussian), coarse + form-creeks, coarse + falls.

    python falls_picture.py in c.npz E N SIZE IN.f32          channels for the test `paint` of falls.rs
    FALLS_IN=IN.f32 FALLS_OUT=OUT.f32 falls_test.sh paint --ignored
    python falls_picture.py out IN.f32 OUT.f32 PICTURE.jpg
"""
import sys

import numpy as np
import tifffile
from scipy.ndimage import gaussian_filter, gaussian_filter1d
from scipy.spatial import cKDTree

LIDAR = "/root/l6/lidar/usgs_3dep_1m/USGS_1M_12_x44y450_UT_StatewideNCentral_2020_A20.tif"


def groups(cyc, height, chainage, q):
    """The seven numbers of `Groups` at step count `q`: drop and length of the 16-step group before, here, after; height lost."""
    g = np.floor(q.astype("<f4") / 16)
    at = lambda k, v: np.interp((g + k) * 16, cyc, v)
    drop = [at(k, height) - at(k + 1, height) for k in (-1, 0, 1)]
    length = [at(k + 1, chainage) - at(k, chainage) for k in (-1, 0, 1)]
    return np.c_[np.stack(drop, 1), np.stack(length, 1), at(0, height) - np.interp(q, cyc, height)]


def make(npz, e, n, size, out):
    with tifffile.TiffFile(LIDAR) as t:
        p = t.pages[0]
        tie, z = p.tags["ModelTiepointTag"].value, p.asarray().astype(np.float32)
    c0, r0 = int(e - tie[3]) - size // 2 - 64, int(tie[4] - n) - size // 2 - 64
    z = z[r0:r0 + size + 128, c0:c0 + size + 128].astype(float)
    coarse = gaussian_filter(z, 16)[64:-64, 64:-64]
    z = z[64:-64, 64:-64]
    e0, n0 = tie[3] + c0 + 64, tie[4] - r0 - 64
    d = np.load(npz)
    r, s = d["rows"], d["sec"][:, 0, 64].astype(float)
    k = np.where((np.abs(r[:, 2] - e) < size) & (np.abs(r[:, 3] - n) < size))[0]
    ch = np.unique(r[k, 0], return_counts=True)
    k = k[r[k, 0] == ch[0][ch[1].argmax()]]
    r, w = r[k], gaussian_filter1d(s[k], 16, mode="nearest")
    slope = gaussian_filter1d(-np.gradient(w), 8, mode="nearest").clip(0.002)
    length = np.maximum(gaussian_filter1d(r[:, 4], 8, mode="nearest"), 0.5)
    cyc = np.cumsum(1 / length)
    X, Y = np.meshgrid(e0 + np.arange(size) + 0.5, n0 - np.arange(size) - 0.5)
    dist, i = cKDTree(r[:, 2:4]).query(np.c_[X.ravel(), Y.ravel()])
    tx, ty = np.gradient(gaussian_filter1d(r[:, 2], 6)), np.gradient(gaussian_filter1d(r[:, 3], 6))
    dx, dy = X.ravel() - r[i, 2], Y.ravel() - r[i, 3]
    l = np.hypot(tx, ty)[i]
    along, side = (dx * tx[i] + dy * ty[i]) / l, dx * ty[i] - dy * tx[i]
    along = along.clip(-0.7, 0.7)
    line = w[i] - slope[i] * along
    ci, cj = (n0 - r[:, 3]).astype(int).clip(0, size - 1), (r[:, 2] - e0).astype(int).clip(0, size - 1)
    fill = gaussian_filter1d(coarse[ci, cj] - w, 8, mode="nearest")
    here = cyc[i] + along / length[i]
    near = groups(cyc, w, r[:, 1], here)
    v = np.c_[X.ravel() - e0, Y.ravel() - n0, here, length[i], np.copysign(dist, side), length[i] / 2,
              np.full(len(i), 0.2), slope[i], coarse.ravel() - line, fill[i], near].astype("<f4")
    v.tofile(out)
    np.savez(out + ".npz", z=z, coarse=coarse, at=[e, n, slope.mean(), slope.max(), fill.mean()])
    print("chain", len(k), "stations, runs to", r[-1, 2:4] - r[0, 2:4], "slope", slope.mean(), slope.max(), "fill", fill.min(), fill.mean(), "water falls", w[0] - w[-1])


def shade(h, light=(0.4, 1, 0.9)):
    gy, gx = np.gradient(h)
    l = np.array(light) / np.linalg.norm(light)
    return ((-gx * l[0] + gy * l[1] + l[2]) / np.sqrt(1 + gx**2 + gy**2)).clip(0, 1)


def show(a, b, jpg):
    from PIL import Image, ImageDraw
    d = np.load(a + ".npz")
    z, c = d["z"], d["coarse"]
    dh = np.fromfile(b, "<f4").reshape(*z.shape, 4)
    rows = [("lidar 1 m, %d %d" % tuple(d["at"][:2]), z), ("coarse, 16 m", c), ("coarse + creeks", c + dh[..., 0]), ("coarse + creeks + falls", c + dh[..., 1])]
    k = 900 // z.shape[0]
    im = Image.new("RGB", (2 * z.shape[1] * k + 8, 2 * (z.shape[0] * k + 26)), "white")
    for q, (name, h) in enumerate(rows):
        x, y = (q % 2) * (z.shape[1] * k + 8), (q // 2) * (z.shape[0] * k + 26)
        im.paste(Image.fromarray((shade(h) * 255).astype(np.uint8)).resize((z.shape[1] * k, z.shape[0] * k), Image.BICUBIC), (x, y + 26))
        ImageDraw.Draw(im).text((x + 6, y + 7), name, fill="black")
    im.save(jpg, quality=86)
    m = 20
    print("rms of what each adds, m:", [round(float((h - c)[m:-m, m:-m].std()), 3) for _, h in rows])


if sys.argv[1] == "in":
    make(sys.argv[2], float(sys.argv[3]), float(sys.argv[4]), int(sys.argv[5]), sys.argv[6])
else:
    show(*sys.argv[2:5])
