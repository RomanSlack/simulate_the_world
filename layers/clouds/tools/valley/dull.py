#!/usr/bin/env python3
"""clouds-0012: cloud brightness and contrast in linear light: engine frames inverted to radiance at a fixed
exposure (camera-optics frame_to_radiance.py chain: DoRF, EV100, white balance) and photos
linearized as sRGB. Ratios to the clear-sky median of the same frame (the photos' exposure is
unknown). Masks: cloud = not blue-dominant and bright, sky = blue-dominant, upper 60%."""
import glob, json, sys
import numpy as np
from PIL import Image
N, K, X = 1.0976, 0.2343, 1.4677
def inv_dorf(y):
    kn = K ** N
    y = np.clip(y, 0, 0.999)
    return (y * kn / (1 + kn - y)) ** (1 / N) / X
def srgb_lin(c):
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
Y = np.array([0.2126, 0.7152, 0.0722])
def stats(lin, img):
    h = img.shape[0]
    up = np.zeros(img.shape[:2], bool); up[: int(0.6 * h)] = True
    cloud = up & (img[..., 2] - img[..., 0] < 0.12) & (img.mean(-1) > 0.45)
    sky = up & (img[..., 2] - img[..., 0] > 0.2)
    if cloud.sum() < 500 or sky.sum() < 500:
        return None
    y = lin @ Y
    s = np.median(y[sky]); c95 = np.percentile(y[cloud], 95); c10 = np.percentile(y[cloud], 10)
    return c95 / s, c10 / s, c95 / c10, float(np.percentile(lin[cloud] @ Y, 50))
def engine(d):
    f = [json.loads(l) for l in open(f'{d}/stats.jsonl') if '"type":"frame"' in l][-1]
    expo = 683.0 / (1.2 * 2.0 ** f['ev100'])
    out = []
    for p in sorted(glob.glob(f'{d}/shot-*.png')):
        img = np.asarray(Image.open(p).convert('RGB')).astype(float) / 255
        r = stats(inv_dorf(img) / np.array(f['wb']) / expo, img)
        if r: out.append(r)
    return np.array(out), f['ev100']
def photos(g):
    out = []
    for p in sorted(glob.glob(g)):
        im = Image.open(p).convert('RGB'); im.thumbnail((1600, 1600))
        img = np.asarray(im).astype(float) / 255
        r = stats(srgb_lin(img), img)
        if r: out.append(r)
    return np.array(out)
for d in sys.argv[1:]:
    if d.endswith('.jpg') or '*' in d:
        a = photos(d); tag = f'photos ({len(a)})'
    else:
        a, ev = engine(d); tag = f'{d} EV100 {ev:.1f} cloud median radiance {np.median(a[:, 3]):.4g} W m-2 sr-1 (Y)'
    m = np.median(a[:, :3], 0)
    print(f'{tag}: bright/sky {m[0]:.2f}  shaded/sky {m[1]:.2f}  bright/shaded {m[2]:.2f}')
