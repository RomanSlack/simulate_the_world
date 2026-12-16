"""geology-0001: rock region colour in relative radiance: inverse DoRF (camera-optics frame_to_radiance.py)
per channel over the scorer's rock mask, for the photo and renders. Exposure cancels in b/r, g/r.
Usage: python3 -I rock_rad.py PHOTO_OR_FRAME.png ... (needs layers/lighting-gi/tools/vv014_score.py, on main)."""
import sys
from pathlib import Path
import numpy as np
from PIL import Image
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "lighting-gi/tools"))
from vv014_score import segment
N_DORF, K_DORF, X_DORF = 1.0976, 0.2343, 1.4677
def inv_dorf(y):
    kn = K_DORF ** N_DORF
    y = np.clip(y, 0, 0.999)
    return (y * kn / (1 + kn - y)) ** (1 / N_DORF) / X_DORF
for path in sys.argv[1:]:
    im = Image.open(path).convert("RGB")
    if im.size != (1920, 1285):
        im = im.resize((1920, 1285), Image.LANCZOS)
    a = np.asarray(im)
    seg = segment(a)[0]
    m = seg["rock"]
    rad = inv_dorf(a[m].astype(np.float64) / 255.0).mean(0)
    print(f"{path}: rock px {m.sum()} rad {rad.round(4)} b/r {rad[2]/rad[0]:.3f} g/r {rad[1]/rad[0]:.3f}")
