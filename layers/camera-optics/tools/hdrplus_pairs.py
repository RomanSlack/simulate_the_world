#!/usr/bin/env python3
"""Linear scene RGB vs the phone's finished JPEG, per HDR+ burst (camera-optics-0003).

    python3 -I hdrplus_pairs.py DATA_DIR OUT_DIR

For each burst in DATA_DIR (from hdrplus_fetch.py) writes OUT_DIR/<burst>.npz with, on the
same 1/8-resolution grid:
  lin  linear Rec.709 (D65) scene RGB from merged.dng: black level, lens-shading gain map
       (DNG OpcodeList2 GainMap), 2x2 Bayer binning, white balance to AsShotNeutral, then the
       DNG colour pipeline (ColorMatrix1/2 interpolated by the neutral's CCT, CameraCalibration,
       Bradford adaptation to D65). Scale arbitrary (the fit normalises by the meter).
  out  the phone's final.jpg decoded from sRGB to linear.
  meta EXIF and DNG values (BrightnessValue, exposure, ISO, f-number, BaselineExposure).
Files are written one burst at a time; existing outputs are skipped.
"""
import os
import struct
import sys

import numpy as np
import rawpy
import tifffile
from PIL import Image
from scipy import ndimage

XYZ_TO_709 = np.array([[3.2404542, -1.5371385, -0.4985314], [-0.9692660, 1.8760108, 0.0415560], [0.0556434, -0.2040259, 1.0572252]])
BRADFORD = np.array([[0.8951, 0.2664, -0.1614], [-0.7502, 1.7135, 0.0367], [0.0389, -0.0685, 1.0296]])
D65 = np.array([0.95047, 1.0, 1.08883])
F = 8  # final grid = full resolution / F


def rat(v):
    v = list(v)
    return np.array([v[i] / v[i + 1] for i in range(0, len(v), 2)])


def gain_maps(blob):
    """DNG 1.3 GainMap opcodes (ID 9) from an OpcodeList, big-endian."""
    (n,) = struct.unpack(">I", blob[:4])
    o, maps = 4, []
    for _ in range(n):
        oid, _ver, _flags, size = struct.unpack(">IIII", blob[o:o + 16])
        p = blob[o + 16:o + 16 + size]
        o += 16 + size
        if oid != 9:
            continue
        top, left, bottom, right, plane, planes, rpitch, cpitch, nv, nh = struct.unpack(">10I", p[:40])
        sv, sh, ov, oh = struct.unpack(">4d", p[40:72])
        (mplanes,) = struct.unpack(">I", p[72:76])
        g = np.frombuffer(p[76:76 + 4 * nv * nh * mplanes], dtype=">f4").reshape(nv, nh, mplanes)[..., 0]
        maps.append(dict(top=top, left=left, rp=rpitch, cp=cpitch, nv=nv, nh=nh, sv=sv, sh=sh, ov=ov, oh=oh, g=g.astype(np.float64)))
    return maps


def apply_gain(raw, maps):
    h, w = raw.shape
    for m in maps:
        ys = np.arange(m["top"], h, m["rp"])
        xs = np.arange(m["left"], w, m["cp"])
        # Map coordinates are relative to the whole image (0..1).
        fy = np.clip(((ys + 0.5) / h - m["ov"]) / m["sv"], 0, m["nv"] - 1)
        fx = np.clip(((xs + 0.5) / w - m["oh"]) / m["sh"], 0, m["nh"] - 1)
        y0 = np.minimum(fy.astype(int), m["nv"] - 2)
        x0 = np.minimum(fx.astype(int), m["nh"] - 2)
        ty, tx = (fy - y0)[:, None], (fx - x0)[None, :]
        g = m["g"]
        gg = (g[y0][:, x0] * (1 - ty) * (1 - tx) + g[y0 + 1][:, x0] * ty * (1 - tx) + g[y0][:, x0 + 1] * (1 - ty) * tx + g[y0 + 1][:, x0 + 1] * ty * tx)
        raw[np.ix_(ys, xs)] *= gg
    return raw


def xy_to_cct(x, y):
    n = (x - 0.3320) / (0.1858 - y)  # McCamy 1992
    return 449 * n ** 3 + 3525 * n ** 2 + 6823.3 * n + 5520.33


