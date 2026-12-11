#!/usr/bin/env python3
"""S14 gallery images from out/s14 (contact sheets as JPG under 1 MB).

Usage: python3 make_gallery.py approach|compare|handoff|stills  [dest dir]
"""
import json, os, sys

from PIL import Image, ImageDraw, ImageFont

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../out/s14")
DEST = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../gallery/2026-12-10")


def font(sz):
    for p in ["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/TTF/DejaVuSans.ttf"]:
        if os.path.exists(p):
            return ImageFont.truetype(p, sz)
    return ImageFont.load_default()


def label(im, text, sz=18):
    d = ImageDraw.Draw(im)
    f = font(sz)
    d.rectangle([0, 0, d.textlength(text, font=f) + 10, sz + 8], fill=(0, 0, 0))
    d.text((5, 3), text, fill=(255, 255, 255), font=f)


def save_jpg(im, name, maxbytes=950_000):
    p = os.path.join(DEST, name)
    q = 90
    while True:
        im.save(p, quality=q, optimize=True)
        if os.path.getsize(p) < maxbytes or q < 40:
            break
        q -= 8
    print(p, os.path.getsize(p))


def sheet(cells, cols, cw, ch):
    rows = (len(cells) + cols - 1) // cols
    S = Image.new("RGB", (cols * cw, rows * ch), (20, 20, 20))
    for i, (path, txt) in enumerate(cells):
        if not os.path.exists(path):
            continue
        im = Image.open(path).convert("RGB").resize((cw, ch), Image.LANCZOS)
        label(im, txt, 16)
        S.paste(im, ((i % cols) * cw, (i // cols) * ch))
    return S


def approach(which="sage", sun="Side", name="410-s14-approach-sage.jpg"):
    ds = ["10000", "2000", "300", "50", "5", "0.3"]
    cells = [(os.path.join(OUT, "bands", f"{which}-{d}-{sun}-engine.png"), f"{d} m, engine LOD chain, {sun} sun") for d in ds]
    save_jpg(sheet(cells, 3, 640, 360), name)


def compare(which="sage", sun="Side", name="410-s14-engine-vs-ref.jpg"):
    cells = []
    for d in ["300", "50", "5", "0.3"]:
        cells.append((os.path.join(OUT, "bands", f"{which}-{d}-{sun}-engine.png"), f"{d} m engine"))
        cells.append((os.path.join(OUT, "bands", f"{which}-{d}-{sun}-ref.png"), f"{d} m brute force (L0 everywhere)"))
    save_jpg(sheet(cells, 2, 640, 360), name)


if __name__ == "__main__":
    what = sys.argv[1]
    if what == "approach":
        approach("sage", "Side", "410-s14-approach-sage-side.jpg")
        approach("oak", "Hot", "410-s14-approach-oak-hotspot.jpg")
    elif what == "compare":
        compare("sage", "Hot", "410-s14-engine-vs-ref-sage-hotspot.jpg")
        compare("oak", "Side", "410-s14-engine-vs-ref-oak-side.jpg")
