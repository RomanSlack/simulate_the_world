"""Hillshades of lidar windows, traces in red.   python shade.py OUT.jpg SIZE_M TILE.tif E N [TILE.tif E N ...]"""
import json
import sys

import numpy as np
from PIL import Image, ImageDraw

from scan import tile


def shade(z, dx=1.0, sun=(-.6, .5, .62)):
    gy, gx = np.gradient(z, dx)
    v = (-gx * sun[0] + gy * sun[1] + sun[2]) / np.sqrt(1 + gx * gx + gy * gy)
    return (np.clip(v, 0, 1) * 255).astype(np.uint8)


if __name__ == "__main__":
    F = json.load(open("faults.json"))["features"]
    S, ims, last = int(sys.argv[2]), [], None
    for k in range(3, len(sys.argv), 3):
        if sys.argv[k] != last:
            last = sys.argv[k]
            h, dx, e0, n0 = tile(last)
        e, n = float(sys.argv[k + 1]) - S / 2, float(sys.argv[k + 2]) + S / 2
        c, r, m = int((e - e0) / dx), int((n0 - n) / dx), int(S / dx)
        im = Image.fromarray(shade(h[r:r + m, c:c + m], dx)).convert("RGB").resize((700, 700))
        d = ImageDraw.Draw(im)
        for a in F:
            for p in a["geometry"]["paths"]:
                q = [((x - e) * 700 / S, (n - y) * 700 / S) for x, y in p]
                if any(-300 < x < 1000 and -300 < y < 1000 for x, y in q):
                    d.line(q, fill=(255, 0, 0), width=1)
        d.text((5, 5), f"{sys.argv[k+1]} {sys.argv[k+2]} {S} m", fill=(255, 255, 0))
        ims.append(im)
    out = Image.new("RGB", (1410, 710 * ((len(ims) + 1) // 2)))
    for k, im in enumerate(ims):
        out.paste(im, (k % 2 * 710, k // 2 * 710))
    out.save(sys.argv[1], quality=80)
