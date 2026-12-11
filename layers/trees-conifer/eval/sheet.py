"""Contact sheet of colour renders: python sheet.py <out.jpg> <tag>[:label] ... [--tree k] [--crop]

Renders only (never reference photos). Each panel is tree k, view 0, from $TC_MEASURE/<tag>.
"""

import os
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

OUT = Path(os.environ.get("TC_MEASURE", Path(os.environ.get("STW_DATA", "/data/stw")) / "trees-conifer" / "measure"))


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    k = int(sys.argv[sys.argv.index("--tree") + 1]) if "--tree" in sys.argv else 0
    if "--tree" in sys.argv:
        args.remove(str(k))
    crop = "--crop" in sys.argv
    dst, items = args[0], args[1:]
    panels = []
    for it in items:
        tag, _, label = it.partition(":")
        im = Image.open(OUT / tag / f"t{k}-v0-col.ppm").convert("RGB")
        if crop:
            # lower-middle crown at full render resolution
            im = im.crop((312, 560, 712, 960)).resize((560, 560), Image.LANCZOS)
        else:
            im = im.crop((232, 20, 792, 1004)).resize((392, 689), Image.LANCZOS)
        panels.append((im, label or tag))
    w, h = panels[0][0].size
    sheet = Image.new("RGB", (w * len(panels), h + 34), (255, 255, 255))
    d = ImageDraw.Draw(sheet)
    try:
        font = ImageFont.truetype("DejaVuSans.ttf", 15)
    except OSError:
        font = ImageFont.load_default()
    for i, (im, label) in enumerate(panels):
        sheet.paste(im, (i * w, 34))
        d.text((i * w + 8, 8), label, fill=(20, 20, 20), font=font)
    sheet.save(dst, quality=88)
    print("wrote", dst, sheet.size)


if __name__ == "__main__":
    main()
