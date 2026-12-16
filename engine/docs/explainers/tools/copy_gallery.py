"""Downscaled copies of our own gallery renders for the explainer (no reference photos).

Run: python3 docs/explainers/tools/copy_gallery.py
"""
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / "docs/explainers/img"
G10 = ROOT / "gallery/2026-12-10"
G11 = ROOT / "gallery/2026-12-11"

# (source, output name, max width, optional crop box)
JOBS = [
    (G10 / "392-s12-ladder-side60.jpg", "s12-ladder.jpg", 620, None),
    (G10 / "400-s13-ladder-a-cam-cpu-v2.jpg", "s13-ladder.jpg", 620, None),
    (G10 / "410-s14-approach-sage-side.jpg", "s14-approach.jpg", 1300, None),
    (G10 / "410-s14-hotspot-by-level.png", "s14-hotspot.png", 1100, None),
    (G11 / "640-trees-growth4-sheet.jpg", "growth4-sheet.jpg", 1200, None),
    (G10 / "290-world-state-two-trees.png", "two-trees.png", 900, None),
    (G10 / "370-s11-sheet-f0150.jpg", "s11-shadows.jpg", 1400, (0, 0, 1920, 270)),
]

for src, name, width, crop in JOBS:
    im = Image.open(src)
    if crop:
        im = im.crop(crop)
    if im.width > width:
        im = im.resize((width, round(im.height * width / im.width)), Image.LANCZOS)
    dst = OUT / name
    if dst.suffix == ".jpg":
        im.convert("RGB").save(dst, quality=82, optimize=True)
    else:
        im.save(dst, optimize=True)
    print(dst.name, im.size, dst.stat().st_size // 1024, "KB")
