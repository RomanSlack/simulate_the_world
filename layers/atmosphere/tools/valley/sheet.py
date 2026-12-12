#!/usr/bin/env python3
"""Contact sheet of the Valley View stills (atmosphere-0013).

    sheet.py OUT.jpg TITLE ROW_LABEL:DIR [ROW_LABEL:DIR ...] [--ref FILE:LABEL ...]

Each row: the five standpoint views (shot-00100..01300.png) of one run, 480 px wide.
--ref adds a final row of reference photos (evaluation only, never the engine).
"""
import sys
from PIL import Image, ImageDraw, ImageFont

VIEWS = [(100, "owner 156"), (400, "Twin Peaks 136"), (700, "S 187 Point of Mtn"), (1000, "Oquirrhs 248"), (1300, "sun 234 / +48")]
W, H = 480, 270


def font(sz):
    for f in ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/TTF/DejaVuSans.ttf"):
        try:
            return ImageFont.truetype(f, sz)
        except OSError:
            pass
    return ImageFont.load_default()


def main():
    a = sys.argv[1:]
    out, title = a[0], a[1]
    rows, refs = [], []
    it = iter(a[2:])
    for x in it:
        if x == "--ref":
            refs.append(next(it))
        else:
            rows.append(x.split(":", 1))
    nrow = len(rows) + (1 if refs else 0)
    lab = 150
    sheet = Image.new("RGB", (lab + W * 5, 40 + nrow * (H + 4)), (20, 20, 20))
    d = ImageDraw.Draw(sheet)
    d.text((8, 8), title, fill=(230, 230, 230), font=font(20))
    f = font(15)
    for r, (label, path) in enumerate(rows):
        y = 40 + r * (H + 4)
        d.text((6, y + 6), label, fill=(230, 230, 230), font=f)
        for c, (fr, name) in enumerate(VIEWS):
            im = Image.open(f"{path}/shot-{fr:05d}.png").convert("RGB").resize((W, H), Image.LANCZOS)
            sheet.paste(im, (lab + c * W, y))
            if r == 0:
                d.text((lab + c * W + 6, y + 4), name, fill=(255, 255, 255), font=f)
    if refs:
        y = 40 + len(rows) * (H + 4)
        d.text((6, y + 6), "reference\nphotos\n(evaluation\nonly)", fill=(230, 230, 230), font=f)
        for c, x in enumerate(refs[:5]):
            p, name = x.split(":", 1)
            im = Image.open(p).convert("RGB")
            s = max(W / im.width, H / im.height)
            im = im.resize((int(im.width * s + 1), int(im.height * s + 1)), Image.LANCZOS)
            l, t = (im.width - W) // 2, (im.height - H) // 2
            sheet.paste(im.crop((l, t, l + W, t + H)), (lab + c * W, y))
            d.text((lab + c * W + 6, y + H - 22), name, fill=(255, 255, 255), font=f)
    sheet.save(out, quality=88)


if __name__ == "__main__":
    main()
