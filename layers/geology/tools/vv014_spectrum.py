"""Band power of log luminance on the vv014 cliff band (rock-dominated face box), photo vs renders.

DoG bands of ln(Y) at sigma 1..128 px (about 1 m/px at 6.5 km, fov 16.34 at 1920 px). Two masks:
  face  every terrain pixel in the box (rock, cracks, shade, trees)
  rock  lit rock pixels only (vv014_score segmentation), dilated-out edges excluded per band
Reports the std of each band; the photo row is the target.
"""
import sys
import numpy as np
from PIL import Image
from scipy import ndimage
sys.path.insert(0, __file__.rsplit('/', 1)[0])
from vv014_score import segment, PHOTO

BOX = (slice(200, 650), slice(700, 1400))
SIG = [1, 2, 4, 8, 16, 32, 64, 128]


def bands(path):
    rgb = np.asarray(Image.open(path).convert("RGB").resize((1920, 1285)))
    seg, labi, Y, _ = segment(rgb)
    lY = np.log(np.maximum(Y, 1e-4))
    t = seg["terrain"]
    # fill non-terrain with the terrain mean so the sky edge does not leak into the bands
    lY = np.where(t, lY, lY[t].mean())
    g = [ndimage.gaussian_filter(lY, s) for s in SIG]
    out = {}
    chans = {"face": lY, "rock": lY, "face_b*": labi[..., 2], "face_a*": labi[..., 1], "face_skew": lY}
    for name, m in (("face", t), ("rock", seg["rock"]), ("face_b*", t), ("face_a*", t), ("face_skew", t)):
        src = chans[name]
        src = np.where(t, src, src[t].mean())
        g = [ndimage.gaussian_filter(src.astype(np.float32), s, truncate=3.0) for s in SIG]
        mm = np.zeros_like(m)
        mm[BOX] = m[BOX]
        row = []
        for k in range(len(SIG) - 1):
            core = ndimage.binary_erosion(t, iterations=int(2 * SIG[k + 1])) if name == "face" else ndimage.binary_erosion(t, iterations=int(2 * SIG[k + 1]))
            sel = mm & core
            d = (g[k] - g[k + 1])[sel]
            if name == "face_skew":
                row.append(float(((d - d.mean()) ** 3).mean() / d.std() ** 3) if d.size > 500 else float("nan"))
            else:
                row.append(d.std() if d.size > 500 else float("nan"))
        out[name] = row
    return out


def main():
    paths = [str(PHOTO)] + sys.argv[1:]
    names = ["photo"] + [p.split("/")[-2] for p in sys.argv[1:]]
    cache = {}
    hdr = " ".join(f"{a}-{b}px".rjust(8) for a, b in zip(SIG[:-1], SIG[1:]))
    for which in ("face", "rock", "face_b*", "face_a*", "face_skew"):
        print(f"{which}: band std (ln Y; a*, b* in Lab units; skew unitless)  {hdr}")
        for n, p in zip(names, paths):
            if p not in cache:
                cache[p] = bands(p)
            r = cache[p][which]
            print(f"  {n:12s}" + " ".join(f"{x:8.4f}" for x in r))


if __name__ == "__main__":
    main()
