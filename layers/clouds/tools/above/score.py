#!/usr/bin/env python3
"""clouds-0015: three look scores for cumulus seen from above, same code for renders and photos.

  python3 -I score.py IMG [IMG ...]   -> one JSON line per image

Cloud mask: linear luminance above an Otsu threshold (on the image normalised by its own
p99.5) and saturation below 0.35, cleaned by a 3 px open/close; the frame is first resized to
1024 px wide so pixel scales compare. Approximate by design: it is the same mask for every image.

- edge_D: box-counting dimension of the mask boundary over boxes of 2 to 64 px (a smooth
  outline gives about 1.0 to 1.1, a cauliflower outline 1.2 to 1.4; Lovejoy 1982 measured
  1.35 for cloud perimeters from area-perimeter).
- edge_D_big: the same box dimension over boxes of 2 to 32 px, on the outlines of the big
  pieces only (3,000 px or more): the whole-frame edge_D is dominated by the count and size of
  small distant clouds, so it barely sees how eroded a cloud's edge is (clouds-0018).
- crevice: shadowed-crevice contrast inside the cloud, (p90 - p10) / p90 of linear luminance
  over the cloud mask eroded by 3 px; plus hp_rms, rms of luminance minus its 8 px Gaussian
  blur, divided by the cloud mean (fine relief).
- frags_near: connected cloud pieces of 4 to 300 px (at 1024 wide) within 40 px of a piece
  of 3,000 px or more, per 10,000 px of big-cloud area (clouds-0018: detached fragments next to
  the big clouds).
- lit_top: brightness of sunlit tops, cloud p95 / median of the non-cloud pixels (exposure
  cancels; the background is the ground or sea below, or sky when no ground shows).
"""
import json
import sys

import numpy as np
from PIL import Image, ImageFilter
from scipy.ndimage import distance_transform_edt, gaussian_filter, label


def lin(u8):
    c = u8.astype(np.float64) / 255.0
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def otsu(x):
    h, e = np.histogram(x, bins=256, range=(0.0, 1.0))
    p = h / max(h.sum(), 1)
    w = np.cumsum(p)
    m = np.cumsum(p * (e[:-1] + e[1:]) / 2)
    mt = m[-1]
    s = (mt * w - m) ** 2 / np.maximum(w * (1 - w), 1e-12)
    return (e[np.argmax(s)] + e[np.argmax(s) + 1]) / 2


def morph(mask, size, op):
    im = Image.fromarray((mask * 255).astype(np.uint8))
    f = ImageFilter.MaxFilter(size) if op == "dilate" else ImageFilter.MinFilter(size)
    return np.asarray(im.filter(f)) > 127


def box_dim(edge, sizes=(2, 4, 8, 16, 32, 64)):
    counts = []
    h, w = edge.shape
    for s in sizes:
        hh, ww = h // s * s, w // s * s
        b = edge[:hh, :ww].reshape(hh // s, s, ww // s, s).any(axis=(1, 3))
        counts.append(max(b.sum(), 1))
    k = np.polyfit(np.log(sizes), np.log(counts), 1)
    return -k[0]


def score(path):
    im = Image.open(path).convert("RGB")
    im = im.resize((1024, round(im.height * 1024 / im.width)), Image.LANCZOS)
    a = np.asarray(im)
    rgb = lin(a)
    lum = rgb @ np.array([0.2126, 0.7152, 0.0722])
    mx = rgb.max(axis=2)
    sat = np.where(mx > 0, (mx - rgb.min(axis=2)) / np.maximum(mx, 1e-6), 0)
    ln = np.clip(lum / max(np.percentile(lum, 99.5), 1e-6), 0, 1)
    t = otsu(ln)
    mask = (ln > t) & (sat < 0.35)
    mask = morph(morph(mask, 3, "erode"), 3, "dilate")
    mask = morph(morph(mask, 3, "dilate"), 3, "erode")
    frac = mask.mean()
    lab, n = label(mask)
    areas = np.bincount(lab.ravel())[1:]
    big = np.isin(lab, np.nonzero(areas >= 3000)[0] + 1)
    near = distance_transform_edt(~big) <= 40 if big.any() else np.zeros_like(mask)
    small_ids = np.nonzero((areas >= 4) & (areas <= 300))[0] + 1
    hit = np.unique(lab[near & np.isin(lab, small_ids)])
    frags = 1e4 * len(hit[hit > 0]) / max(big.sum(), 1)
    edge = mask & ~morph(mask, 3, "erode")
    D = box_dim(edge) if edge.sum() > 50 else float("nan")
    inner = morph(mask, 7, "erode")
    big_edge = big & ~morph(big, 3, "erode")
    Db = box_dim(big_edge, [2, 4, 8, 16, 32]) if big_edge.sum() > 200 else float("nan")
    out = {"img": path.split("/")[-1], "cloud_frac": round(float(frac), 3), "edge_D": round(float(D), 3), "frags_near": round(float(frags), 2), "edge_D_big": round(float(Db), 3)}
    if inner.sum() > 500 and (~mask).sum() > 500:
        L = lum[inner]
        p10, p50, p90, p95 = np.percentile(L, [10, 50, 90, 95])
        blur = gaussian_filter(lum, 8)
        hp = (lum - blur)[inner]
        out.update(
            crevice=round(float((p90 - p10) / p90), 3),
            hp_rms=round(float(hp.std() / L.mean()), 3),
            lit_top=round(float(p95 / max(np.median(lum[~mask]), 1e-6)), 2),
        )
    return out


if __name__ == "__main__":
    for p in sys.argv[1:]:
        print(json.dumps(score(p)))
