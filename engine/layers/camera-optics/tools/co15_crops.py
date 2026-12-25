"""100% crops side by side (camera-optics-0015): rows = crop regions, columns = images.

  python co15_crops.py OUT.jpg --img LABEL=PATH ... --crop NAME=X,Y ... [--size 320x240]
                                [--scale-to W]   # resize every image to width W before cropping

Crops are taken at the same pixel position in every image (images resized to a common width so a
matched render and its photo line up). Labels are drawn in the first row.
"""
import argparse

from PIL import Image, ImageDraw


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--img", action="append", required=True)
    ap.add_argument("--crop", action="append", required=True)
    ap.add_argument("--size", default="320x240")
    ap.add_argument("--scale-to", type=int, default=0)
    a = ap.parse_args()
    cw, ch = map(int, a.size.split("x"))
    imgs = []
    for s in a.img:
        lab, path = s.split("=", 1)
        im = Image.open(path).convert("RGB")
        if a.scale_to and im.width != a.scale_to:
            im = im.resize((a.scale_to, round(im.height * a.scale_to / im.width)), Image.LANCZOS)
        imgs.append((lab, im))
    crops = [(c.split("=")[0], tuple(map(int, c.split("=")[1].split(",")))) for c in a.crop]
    pad = 4
    sheet = Image.new("RGB", (len(imgs) * (cw + pad) + pad, len(crops) * (ch + pad) + pad + 18), (20, 20, 20))
    d = ImageDraw.Draw(sheet)
    for j, (lab, _) in enumerate(imgs):
        d.text((pad + j * (cw + pad) + 4, 3), lab, fill=(230, 230, 230))
    for i, (name, (x, y)) in enumerate(crops):
        for j, (lab, im) in enumerate(imgs):
            sheet.paste(im.crop((x, y, x + cw, y + ch)), (pad + j * (cw + pad), 18 + pad + i * (ch + pad)))
        d.text((pad + 4, 18 + pad + i * (ch + pad) + 4), name, fill=(255, 255, 0))
    sheet.save(a.out, quality=92)


if __name__ == "__main__":
    main()
