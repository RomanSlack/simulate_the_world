"""Size spectrum of dark/light texture in a view's foothill band, photo against renders.

Per box: log luminance (Rec. 709 of linearised sRGB), mean removed, then band-pass energy per
octave by differences of Gaussians (sigma 0.5, 1, 2, 4, 8, 16, 32 px: bands 1-2 ... 16-32 px of
Gaussian scale, about 2 to 64 px of feature size). Prints each octave's share of the total
and the peak octave, with metres per pixel at the box's median range when a range is given.

Usage: python3 -I texture_scale.py VIEW RENDER.ppm [RENDER2 ...] [--names a,b] [--out f.jsonl]
Boxes (photo pixels; renders share the resected framing): vv001 foothills behind the poles,
vv009 foothills between the trees, vv014 lower slopes.
"""
import argparse, json, os
import numpy as np
from PIL import Image
from scipy import ndimage

DATA = os.environ.get('STW_DATA', '/data/stw')
BOX = {'vv001': (0, 674, 1640, 908), 'vv009': (700, 160, 1240, 280), 'vv014': (300, 830, 1500, 1190)}
SIG = [0.5, 1, 2, 4, 8, 16, 32]


def lum(path, size):
    im = Image.open(path).convert('RGB')
    if im.size != size:
        im = im.resize(size, Image.LANCZOS)
    c = np.asarray(im).astype(np.float64) / 255.0
    c = np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    return 0.2126 * c[..., 0] + 0.7152 * c[..., 1] + 0.0722 * c[..., 2]


def spectrum(Y, box):
    x0, y0, x1, y1 = box
    l = np.log(np.maximum(Y, 1e-4))
    g = [ndimage.gaussian_filter(l, s) for s in SIG]
    e = []
    m = np.zeros(Y.shape, bool); m[y0:y1, x0:x1] = True
    for a, b in zip(g[:-1], g[1:]):
        e.append(float(np.mean((a - b)[m] ** 2)))
    t = sum(e)
    return [round(x / t, 3) for x in e], t


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('view'); ap.add_argument('renders', nargs='*'); ap.add_argument('--names'); ap.add_argument('--out')
    a = ap.parse_args()
    photo = f'{DATA}/refs/valley-view/photos/{a.view}.jpg'
    size = Image.open(photo).size
    names = a.names.split(',') if a.names else a.renders
    rows = [('photo', photo)] + list(zip(names, a.renders))
    bands = [f'{2 * s:g}-{4 * s:g}px' for s in SIG[:-1]]
    for n, pth in rows:
        sh, tot = spectrum(lum(pth, size), BOX[a.view])
        r = {'view': a.view, 'name': n, 'bands': dict(zip(bands, sh)), 'peak': bands[int(np.argmax(sh))], 'total_energy': round(tot, 5)}
        print(json.dumps(r))
        if a.out:
            open(a.out, 'a').write(json.dumps(r) + '\n')


if __name__ == '__main__':
    main()
