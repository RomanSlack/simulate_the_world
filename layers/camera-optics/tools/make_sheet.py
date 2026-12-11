#!/usr/bin/env python3
"""Contact sheet of `optics-demo pairs` output: camera (left) vs eye (right) per moment.

Usage: python3 make_sheet.py <pairs dir> <out.jpg> [panel width]
"""
import json
import os
import sys

from PIL import Image, ImageDraw

src, dst = sys.argv[1], sys.argv[2]
pw = int(sys.argv[3]) if len(sys.argv) > 3 else 480
ph = pw * 9 // 16
rows = [json.loads(l) for l in open(os.path.join(src, "pairs.jsonl"))]
head, cap = 34, 30
sheet = Image.new("RGB", (2 * pw + 6, head + len(rows) * (ph + cap)), (18, 18, 18))
d = ImageDraw.Draw(sheet)
d.text((8, 4), "camera observer (handheld auto: f/4, 1/8000 to 1/30 s, ISO 100 to 12,800)", fill=(230, 230, 230))
d.text((pw + 14, 4), "eye observer (fully adapted, display peak 200 cd/m2)", fill=(230, 230, 230))
d.text((8, 18), "same HDR frame in absolute units, demo sky (not the atmosphere layer)", fill=(150, 150, 150))
for r in rows:
    y = head + r["i"] * (ph + cap)
    for k, name in enumerate(["camera", "eye"]):
        im = Image.open(os.path.join(src, f"{r['i']}-{name}.ppm")).convert("RGB").resize((pw, ph), Image.LANCZOS)
        sheet.paste(im, (k * (pw + 6), y + cap))
    d.text((8, y + 3), f"{r['label']}: metered {r['metered_cd_m2']:.2g} cd/m2", fill=(235, 235, 235))
    d.text(
        (8, y + 16),
        f"f/{r['f_number']:g} {r['shutter_s']:.4f} s ISO {r['iso']:.0f} (EV100 {r['ev100']:.1f})",
        fill=(170, 170, 170),
    )
    d.text(
        (pw + 14, y + 16),
        f"adapted {r['eye_adapt_cd_m2']:.2g} cd/m2, rods {100 * r['rod_share_at_adapt']:.0f}%, acuity {r['acuity_cpd']:.0f} cpd",
        fill=(170, 170, 170),
    )
sheet.save(dst, quality=88)
print(dst, os.path.getsize(dst), "bytes")