def cam_to_xyz(cm1, cm2, cc1, cc2, neutral):
    """Camera (white-balanced, neutral -> 1) to XYZ adapted to D65, DNG spec interpolation."""
    t1, t2 = 6504.0, 2856.0  # illuminants 21 (D65) and 17 (A)
    cct = 5000.0
    for _ in range(20):
        w = np.clip((1 / cct - 1 / t2) / (1 / t1 - 1 / t2), 0, 1)
        m = w * (cc1 @ cm1) + (1 - w) * (cc2 @ cm2)
        xyz = np.linalg.solve(m, neutral)
        x, y = xyz[0] / xyz.sum(), xyz[1] / xyz.sum()
        cct = float(np.clip(xy_to_cct(x, y), 2000, 20000))
    inv = np.linalg.inv(m)
    white = inv @ neutral
    white = white / white[1]
    # Bradford from the scene white to D65.
    s, d = BRADFORD @ white, BRADFORD @ D65
    cat = np.linalg.inv(BRADFORD) @ np.diag(d / s) @ BRADFORD
    return cat @ inv @ np.diag(neutral), cct


def block_mean(a, f):
    h, w = a.shape[0] // f * f, a.shape[1] // f * f
    a = a[:h, :w]
    return a.reshape(h // f, f, w // f, f, -1).mean(axis=(1, 3))


def logy(a):
    return np.log(np.maximum(a @ np.array([0.2126729, 0.7151522, 0.072175]), 1e-6))


def ncc_shift(a, b):
    """Integer shift (dy, dx) such that b[y, x] ~ a[y + dy, x + dx], and its peak score."""
    a = (a - a.mean()) / (a.std() + 1e-9)
    b = (b - b.mean()) / (b.std() + 1e-9)
    H, W = a.shape[0] + b.shape[0], a.shape[1] + b.shape[1]
    c = np.fft.irfft2(np.fft.rfft2(a, (H, W)) * np.conj(np.fft.rfft2(b, (H, W))), (H, W))
    # Only shifts where b lies inside a.
    valid = c[: a.shape[0] - b.shape[0] + 1, : a.shape[1] - b.shape[1] + 1] if a.shape[0] >= b.shape[0] and a.shape[1] >= b.shape[1] else None
    if valid is None or valid.size == 0:
        return 0, 0, -1.0
    i = np.unravel_index(np.argmax(valid), valid.shape)
    return int(i[0]), int(i[1]), float(valid[i] / b.size)


def register(la, lb):
    """Scale s and offset so that lb[y, x] ~ la[y / s + dy, x / s + dx] (lb a zoomed crop of la).
    A 5% border of lb is left out so that s = 1 can still shift."""
    m = max(2, int(0.05 * min(lb.shape)))
    inner = lb[m:-m, m:-m]
    best = (1.0, 0.0, 0.0, -1.0)
    for s in np.arange(0.97, 1.6, 0.01):
        bs = ndimage.zoom(inner, 1 / s, order=1)
        if bs.shape[0] > la.shape[0] or bs.shape[1] > la.shape[1]:
            continue
        dy, dx, sc = ncc_shift(la, bs)
        if sc > best[3]:
            best = (float(s), dy - m / s, dx - m / s, sc)
    return best


def srgb_to_linear(v):
    return np.where(v <= 0.04045, v / 12.92, ((v + 0.055) / 1.055) ** 2.4)


def one(burst_dir):
    t = tifffile.TiffFile(os.path.join(burst_dir, "merged.dng"))
    p0 = t.pages[0]
    tags = {tg.name: tg.value for tg in p0.tags.values()}
    sub = p0.pages[0]
    stags = {tg.name: tg.value for tg in sub.tags.values()}
    cm1 = rat(tags["ColorMatrix1"]).reshape(3, 3)
    cm2 = rat(tags["ColorMatrix2"]).reshape(3, 3)
    cc1 = rat(tags.get("CameraCalibration1", (1, 1, 0, 1, 0, 1, 0, 1, 1, 1, 0, 1, 0, 1, 0, 1, 1, 1))).reshape(3, 3)
    cc2 = rat(tags.get("CameraCalibration2", (1, 1, 0, 1, 0, 1, 0, 1, 1, 1, 0, 1, 0, 1, 0, 1, 1, 1))).reshape(3, 3)
    neutral = rat(tags["AsShotNeutral"])
    ex = tags["ExifTag"]
    meta = dict(
        bv=float(ex["BrightnessValue"][0] / ex["BrightnessValue"][1]) if "BrightnessValue" in ex else np.nan,
        t=ex["ExposureTime"][0] / ex["ExposureTime"][1],
        n=ex["FNumber"][0] / ex["FNumber"][1],
        iso=float(ex["ISOSpeedRatings"]),
        baseline_ev=float(rat(tags.get("BaselineExposure", (0, 1)))[0]),
        orientation=int(tags.get("Orientation", 1)),
    )
    with rawpy.imread(os.path.join(burst_dir, "merged.dng")) as r:
        raw = r.raw_image.astype(np.float64)
        pat = r.raw_pattern
        black = np.array(r.black_level_per_channel, dtype=np.float64)
        white = float(r.white_level)
    bl = np.zeros_like(raw)
    for i in range(2):
        for j in range(2):
            bl[i::2, j::2] = black[pat[i, j]]
    raw = (raw - bl) / (white - bl)
    if "OpcodeList2" in stags:
        raw = apply_gain(raw, gain_maps(bytes(stags["OpcodeList2"])))
    cam = np.zeros((raw.shape[0] // 2, raw.shape[1] // 2, 3))
    cnt = np.zeros(3)
    for i in range(2):
        for j in range(2):
            c = {0: 0, 1: 1, 2: 2, 3: 1}[pat[i, j]]
            cam[..., c] += raw[i::2, j::2][: cam.shape[0], : cam.shape[1]]
            cnt[c] += 1
    cam /= cnt
    clipped = block_mean((cam.max(-1, keepdims=True) > 0.98).astype(np.float64), F // 2)[..., 0]
    cam = block_mean(cam / neutral, F // 2)
    m, cct = cam_to_xyz(cm1, cm2, cc1, cc2, neutral)
    lin = np.einsum("ij,hwj->hwi", XYZ_TO_709 @ m, cam)
    k = {6: -1, 8: 1, 3: 2}.get(meta["orientation"], 0)
    lin, clipped = np.rot90(lin, k), np.rot90(clipped, k)
    jpg = np.asarray(Image.open(os.path.join(burst_dir, "final.jpg")).convert("RGB"), dtype=np.float64) / 255.0
    out = block_mean(srgb_to_linear(jpg), F)
    # The finished JPEG can be a crop of the raw scaled back up (digital zoom, stabilisation
    # margin): register scale and shift on log luminance, then resample lin onto out's grid.
    s, dy, dx, corr = register(logy(lin), logy(out))
    def rng(d, n_lin, n_out):
        return max(0, int(np.ceil(-d * s))), min(n_out - 1, int(np.floor((n_lin - 1 - d) * s)))
    (y0, y1), (x0, x1) = rng(dy, lin.shape[0], out.shape[0]), rng(dx, lin.shape[1], out.shape[1])
    sl = (slice(y0, y1 + 1), slice(x0, x1 + 1))
    yy, xx = np.mgrid[sl].astype(np.float64)
    cy, cx = yy / s + dy, xx / s + dx
    co = [cy, cx]
    lin = np.stack([ndimage.map_coordinates(lin[..., c], co, order=1) for c in range(3)], -1)
    clipped = ndimage.map_coordinates(clipped, co, order=1)
    out = out[sl]
    corr = float(np.corrcoef(logy(lin).ravel(), logy(out).ravel())[0, 1])
    meta.update(cct=cct, corr=corr, zoom=s, dy=dy, dx=dx)
    return lin.astype(np.float32), out.astype(np.float32), clipped.astype(np.float32), meta


def main():
    data, out = sys.argv[1], sys.argv[2]
    os.makedirs(out, exist_ok=True)
    for b in sorted(os.listdir(data)):
        d = os.path.join(data, b)
        dst = os.path.join(out, b + ".npz")
        if os.path.exists(dst) or not all(os.path.exists(os.path.join(d, f)) for f in ("merged.dng", "final.jpg")):
            continue
        try:
            lin, o, clipped, meta = one(d)
        except Exception as e:  # report and continue: one bad file must not stop the batch
            print(b, "failed", repr(e), flush=True)
            continue
        np.savez_compressed(dst, lin=lin, out=o, clipped=clipped, **{k: np.array(v) for k, v in meta.items()})
        print(b, {k: (round(v, 3) if isinstance(v, float) else v) for k, v in meta.items()}, flush=True)


if __name__ == "__main__":
    main()
