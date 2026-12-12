#!/usr/bin/env python3
"""trees-conifer-0034: photo / before / after crops of live-engine shots.

Usage: spire_sheet.py OUT.jpg VIEW BEFORE_PPM AFTER_PPM [PHOTO] --crop x0,y0,x1,y1 [--zoom 2]
Each row: the crop of photo (if given), before, after, upscaled with nearest neighbour.
"""
import sys

from PIL import Image, ImageDraw


def main():
    a = sys.argv[1:]
    crop = tuple(int(v) for v in a[a.index("--crop") + 1].split(","))
    zoom = int(a[a.index("--zoom") + 1]) if "--zoom" in a else 2
    pos = [x for i, x in enumerate(a) if not x.startswith("--") and (i == 0 or not a[i - 1].startswith("--"))]
    out, view, paths = pos[0], pos[1], pos[2:]
    labels = ["before", "after", "photo"][: len(paths)]
    tiles = []
    for p, lab in zip(paths, labels):
        im = Image.open(p).convert("RGB").crop(crop)
        im = im.resize((im.width * zoom, im.height * zoom), Image.NEAREST)
        ImageDraw.Draw(im).text((8, 8), f"{view} {lab}", fill=(255, 255, 0))
        tiles.append(im)
    if len(tiles) == 3:
        tiles = [tiles[2], tiles[0], tiles[1]]
    W = sum(t.width for t in tiles) + 6 * (len(tiles) - 1)
    sheet = Image.new("RGB", (W, tiles[0].height), (0, 0, 0))
    x = 0
    for t in tiles:
        sheet.paste(t, (x, 0))
        x += t.width + 6
    if sheet.width > 2400:
        f = 2400 / sheet.width
        sheet = sheet.resize((2400, int(sheet.height * f)), Image.LANCZOS)
    sheet.save(out, quality=88)


if __name__ == "__main__":
    main()
