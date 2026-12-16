#!/usr/bin/env python3
"""Camera RAW vs the same camera's own JPEG rendering, from raw.pixls.us (camera-optics-0003).

    python3 -I rpu_pairs.py OUT_DIR [--per-model 2] [--min-thumb 600] [--shard K/N]

raw.pixls.us (CC0 and other open licences per file) holds sample raw files for about 1,000
camera models. Most raw formats embed a JPEG preview rendered by the camera's own image
processor (picture style, tone curve, saturation): with the raw it is a RAW+JPEG pair of
that camera. For each model up to `--per-model` files are fetched, the preview extracted,
the raw developed linearly by LibRaw (camera white balance, LibRaw's colour matrix to
linear sRGB, no gamma, no auto brightness), both registered on a common grid (rotation,
scale, shift, as hdrplus_pairs.py) and written to OUT_DIR/<make>__<model>__<file>.npz in
the same format as hdrplus_pairs.py (lin, out, clipped, meta with EV100 in `bv` units:
bv = EV100 - 5, so daylight thresholds match APEX Bv roughly). The raw is deleted after
use; a list of done and failed files lets a rerun skip them.
"""
import html.parser
import io
import os
import re
import sys
import tempfile
import urllib.parse
import urllib.request

import numpy as np
import exifread
import rawpy
from PIL import Image
from scipy import ndimage

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from hdrplus_pairs import block_mean, logy, ncc_shift, srgb_to_linear  # noqa: E402

ROOT = "https://raw.pixls.us/data/"
UA = {"User-Agent": "stw-camera-optics-research"}
GRID = 512  # long side of the comparison grid


class Links(html.parser.HTMLParser):
    def __init__(self):
        super().__init__()
        self.links = []

    def handle_starttag(self, tag, attrs):
        if tag == "a":
            h = dict(attrs).get("href", "")
            if h and not h.startswith(("?", "/")):
                self.links.append(h)


def ls(url):
    with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=60) as r:
        p = Links()
        p.feed(r.read().decode("utf-8", "replace"))
    return p.links


def register(la, lb, scales):
    m = max(2, int(0.04 * min(lb.shape)))
    inner = lb[m:-m, m:-m]
    best = (1.0, 0.0, 0.0, -1.0)
    for s in scales:
        bs = ndimage.zoom(inner, 1 / s, order=1)
        if bs.shape[0] > la.shape[0] or bs.shape[1] > la.shape[1]:
            continue
        dy, dx, sc = ncc_shift(la, bs)
        if sc > best[3]:
            best = (float(s), dy - m / s, dx - m / s, sc)
    return best


def pair(path):
    with rawpy.imread(path) as r:
        th = r.extract_thumb()
        if th.format != rawpy.ThumbFormat.JPEG:
            raise ValueError("thumb not JPEG")
        jpg = Image.open(io.BytesIO(th.data)).convert("RGB")
        rgb = r.postprocess(use_camera_wb=True, no_auto_bright=True, gamma=(1, 1), output_bps=16, half_size=True,
                            output_color=rawpy.ColorSpace.sRGB, user_flip=0, highlight_mode=rawpy.HighlightMode.Clip)
    if max(jpg.size) < MIN_THUMB:
        raise ValueError("thumb %s too small" % (jpg.size,))
    lin = rgb.astype(np.float64) / 65535.0
    clip = (lin.max(-1) > 0.95).astype(np.float64)
    f = max(1, int(round(max(lin.shape[:2]) / GRID)))
    lin, clip = block_mean(lin, f), block_mean(clip[..., None], f)[..., 0]
    out_full = srgb_to_linear(np.asarray(jpg, dtype=np.float64) / 255.0)
    best = None
    for k in range(4):
        o = np.rot90(out_full, k)
        if (o.shape[0] > o.shape[1]) != (lin.shape[0] > lin.shape[1]):
            continue
        # JPEG onto lin's pixel scale, then scale and shift search.
        z = lin.shape[1] / o.shape[1]
        oz = np.stack([ndimage.zoom(o[..., c], z, order=1) for c in range(3)], -1)
        reg = register(logy(lin), logy(oz), np.arange(0.97, 1.16, 0.01))
        if best is None or reg[3] > best[1][3]:
            best = (oz, reg, k)
    out, (s, dy, dx, score), k = best

    def rng(d, n_lin, n_out):
        return max(0, int(np.ceil(-d * s))), min(n_out - 1, int(np.floor((n_lin - 1 - d) * s)))

    (y0, y1), (x0, x1) = rng(dy, lin.shape[0], out.shape[0]), rng(dx, lin.shape[1], out.shape[1])
    yy, xx = np.mgrid[y0:y1 + 1, x0:x1 + 1].astype(np.float64)
    co = [yy / s + dy, xx / s + dx]
    lin = np.stack([ndimage.map_coordinates(lin[..., c], co, order=1) for c in range(3)], -1)
    clip = ndimage.map_coordinates(clip, co, order=1)
    out = out[y0:y1 + 1, x0:x1 + 1]
    corr = float(np.corrcoef(logy(lin).ravel(), logy(out).ravel())[0, 1])
    return lin, out, clip, dict(zoom=s, rot=k, corr=corr, thumb_w=jpg.size[0], thumb_h=jpg.size[1])


