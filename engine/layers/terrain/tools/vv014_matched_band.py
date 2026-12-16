"""terrain-0024: vv014 lower band (rows 62 to 93%), render vs photo on the PHOTO's masks.

    python3 -I vv014_matched_band.py RENDER_STEM ...   (RENDER_STEM.png, solved pose, fixed exposure)

Uses canopy_band.py (trees-conifer-0019) for the DoRF inverse and segmentation; put it on sys.path.
Ratios of ratios are independent of exposure and of per-channel white balance.
"""
import sys, numpy as np
from PIL import Image
sys.path.insert(0, __import__("os").environ.get("CANOPY_BAND_DIR", "layers/trees-conifer/tools"))
import canopy_band as C
p8 = np.asarray(Image.open(C.PHOTO).convert("RGB"))
seg, _, _, _ = C.segment(p8)
H = p8.shape[0]; band = np.zeros(p8.shape[:2], bool); band[int(.62*H):int(.93*H)] = True
prad = C.inv_dorf(p8 / 255.0)
t = seg["terrain"] & band; lit = t & ~seg["shade"]; g = seg["green"] & band
nong = lit & ~seg["green"]
# photo-defined masks, eroded 3 px against misregistration
from scipy import ndimage
er = lambda m: ndimage.binary_erosion(m, iterations=3)
g, lit, nong = er(g), er(lit), er(nong)
print("photo masks in band: green", g.sum(), "lit", lit.sum(), "lit non-green", nong.sum())
for n in sys.argv[1:]:
    r8 = np.asarray(Image.open(n + ".png").convert("RGB")); rrad = C.inv_dorf(r8 / 255.0)
    rs, _, _, _ = C.segment(r8); rlit = rs["terrain"] & band & ~rs["shade"]; rg = rs["green"] & band
    own = rrad[rg].mean(0) / rrad[rlit].mean(0)
    m_g = rrad[g].mean(0) / prad[g].mean(0); m_l = rrad[lit].mean(0) / prad[lit].mean(0); m_n = rrad[nong].mean(0) / prad[nong].mean(0)
    print(f"{n:12s} own-mask green/lit {np.round(own,2)} | photo-mask green/lit {np.round(rrad[g].mean(0)/rrad[lit].mean(0),2)} (photo {np.round(prad[g].mean(0)/prad[lit].mean(0),2)}) | (render/photo on photo-green)/(render/photo on photo-lit) {np.round(m_g/m_l,3)}  vs lit non-green {np.round(m_g/m_n,3)} | render rock% in photo-green px {rs['rock'][g].mean():.2f}")
