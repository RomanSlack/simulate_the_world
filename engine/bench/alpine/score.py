"""Alpine basin scorecard (bench/alpine): a live-engine render at a photo's solved pose against the photo.

Pixels scored: where the DEM ray-cast from the pose (geom.py) hits terrain, the photo is not sky
(skyline.sky_mask), and outside the view's `exclude` polygons (people, foreground branches). The same
pixels in both images. Water = DEM hits on the lake level (views.json `lake_level`, +-0.35 m). Below a
column's far waterline (capped at the median waterline row) only lake pixels are scored: the near shore
depends on the eye position to the metre.

Exposure: the render is scaled so its land median Y equals the photo's (the engine meters its own frame,
the photo's camera its own; the as-rendered ratio is reported). Everything below is after that scale.

Classes (per pixel, colour rules on the exposure-matched image; the same rules on both, so a rule's bias
cancels to first order): water (by DEM), snow (L* > 80, C* < 14), conifer (dark green: L* < 45, C* > 8 and a* < -3
or g/r > 1.12), shadow (L* < 22 and not green), meadow (green and lighter: a* < -6, L* >= 45), rock (the rest: bare
ground, talus, cliff, slabs, dry grass). Reported per distance band (0-150 m, 150-600 m, 0.6-2 km, 2-12 km)
and as a layout error: the mean absolute class-fraction difference over a 6 x 4 cell grid (0 = same
layout, 1 = disjoint).

Also: luminance p5/p50/p95 and std/mean on land, mean L*a*b* per class, water mean colour, band-pass
relief at 4-16 and 16-64 px (std over mean Y) and its structure correlation.

  /data/stw/.venv/bin/python bench/alpine/score.py VIEW RENDER.ppm [--out s.json] [--sheet s.jpg]
"""
import argparse
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE)); sys.path.insert(0, str(HERE.parent / "mountains"))
from skyline import sky_mask  # noqa: E402
from score import srgb_to_lin, lab, boxmean  # noqa: E402  (bench/mountains)

DATA = Path("/data/stw")
CLS = ["water", "snow", "shadow", "conifer", "meadow", "rock"]
COL = np.array([[40, 90, 230], [255, 255, 255], [30, 30, 30], [20, 90, 30], [140, 220, 80], [190, 150, 120]], np.uint8)
BANDS = [(0, 150), (150, 600), (600, 2000), (2000, 12000)]


def classify(lin, water):
    L, a, b = lab(lin)
    C = np.hypot(a, b)
    g_r = (lin[..., 1] + 1e-4) / (lin[..., 0] + 1e-4)
    c = np.full(L.shape, 5, np.int8)
    c[(a < -6) & (L >= 45)] = 4
    green = ((a < -3) | (g_r > 1.12)) & (C > 8)
    c[(L < 22) & ~green] = 2
    c[(L < 45) & green] = 3
    c[(L > 80) & (C < 14)] = 1
    c[water] = 0
    return c, L, a, b


