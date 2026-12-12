#!/usr/bin/env python3
"""clouds-0012: brightness of cloud pixels in linear radiance per still against a reference run
(same view, fixed exposure; usage: stepbias.py REF_DIR DIR...): shaded = darkest half, bright = top 30%."""
import json, sys
import numpy as np
from PIL import Image
N, K, X = 1.0976, 0.2343, 1.4677
def inv_dorf(y):
    kn = K ** N
    return (np.clip(y, 0, 0.999) * kn / (1 + kn - np.clip(y, 0, 0.999))) ** (1 / N) / X
def rad(d, s):
    f = [json.loads(l) for l in open(f'{d}/stats.jsonl') if '"type":"frame"' in l][-1]
    expo = 683.0 / (1.2 * 2.0 ** f['ev100'])
    img = np.asarray(Image.open(f'{d}/shot-{s}.png').convert('RGB')).astype(float) / 255
    return inv_dorf(img) / np.array(f['wb']) / expo, img
ref = sys.argv[1]
for s in ['00050', '00150', '00250', '00350']:
    r_ref, img = rad(ref, s)
    # cloud mask from the reference: blue not dominant, upper 60% of the frame
    m = (img[..., 2] - img[..., 0] < 0.12) & (img.sum(-1) > 1.2)
    m[int(0.6 * m.shape[0]):] = False
    y_ref = r_ref @ [0.2126, 0.7152, 0.0722]
    lo = m & (y_ref < np.percentile(y_ref[m], 50)) if m.sum() else m
    hi = m & (y_ref > np.percentile(y_ref[m], 70)) if m.sum() else m
    row = [s, int(m.sum())]
    for d in sys.argv[2:]:
        r, _ = rad(d, s)
        y = r @ [0.2126, 0.7152, 0.0722]
        row += [f'{d.split("/")[-1]} shaded {y[lo].mean() / y_ref[lo].mean() - 1:+.3f} bright {y[hi].mean() / y_ref[hi].mean() - 1:+.3f}']
    print(*row)
