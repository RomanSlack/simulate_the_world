#!/usr/bin/env python3
"""S8b contact sheet for one build: sunlit zoom frames (top row, `at` mode, tag
<tag>) and matched-scale SEM-look and light-microscope-look renders (bottom
rows, out/s8b/micro-<tag>). Renders only: reference photos never go here.

Usage: make_sheet.py <tag> <out.jpg> [title]
"""
import os, sys

from PIL import Image, ImageDraw

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../out/s8b")
TS = [("0.4", "10 mm"), ("0.56", "1.6 mm"), ("0.7", "320 um"), ("0.84", "63 um"), ("0.98", "13 um")]
SEM = [("r00p0", "SEM look 0.52 um/px"), ("r02p0", "SEM look 1.7 um/px"), ("r06p0", "SEM look 0.95 um/px")]
LM = [("r08p0", "LM look 0.28 um/px"), ("r13p0", "LM look 0.37 um/px"), ("r07p0", "LM look 0.076 um/px")]


def main():
    tag, dst = sys.argv[1], sys.argv[2]
    title = sys.argv[3] if len(sys.argv) > 3 else tag
    tw, th = 384, 216
    sheet = Image.new("RGB", (tw * 5, 24 + th * 2 + 14 * 2), (20, 20, 20))
    d = ImageDraw.Draw(sheet)
    d.text((6, 6), title, fill=(235, 235, 235))
    y = 24
    for i, (t, lab) in enumerate(TS):
        im = Image.open(os.path.join(OUT, f"at_{t}-{tag}.png")).convert("RGB").resize((tw, th), Image.LANCZOS)
        sheet.paste(im, (i * tw, y))
        d.text((i * tw + 4, y + th - 14), lab, fill=(255, 255, 255))
    y += th + 14
    w2 = tw * 5 // 6
    h2 = int(w2 * 9 / 16)
    for i, (n, lab) in enumerate(SEM + LM):
        im = Image.open(os.path.join(OUT, f"micro-{tag}", f"{n}.png")).convert("RGB")
        W, H = im.size
        im = im.crop((W // 4, H // 4, W * 3 // 4, H * 3 // 4)).resize((w2, h2), Image.LANCZOS)
        sheet.paste(im, (i * w2, y))
        d.text((i * w2 + 4, y + h2 - 14), lab, fill=(255, 255, 0))
    sheet = sheet.crop((0, 0, tw * 5, y + h2))
    sheet.save(dst, quality=86)
    print(dst, os.path.getsize(dst) // 1024, "KB")


if __name__ == "__main__":
    main()
