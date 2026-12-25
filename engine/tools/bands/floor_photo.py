#!/usr/bin/env python3
"""Mean linear colour of open slopes, engine against photo, for FLOOR_MEAN 0 and 1.
  floor_photo.py VIEW ARM0.ppm ARM1.ppm [--photos DIR] [--sheet sheet.png]
VIEW: vv014 is the test. vv001 and vv009 are controls: their slopes are past 8.5 km, where the grass
canopy that carries the floor has faded out, so the arms must agree there (docs/research/bands/band-10-3cm.md, 7).
Exposure and white balance: one gain per channel that brings ARM0's sunlit rock to the photo's, used on
both arms; and as a second opinion one gain from the sky. Boxes are x0, y0, x1, y1 in photo pixels."""
import argparse
import numpy as np
from PIL import Image, ImageDraw

BOX = {
    "vv014": {"ground": [(10, 880, 100, 1000), (20, 1060, 160, 1160), (350, 1075, 540, 1180)],
              "rock": [(1340, 470, 1480, 600), (590, 440, 700, 540)], "sky": [(700, 120, 1300, 240)]},
    "vv001": {"ground": [(345, 882, 412, 940), (455, 880, 570, 925)],
              "rock": [(1725, 395, 1775, 490)], "sky": [(1250, 20, 1380, 60)]},
    "vv009": {"ground": [(700, 225, 860, 252)],
              "rock": [(908, 94, 945, 126)], "sky": [(420, 5, 560, 25)]},
}
YW = np.array([0.2126, 0.7152, 0.0722])


def lin(path, size=None):
    im = Image.open(path).convert("RGB")
    assert size is None or im.size == size, f"{path}: {im.size}, the photo is {size}"
    a = np.asarray(im).astype(float) / 255
    return np.where(a <= 0.04045, a / 12.92, ((a + 0.055) / 1.055) ** 2.4), im


def mean(a, boxes, shade=False):
    """Mean over the boxes; `shade`: without pixels under half the median (shadow, single trees)."""
    p = np.concatenate([a[y0:y1, x0:x1].reshape(-1, 3) for x0, y0, x1, y1 in boxes])
    if shade:
        y = p @ YW
        p = p[y > 0.5 * np.median(y)]
    return p.mean(0)


ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("view", choices=BOX)
ap.add_argument("arm0")
ap.add_argument("arm1")
ap.add_argument("--photos", default="/data/stw/refs/valley-view/photos")
ap.add_argument("--sheet")
a = ap.parse_args()
b = BOX[a.view]
photo, im = lin(f"{a.photos}/{a.view}.jpg")
arms = [lin(p, im.size)[0] for p in (a.arm0, a.arm1)]
if a.sheet:
    d = ImageDraw.Draw(im)
    for k, c in (("ground", "red"), ("rock", "yellow"), ("sky", "white")):
        for q in b[k]:
            d.rectangle(q, outline=c, width=3)
    im.save(a.sheet)
rock = mean(photo, b["rock"], True) / mean(arms[0], b["rock"], True)
sky = np.full(3, (mean(photo, b["sky"]) @ YW) / (mean(arms[0], b["sky"]) @ YW))
print(f"{a.view}: gain from rock {rock.round(3)}, from sky {sky[0]:.3f}")
moved = 0.0
for n, q in enumerate(b["ground"]):
    ph = mean(photo, [q], True)
    g = [mean(x, [q], True) for x in arms]
    moved = max(moved, abs((g[1] @ YW) / (g[0] @ YW) - 1))
    print(f" slope {n}: photo Y {ph @ YW:.4f} r/g {ph[0] / ph[1]:.2f} b/g {ph[2] / ph[1]:.2f} | arm 1 over arm 0: {(g[1] @ YW) / (g[0] @ YW):.3f}")
    for name, k in (("rock", rock), ("sky", sky)):
        for m in (0, 1):
            e = g[m] * k
            print(f"   matched on {name:<4} FLOOR_MEAN {m}: Y engine / photo {(e @ YW) / (ph @ YW):.3f}  r/g {e[0] / e[1]:.2f}  b/g {e[2] / e[1]:.2f}")
if moved < 0.01:
    print("The floor does not reach these slopes (the arms agree within 1%): this view cannot judge FLOOR_MEAN.")
