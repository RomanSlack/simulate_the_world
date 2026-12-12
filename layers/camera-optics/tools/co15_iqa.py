"""No-reference IQA check (camera-optics-0015): NIQE and BRISQUE (pyiqa, lower = more natural)
of images at 1920 px wide, top 45% of the frame only (sky and ranges; no foreground ground or
ballast).   python co15_iqa.py LABEL=PATH ...   (prints one line per image)"""
import sys

import pyiqa
import torch
from PIL import Image
from torchvision.transforms.functional import to_tensor

torch.set_num_threads(4)
metrics = {n: pyiqa.create_metric(n, device="cpu") for n in ("niqe", "brisque")}
for arg in sys.argv[1:]:
    lab, path = arg.split("=", 1)
    im = Image.open(path).convert("RGB")
    if im.width > 1920:
        im = im.resize((1920, round(im.height * 1920 / im.width)), Image.LANCZOS)
    im = im.crop((0, 0, im.width, int(im.height * 0.45)))
    x = to_tensor(im)[None]
    print(lab, {n: round(float(m(x)), 3) for n, m in metrics.items()}, flush=True)