def exif_ev100(path):
    """EV100 = log2(N^2 / t) - log2(S / 100) from the raw's EXIF (exifread), or NaN."""
    try:
        with open(path, "rb") as f:
            t = exifread.process_file(f, details=False)
        v = lambda k: float(t[k].values[0].num) / float(t[k].values[0].den)
        n, ts = v("EXIF FNumber"), v("EXIF ExposureTime")
        iso = float(t["EXIF ISOSpeedRatings"].values[0])
        return float(np.log2(n * n / ts) - np.log2(iso / 100.0))
    except Exception:
        return float("nan")


MIN_THUMB = 600


def main():
    global MIN_THUMB
    out = sys.argv[1]
    per_model = int(sys.argv[sys.argv.index("--per-model") + 1]) if "--per-model" in sys.argv else 2
    MIN_THUMB = int(sys.argv[sys.argv.index("--min-thumb") + 1]) if "--min-thumb" in sys.argv else 600
    shard, nshard = (map(int, sys.argv[sys.argv.index("--shard") + 1].split("/")) if "--shard" in sys.argv else (0, 1))
    os.makedirs(out, exist_ok=True)
    seen_path = os.path.join(out, "_seen.txt")
    seen = set(open(seen_path).read().split("\n")) if os.path.exists(seen_path) else set()
    log = open(seen_path, "a")
    for mi, make in enumerate(ls(ROOT)):
        if mi % nshard != shard:
            continue
        # Previews of converted DNGs are the converter's rendering, not the camera's.
        if not make.endswith("/") or make.startswith("Adobe"):
            continue
        for model in ls(ROOT + make):
            if not model.endswith("/"):
                continue
            files = [f for f in ls(ROOT + make + model) if not f.endswith("/")][:per_model]
            for fn in files:
                key = make + model + fn
                if key in seen:
                    continue
                name = re.sub(r"[^A-Za-z0-9._-]+", "_", urllib.parse.unquote(key))
                try:
                    with tempfile.NamedTemporaryFile(suffix="_" + urllib.parse.unquote(fn)[-12:], dir="/root") as tf:
                        with urllib.request.urlopen(urllib.request.Request(ROOT + key, headers=UA), timeout=180) as r:
                            while chunk := r.read(1 << 20):
                                tf.write(chunk)
                        tf.flush()
                        lin, o, clip, meta = pair(tf.name)
                        ev = exif_ev100(tf.name)
                except Exception as e:  # one bad file must not stop the batch
                    print(key, "skip", repr(e)[:120], flush=True)
                    log.write(key + "\n")
                    log.flush()
                    continue
                meta.update(ev100=ev, bv=ev - 5.0, camera=urllib.parse.unquote(make + model))
                np.savez_compressed(os.path.join(out, name + ".npz"), lin=lin.astype(np.float32), out=o.astype(np.float32),
                                    clipped=clip.astype(np.float32), **{k: np.array(v) for k, v in meta.items()})
                print(key, {k: (round(v, 3) if isinstance(v, float) else v) for k, v in meta.items()}, flush=True)
                log.write(key + "\n")
                log.flush()


if __name__ == "__main__":
    main()
