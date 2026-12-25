"""Flicker of consecutive frames: mean |f(t-1) - 2 f(t) + f(t+1)| of linear luminance over the mean
luminance, per horizontal band. Steady motion of a smooth image cancels; popping and shimmer do not.
Usage: flicker.py DIR [DIR ...]   (DIR holds shot-NNNNN.ppm of consecutive frames)"""
import sys, glob
import numpy as np
from PIL import Image

BANDS = 8
for d in sys.argv[1:]:
    files = sorted(glob.glob(d + "/shot-*.ppm"))
    y = [((np.asarray(Image.open(f).convert("RGB")) / 255.0) ** 2.2 @ [0.2126, 0.7152, 0.0722]).astype(np.float32) for f in files]
    dd = np.mean([np.abs(a - 2 * b + c) for a, b, c in zip(y, y[1:], y[2:])], axis=0)
    # the image's own detail: a sharper picture changes more for the same motion
    gx = np.mean([np.abs(np.diff(a, axis=1, append=a[:, -1:])) for a in y], axis=0)
    h = dd.shape[0] // BANDS
    b = lambda a: [a[k * h:(k + 1) * h].mean() for k in range(BANDS)]
    m = b(np.mean(y, axis=0))
    print(d, len(files), "frames, bands from the top")
    print("  flicker / mean  ", " ".join("%.4f" % (p / q) for p, q in zip(b(dd), m)))
    print("  flicker / detail", " ".join("%.3f" % (p / max(q, 1e-9)) for p, q in zip(b(dd), b(gx))))
