"""shrubs metrics on vv014's lower slopes (layer README Metrics), alignment free.

Rows 65 to 92% of the frame, segmented by geology's vv014_score.segment (each image by its own
colours): lower_de = Delta E (CIE76) between the mean L*a*b* of lit vegetated pixels (green and
other) of render and photo; tan_share = other / (green + other); shade = shade share of
terrain; clump_band = DoG band energy (Gaussian sigma 1 px minus 4 px, about 2 to 8 px structure) of log
luminance on the lower-slope terrain, ratio render / photo.

Usage: python3 -I score_lower.py RENDER.ppm [RENDER2.ppm ...] [--names a,b] [--out scores.jsonl]
"""
import argparse, json, os, sys
from pathlib import Path
import numpy as np
from PIL import Image
from scipy import ndimage

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'geology/tools'))
from vv014_score import segment, PHOTO  # noqa: E402

R0, R1 = 0.65, 0.92


def band(Y, mask, s0, s1):
    """Energy of the luminance difference-of-Gaussians band (s0, s1 px) inside mask, over mean^2."""
    lY = np.log(np.maximum(Y, 1e-4))
    d = ndimage.gaussian_filter(lY, s0) - ndimage.gaussian_filter(lY, s1)
    m = ndimage.binary_erosion(mask, iterations=int(2 * s1))
    return float(np.mean(d[m] ** 2)) if m.sum() > 100 else float('nan')


def stats(path):
    img = np.asarray(Image.open(path).convert('RGB'))
    if img.shape[:2] != (1285, 1920):
        img = np.asarray(Image.fromarray(img).resize((1920, 1285), Image.LANCZOS))
    seg, labi, Y, _ = segment(img)
    H = img.shape[0]
    rows = np.zeros(Y.shape, bool)
    rows[int(R0 * H):int(R1 * H)] = True
    veg = (seg['green'] | seg['other']) & rows
    terr = seg['terrain'] & rows
    return {
        'lab': [round(float(labi[..., k][veg].mean()), 2) for k in range(3)],
        'tan_share': round(float((seg['other'] & rows).sum() / max(veg.sum(), 1)), 3),
        'shade_share': round(float((seg['shade'] & rows).sum() / max(terr.sum(), 1)), 3),
        'band_2_8': band(Y, terr, 1.0, 4.0),
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('renders', nargs='+')
    ap.add_argument('--names')
    ap.add_argument('--out')
    a = ap.parse_args()
    names = a.names.split(',') if a.names else a.renders
    ph = stats(PHOTO)
    print('photo', json.dumps(ph))
    for n, r in zip(names, a.renders):
        s = stats(r)
        s['lower_de'] = round(float(np.linalg.norm(np.array(s['lab']) - np.array(ph['lab']))), 2)
        s['clump_band_ratio'] = round(s['band_2_8'] / ph['band_2_8'], 3)
        s['name'] = n
        print(json.dumps(s))
        if a.out:
            with open(a.out, 'a') as f:
                f.write(json.dumps(s) + '\n')


if __name__ == '__main__':
    main()