def main():
    ap = argparse.ArgumentParser(); ap.add_argument("view"); ap.add_argument("render")
    ap.add_argument("--out"); ap.add_argument("--sheet"); a = ap.parse_args()
    v = json.load(open(HERE / "views.json"))[a.view]
    W, H = v["size"]
    P = np.asarray(Image.open(DATA / v["photo"]).convert("RGB").resize((W, H)))
    R = np.asarray(Image.open(a.render).convert("RGB").resize((W, H)))
    g = np.load(DATA / f"derived/bench/alpine/{a.view}_geom.npz")
    s = int(g["sub"])
    dist = np.kron(g["dist"], np.ones((s, s)))[:H, :W]; hz = np.kron(g["hz"], np.ones((s, s)))[:H, :W]
    m = Image.new("L", (W, H), 255); d = ImageDraw.Draw(m)
    for poly in v.get("exclude", []):
        d.polygon([tuple(p) for p in poly], fill=0)
    M = np.isfinite(dist) & ~sky_mask(P) & (np.asarray(m) > 0)
    water = M & (np.abs(hz - v.get("lake_level", -1e9)) < 0.35)
    # near shore: below a column's far waterline, a pixel the DEM does not put on the lake is ambiguous
    # (metre-level eye error moves the near waterline by tens of px), so it is not scored
    if water.any():
        top = np.where(water.any(0), water.argmax(0), H)
        top = np.minimum(top, np.median(top[top < H]).astype(int) if (top < H).any() else H)
        M &= ~((np.arange(H)[:, None] >= top[None, :]) & ~water)
    pl, rl = srgb_to_lin(P.astype(np.float64)), srgb_to_lin(R.astype(np.float64))
    Y = lambda x: x @ np.array([0.2126, 0.7152, 0.0722])
    land = M & ~water
    k = np.median(Y(pl)[land]) / max(np.median(Y(rl)[land]), 1e-6)
    rl = rl * k
    # second exposure reference: clear blue sky in the photo (not cloud) vs the same pixels of the render
    blue = (P[..., 2].astype(int) > P[..., 0] + 40) & ~np.isfinite(dist) & (R[..., 2].astype(int) > R[..., 0] + 20)
    k_sky = float(np.median(Y(pl)[blue]) / np.median(Y(srgb_to_lin(R.astype(np.float64)))[blue])) if blue.sum() > 2000 else None
    out = {"view": a.view, "render": a.render, "exposure_scale": float(k), "exposure_scale_sky": k_sky, "n_px": int(M.sum()), "water_px_frac": float(water.sum() / M.sum())}
    cls = {}
    for name, lin in (("photo", pl), ("render", rl)):
        c, L, aa, bb = classify(lin, water)
        y = Y(lin)
        o = {"Y_p5_p50_p95": [float(np.percentile(y[land], q)) for q in (5, 50, 95)],
             "std_mean_Y": float(y[land].std() / y[land].mean()),
             "frac": {}, "lab": {}, "bands": {}}
        for i, n in enumerate(CLS):
            sel = M & (c == i)
            o["frac"][n] = float(sel.sum() / M.sum())
            if sel.sum() > 50:
                o["lab"][n] = [round(float(x[sel].mean()), 1) for x in (L, aa, bb)]
        for lo, hi in BANDS:
            bm = M & (dist >= lo) & (dist < hi)
            if bm.sum() > 500:
                o["bands"][f"{lo}-{hi}"] = {n: round(float((bm & (c == i)).sum() / bm.sum()), 3) for i, n in enumerate(CLS)}
        lum = boxmean(y, 2)
        for lo_, hi_ in ((2, 8), (8, 32)):
            bp = boxmean(y, lo_) - boxmean(y, hi_)
            o[f"relief_{lo_*2}-{hi_*2}px"] = float(bp[land].std() / y[land].mean())
            o.setdefault("_bp", {})[lo_] = bp
        cls[name] = c; out[name] = o
    for lo_ in (2, 8):
        p_, r_ = out["photo"]["_bp"][lo_][land], out["render"]["_bp"][lo_][land]
        out[f"structure_corr_{lo_*2}-{lo_*8}px"] = float(np.corrcoef(p_, r_)[0, 1])
    for n in ("photo", "render"):
        out[n].pop("_bp")
    # layout error on a 6 x 4 grid
    errs = []
    for gy in range(4):
        for gx in range(6):
            cell = np.zeros((H, W), bool); cell[gy * H // 4:(gy + 1) * H // 4, gx * W // 6:(gx + 1) * W // 6] = True
            cm = cell & M
            if cm.sum() < 0.2 * cell.sum():
                continue
            fp = np.bincount(cls["photo"][cm], minlength=6) / cm.sum(); fr = np.bincount(cls["render"][cm], minlength=6) / cm.sum()
            errs.append(0.5 * np.abs(fp - fr).sum())
    out["layout_err"] = float(np.mean(errs))
    if a.out:
        Path(a.out).parent.mkdir(parents=True, exist_ok=True); Path(a.out).write_text(json.dumps(out, indent=1))
    if a.sheet:
        Rs = (np.clip(rl, 0, 1) ** (1 / 2.2) * 255).astype(np.uint8)
        tiles = [P, Rs] + [np.where(M[..., None], COL[cls[n]], 0).astype(np.uint8) for n in ("photo", "render")]
        sheet = Image.new("RGB", (W, H))
        for i, t in enumerate(tiles):
            sheet.paste(Image.fromarray(t).resize((W // 2, H // 2)), ((i % 2) * W // 2, (i // 2) * H // 2))
        sheet.save(a.sheet, quality=85)
    f = lambda x: " ".join(f"{q:.3f}" for q in x)
    print(f"{a.view}: exposure x{k:.2f} (sky x{k_sky if k_sky is None else round(k_sky, 2)}), layout_err {out['layout_err']:.3f}, water {out['water_px_frac']:.2f}")
    for n in CLS:
        print(f"  {n:8s} photo {out['photo']['frac'][n]:.3f} render {out['render']['frac'][n]:.3f}   Lab {out['photo']['lab'].get(n)} vs {out['render']['lab'].get(n)}")
    print(f"  Y p5/p50/p95 photo {f(out['photo']['Y_p5_p50_p95'])} render {f(out['render']['Y_p5_p50_p95'])}; std/mean {out['photo']['std_mean_Y']:.3f} vs {out['render']['std_mean_Y']:.3f}")
    print(f"  relief 4-16 {out['photo']['relief_4-16px']:.3f} vs {out['render']['relief_4-16px']:.3f}, 16-64 {out['photo']['relief_16-64px']:.3f} vs {out['render']['relief_16-64px']:.3f}; corr {out['structure_corr_4-16px']:.2f} / {out['structure_corr_16-64px']:.2f}")


if __name__ == "__main__":
    main()
