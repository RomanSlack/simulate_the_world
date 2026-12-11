#!/usr/bin/env python3
"""Exposure and space checks on the live app's stills along the orbit dive.

The regression this guards (atmosphere-0006 in apps/stw, 2026-12-11): with space made
black, the app's auto exposure ran to its limit and the Earth from orbit was a white
disc with sensor grain on black space, and frames at 1,766 km and 132 km were all white.
The atmosphere's own tests passed; only the live app showed it.

Usage, rendering the stills first (about 1 minute; shared GPU lock):

    cargo build --release -p stw-app
    python3 layers/atmosphere/tools/orbit_shots_check.py out/orbit-shots --stw target/release/stw

or on stills already rendered with `stw --headless --shots 0,600,1200,1800,2400,3600
--warm 30 --size 960x540 --no-hud --shots-dir DIR`:

    python3 layers/atmosphere/tools/orbit_shots_check.py DIR [--sheet out.jpg]

Per shot: mean luminance (Rec. 709 on the sRGB codes, 0 to 1), clipped share (any
channel at 255), and for frames with space in view the space pixels (luminance below
the dark cut): share, mean code, and the share brighter than code 6 (grain; stars are
sparse). Exits 1 on any failure. Bounds are on display codes, so they test what the
owner sees.
"""
import argparse
import pathlib
import subprocess
import sys

import numpy as np
from PIL import Image, ImageDraw

# Mean display luminance of a correctly exposed frame (an 18% grey scene meters to
# about 0.18 to 0.46 after the sRGB curve). The white-out bug read 0.7 to 1.0.
MEAN_MIN, MEAN_MAX = 0.05, 0.6
# Share of pixels with a channel at 255. Sun glint and the limb may clip a little.
CLIPPED_MAX = 0.02
# Space: pixels darker than this luminance (codes about 13 of 255) in frames that
# should show space. Their mean code must stay near black and few may be brighter than
# GRAIN_CODE: stars, and the dark edge of the limb and terminator, are 0.5 to 0.7% of
# them at 960x540; the sensor noise at the exposure limit (the bug) was 71%.
SPACE_CUT = 0.05
SPACE_MEAN_MAX = 3.0
GRAIN_CODE = 6
GRAIN_SHARE_MAX = 0.02
# Frames whose view holds space (the camera far above 100 km), with the minimum share
# of the frame that must be space there.
SPACE_FRAMES = {0: 0.2, 600: 0.2}
# Path frames of dive-orbit-to-valley-wgs84 rendered with --stw: 9,988, 8,816, 1,761,
# 132, 9.4 and 2.9 km.
FRAMES = [0, 600, 1200, 1800, 2400, 3600]


def luminance(rgb):
    return (rgb[..., 0] * 0.2126 + rgb[..., 1] * 0.7152 + rgb[..., 2] * 0.0722) / 255.0


def check(path):
    rgb = np.asarray(Image.open(path).convert("RGB"), dtype=np.float64)
    y = luminance(rgb)
    frame = int(path.stem.split("-")[-1])
    r = {
        "frame": frame,
        "mean": float(y.mean()),
        "clipped": float((rgb.max(axis=-1) >= 255).mean()),
    }
    fails = []
    if not MEAN_MIN <= r["mean"] <= MEAN_MAX:
        fails.append(f"mean luminance {r['mean']:.3f} outside [{MEAN_MIN}, {MEAN_MAX}]")
    if r["clipped"] > CLIPPED_MAX:
        fails.append(f"clipped {r['clipped']:.1%} > {CLIPPED_MAX:.0%}")
    if frame in SPACE_FRAMES:
        space = y < SPACE_CUT
        codes = rgb.max(axis=-1)[space]
        r["space_share"] = float(space.mean())
        r["space_mean"] = float(codes.mean()) if codes.size else float("nan")
        r["grain"] = float((codes > GRAIN_CODE).mean()) if codes.size else float("nan")
        if r["space_share"] < SPACE_FRAMES[frame]:
            fails.append(f"space share {r['space_share']:.1%} < {SPACE_FRAMES[frame]:.0%} (space grey or Earth blown out)")
        elif r["space_mean"] > SPACE_MEAN_MAX or r["grain"] > GRAIN_SHARE_MAX:
            fails.append(f"space not black: mean code {r['space_mean']:.1f}, {r['grain']:.1%} above code {GRAIN_CODE}")
    r["fails"] = fails
    return r


def sheet(paths, out, label):
    ims = [Image.open(p).convert("RGB") for p in paths]
    w, h = ims[0].size
    tw, th = w // 2, h // 2
    cols = 3
    rows = (len(ims) + cols - 1) // cols
    s = Image.new("RGB", (cols * tw, rows * th + 18), (0, 0, 0))
    d = ImageDraw.Draw(s)
    d.text((4, 3), label, fill=(255, 255, 255))
    for i, (p, im) in enumerate(zip(paths, ims)):
        x, y0 = (i % cols) * tw, (i // cols) * th + 18
        s.paste(im.resize((tw, th), Image.LANCZOS), (x, y0))
        d.text((x + 4, y0 + 3), p.stem, fill=(255, 255, 0))
    s.save(out, quality=88)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dir", type=pathlib.Path)
    ap.add_argument("--sheet", type=pathlib.Path)
    ap.add_argument("--label", default="live engine (apps/stw)")
    ap.add_argument("--stw", type=pathlib.Path, help="render the stills into DIR with this stw binary first")
    a = ap.parse_args()
    if a.stw:
        a.dir.mkdir(parents=True, exist_ok=True)
        for old in a.dir.glob("shot-*.ppm"):
            old.unlink()
        root = pathlib.Path(__file__).resolve().parents[3]
        frames = ",".join(str(f) for f in FRAMES)
        cmd = ["timeout", "280", str(root / "tools/gpu-lock"), "--shared", "nice", "-n", "19", str(a.stw), "--headless",
               "--shots", frames, "--warm", "30", "--size", "960x540", "--no-hud", "--shots-dir", str(a.dir)]
        run = subprocess.run(cmd, capture_output=True, text=True)
        print("".join(l + "\n" for l in run.stderr.splitlines() if "stw: shot" in l or "panic" in l), end="")
        if run.returncode != 0:
            sys.exit(f"stw failed ({run.returncode}): {run.stderr[-2000:]}")
    paths = sorted(a.dir.glob("shot-*.ppm"))
    if not paths:
        sys.exit(f"no shot-*.ppm in {a.dir}")
    bad = 0
    for p in paths:
        r = check(p)
        extra = ""
        if "space_share" in r:
            extra = f"  space {r['space_share']:.1%} mean code {r['space_mean']:.2f} grain {r['grain']:.2%}"
        print(f"frame {r['frame']:5d}  mean {r['mean']:.3f}  clipped {r['clipped']:.2%}{extra}  {'FAIL: ' + '; '.join(r['fails']) if r['fails'] else 'ok'}")
        bad += bool(r["fails"])
    if a.sheet:
        sheet(paths, a.sheet, a.label)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
