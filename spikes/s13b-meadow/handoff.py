#!/usr/bin/env python3
"""E0 to E1 handoff step from engine images only (no reference needed).
Usage: python3 handoff.py <dir> <tag>... [--l0 0.12 --l1 0.25]
Reads <dir>/<tag>-e0.f32, <tag>-e1.f32 and <tag>.json (written by `ladder`), full resolution.
Step = mean over 16 x 16 pixel blocks lying in the blend band (footprint l0..l1, at least half the block)
of display luma(E1 block mean) - luma(E0 block mean): 8-bit levels for the camera, L* for the eye (ADR 0010
point 1 uses 16 x 16 block means). Also the linear luminance ratio E1/E0 and |step| p95 over blocks."""
import json, os, sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from analyze import load_f32, observe, footprint_map, ground_mask  # noqa: E402

args = sys.argv[1:]
l0 = float(args[args.index("--l0") + 1]) if "--l0" in args else 0.12
l1 = float(args[args.index("--l1") + 1]) if "--l1" in args else 0.25
args = [a for i, a in enumerate(args) if a not in ("--l0", "--l1") and (i == 0 or args[i - 1] not in ("--l0", "--l1"))]
d = args[0]
lum = np.array([0.2126, 0.7152, 0.0722])
for tag in args[1:]:
    meta = json.load(open(os.path.join(d, tag + ".json")))
    c = meta["cam"]
    w, h = c["w"], c["h"]
    obs = "eye" if "-eye-" in tag else "cam"
    e0 = load_f32(os.path.join(d, tag + "-e0.f32"), w, h)
    e1 = load_f32(os.path.join(d, tag + "-e1.f32"), w, h)
    fp = footprint_map(meta, w, h)
    band = ground_mask(meta, w, h) & (fp >= l0) & (fp <= l1)
    b = 16
    H, W = h // b, w // b
    mb = band[: H * b, : W * b].reshape(H, b, W, b).astype(float)
    cnt = mb.sum((1, 3))
    ok = cnt >= 0.5 * b * b
    if ok.sum() == 0:
        print(f"{tag}: no blend-band blocks")
        continue
    def bm(img):
        return (img[: H * b, : W * b].reshape(H, b, W, b, 3) * mb[..., None]).sum((1, 3)) / np.maximum(cnt, 1)[..., None]
    m0, m1 = bm(e0), bm(e1)
    y0, _ = observe(m0, obs, meta)
    y1, _ = observe(m1, obs, meta)
    st = (y1 - y0)[ok]
    r = (m1 @ lum)[ok].sum() / (m0 @ lum)[ok].sum()
    print(f"{tag:18s} blend blocks {int(ok.sum()):5d}  E1/E0 lum {r:.4f}  step {st.mean():+.2f}  |step| p95 {np.percentile(np.abs(st), 95):.2f}  ({'levels' if obs == 'cam' else 'L*'})")
    # texture: mean within-block std of pixel display luma, blend-band blocks
    def tex(img):
        y, _ = observe(img[: H * b, : W * b], obs, meta)
        return y.reshape(H, b, W, b).std((1, 3))[ok].mean()
    print(f"{'':18s} texture (block std of pixel luma): E0 {tex(e0):.2f}  E1 {tex(e1):.2f}")
    rp = os.path.join(d, tag + "-ref.f32")
    if os.path.exists(rp) and meta.get("ref_w"):
        rw, rh = meta["ref_w"], meta["ref_h"]
        ref = load_f32(rp, rw, rh)
        k = w // rw
        ref = np.repeat(np.repeat(ref, k, 0), k, 1)[:h, :w]
        mr = bm(ref)
        # --refmax leaves pixels beyond the cap at zero: use blend-band blocks fully covered by the reference
        has = (ref[: H * b, : W * b].reshape(H, b, W, b, 3).sum(-1) > 0).all((1, 3))
        k2 = ok & has
        rr = (mr @ lum)[k2].sum()
        print(f"{'':18s} vs reference ({meta.get('ref_done', meta.get('ref_spp'))} spp, {int(k2.sum())} blocks): E0/ref {(m0 @ lum)[k2].sum() / rr:.4f}  E1/ref {(m1 @ lum)[k2].sum() / rr:.4f}")
