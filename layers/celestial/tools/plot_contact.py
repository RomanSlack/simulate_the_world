#!/usr/bin/env python3
"""Contact sheet of celestial-gpu contact frames (celestial-0007).

Each frame is f32 RGB radiance (W m^-2 sr^-1 per Rec.709 channel). Display exposure:
the frame's 50th percentile luminance to mid grey 0.18, but never so high that the
99.5th percentile passes 1 (night frames); a Reinhard-style curve with white at the
99.9th percentile; sRGB encoding. This is a preview, not camera-optics: each label gives
the exposure in EV relative to the engine's pre_exposure (mid grey 0.0625 in color.hdr).

  python3 tools/plot_contact.py <dir> <out.jpg>
"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw


def srgb(x):
    x = np.clip(x, 0.0, 1.0)
    return np.where(x <= 0.0031308, 12.92 * x, 1.055 * np.power(x, 1 / 2.4) - 0.055)


def tone(rad):
    """Display image and the exposure factor (display units per W m^-2 sr^-1)."""
    y = 0.2126 * rad[..., 0] + 0.7152 * rad[..., 1] + 0.0722 * rad[..., 2]
    pos = y[y > 0]
    if pos.size == 0:
        return np.zeros_like(rad), 1.0
    k = min(0.18 / np.percentile(pos, 50), 1.0 / np.percentile(pos, 99.5))
    x = rad * k
    white = max(np.percentile(y * k, 99.9), 1.0)
    return srgb(x * (1 + x / white**2) / (1 + x)), k


def main():
    d, out = Path(sys.argv[1]), sys.argv[2]
    meta = json.loads((d / "frames.json").read_text())
    w, h = meta["size"]
    tiles = []
    for f in meta["frames"]:
        rad = np.fromfile(d / f"{f['name']}.f32", dtype=np.float32).reshape(h, w, 3).astype(np.float64)
        disp, k = tone(rad)
        ev = np.log2(k / (f["pre_exposure"] * 0.18 / 0.0625))
        img = Image.fromarray((disp * 255 + 0.5).astype(np.uint8))
        draw = ImageDraw.Draw(img)
        drawn = f["drawn"]
        label = (f"{f['caption']}  [stars {'on' if drawn['stars'] else 'skipped'}, "
                 f"Milky Way {'on' if drawn['milky_way'] else 'skipped'}; preview {ev:+.1f} EV]")
        draw.rectangle([0, 0, img.width, 14], fill=(0, 0, 0))
        draw.text((4, 1), label, fill=(255, 255, 255))
        tiles.append(img)
    cols = 2
    rows = (len(tiles) + cols - 1) // cols
    tw, th = tiles[0].size
    sheet = Image.new("RGB", (cols * tw, rows * th), (32, 32, 32))
    for i, t in enumerate(tiles):
        sheet.paste(t, ((i % cols) * tw, (i // cols) * th))
    sheet.save(out, quality=88)
    print(out, sheet.size)


if __name__ == "__main__":
    main()
