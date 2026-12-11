#!/usr/bin/env python3
"""Before/after contact sheet from `terrain-micro-harness stills` output.

    sheet.py OUT_DIR TAG FRAMES(comma) OUT.jpg [--width 640]

Rows: one path frame each (label: frame, D); columns: detail off, detail on.
Every image is labelled "standalone pass harness, not the live engine".
"""
import json
import sys

from PIL import Image, ImageDraw, ImageFont


def main():
    out, tag, frames, dst = sys.argv[1], sys.argv[2], [int(f) for f in sys.argv[3].split(",")], sys.argv[4]
    width = int(sys.argv[sys.argv.index("--width") + 1]) if "--width" in sys.argv else 640
    meta = {}
    for line in open(f"{out}/{tag}-stills.jsonl"):
        r = json.loads(line)
        meta[r["frame"]] = r
    font = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 15)
    big = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 17)
    tiles = []
    for f in frames:
        row = []
        for side in ("before", "after"):
            im = Image.open(f"{out}/{tag}-{f}-{side}.ppm").convert("RGB")
            h = round(im.height * width / im.width)
            row.append(im.resize((width, h), Image.LANCZOS))
        tiles.append((f, row))
    th = tiles[0][1][0].height
    head = 54
    sheet = Image.new("RGB", (2 * width + 6, head + len(tiles) * (th + 4)), (20, 20, 20))
    d = ImageDraw.Draw(sheet)
    d.text((8, 6), "terrain-micro-0002: standalone pass harness, not the live engine (real terrain, dive-orbit-to-summit path)", font=big, fill=(255, 255, 255))
    d.text((8, 30), "left: detail off (terrain only, recipe mean albedo)   right: terrain_micro.detail on   (same exposure per row)", font=font, fill=(200, 200, 200))
    for i, (f, row) in enumerate(tiles):
        y = head + i * (th + 4)
        for j, im in enumerate(row):
            sheet.paste(im, (j * (width + 6), y))
        dm = meta[f]["d_m"]
        label = f"frame {f}, D {dm:.2f} m" if dm >= 0.1 else f"frame {f}, D {dm * 100:.1f} cm"
        for j in range(2):
            d.rectangle((j * (width + 6) + 4, y + 4, j * (width + 6) + 190, y + 24), fill=(0, 0, 0))
            d.text((j * (width + 6) + 8, y + 6), label, font=font, fill=(255, 255, 0))
    sheet.save(dst, quality=88)
    print(dst, sheet.size)


if __name__ == "__main__":
    main()
