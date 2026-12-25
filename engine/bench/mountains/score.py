"""Valley mountain scorecard (bench/mountains): a live-engine render at a photo's solved pose
against the photo, on the mountain region only.

Region: the view's polygon in views.json (the mountains between the photo's skyline and their foot,
city and valley floor out), minus its `exclude` polygons (trees, walls, roofs, poles in front of the
mountains), minus the photo's sky (sky_mode "haze": rows above the photo skyline found by resect.py's
finder; "blue": blue pixels, closed over wires), minus wires (pixels over 15 G+B units darker than their 7 px vertical median, in connected
lines spanning over 150 px at under 6 px mean width, dilated 2 px). The same pixels are scored in both images; the render is not masked by
its own sky, so a pose or silhouette error shows up as sky in the region (reported). Pixels where the DEM
ray-cast from the pose (dist.py) hits nothing within 30 km are sky at the pose and are left out too
(dilated 3 px), so a photo sky the colour mask misses is not scored.

White balance (ADR 0035): the view's `neutral` boxes (sunlit concrete, ballast) give the photo camera's
cast. The photo is scored as white-balanced on them (linear R and B scaled so the boxes' mean is grey;
this is the score the engine climbs) and as shot ("as shot" column). The spread of g/r and b/r across
boxes is reported: over about 5% means the references disagree. Renders use the view's `aod550`
(render.sh passes --aod).

Exposure (ADR 0035 amendment 1): the render / photo luminance ratio on the photo's sky in a 60 px band
above the region (where the DEM sees no terrain) is the frame's exposure difference (the engine meters its
own frame, the photo's camera its own; geology-0008). The headline Y p5 / p50 / p95 ratios are divided by
it; the as-rendered ratio is printed beside them. Contrast ratios (p95/p5, std/mean) do not depend on it.

Scores (sRGB decoded to linear; Y = Rec. 709 luminance; L*, C* from CIELAB D65):
  lum      Y p5 / p50 / p95 and L* p5 / p50 / p95 (as displayed: no exposure matching)
  contrast Y p95/p5 and std(Y)/mean(Y)
  chroma   mean C*ab, mean a*, b*
  relief   gully/rib contrast: std of the luminance band-pass (difference of box means at
           4 and 16 px, and 16 and 64 px, over region pixels only: sky in a box would score the
           skyline as relief) over mean Y, plus the aligned structure correlation of
           the photo's and the render's band-pass on the region (do the same ribs light up?)
  haze     per distance bin (km, from the DEM ray-cast at the solved pose): mean Y, std(Y)/mean(Y),
           mean C*, both images
Usage:
  /data/stw/.venv/bin/python bench/mountains/score.py VIEW RENDER.ppm [--out scores.json] [--sheet sheet.jpg]
"""
import argparse
import json
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from resect import skyline  # noqa: E402

DATA = Path("/data/stw")


def srgb_to_lin(a):
    a = a / 255.0
    return np.where(a <= 0.04045, a / 12.92, ((a + 0.055) / 1.055) ** 2.4)


def lab(lin):
    M = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
    xyz = lin @ M.T / np.array([0.95047, 1.0, 1.08883])
    f = np.where(xyz > 0.008856, np.cbrt(xyz), 7.787 * xyz + 16 / 116)
    L = 116 * f[..., 1] - 16
    a = 500 * (f[..., 0] - f[..., 1]); b = 200 * (f[..., 1] - f[..., 2])
    return L, a, b


def boxmean(x, k):
    p = np.pad(x, ((k + 1, k), (k + 1, k)), mode="edge").cumsum(0).cumsum(1)
    s = p[2 * k + 1:, 2 * k + 1:] - p[:-2 * k - 1, 2 * k + 1:] - p[2 * k + 1:, :-2 * k - 1] + p[:-2 * k - 1, :-2 * k - 1]
    return s / (2 * k + 1) ** 2


def region(view, photo_rgb):
    H, W = photo_rgb.shape[:2]
    m = Image.new("L", (W, H), 0); d = ImageDraw.Draw(m)
    d.polygon([tuple(p) for p in view["region"]], fill=255)
    for poly in view.get("exclude", []):
        d.polygon([tuple(p) for p in poly], fill=0)
    M = np.asarray(m) > 0
    sky = np.zeros((H, W), bool)
    if view.get("sky_mode", "haze") == "blue":
        # deep blue sky over grey-brown rock (vv001): per pixel, wires and poles in the sky closed over
        # (bright and blue, closed over wires, connected to the top edge: shaded rock is blue-grey too)
        blue = (photo_rgb[..., 2] > photo_rgb[..., 0] + 45) & (photo_rgb.mean(2) > 135)
        blue = ndimage.binary_closing(blue, iterations=4) | blue
        # white cumulus (vv001) joins the sky it sits in: bright, near grey
        cloud = (photo_rgb.mean(2) > 185) & (np.ptp(photo_rgb, axis=2) < 60)
        lab, _ = ndimage.label(blue | cloud)
        top = np.unique(lab[0][lab[0] > 0])
        sky = ndimage.binary_dilation(np.isin(lab, top), iterations=1)
    else:
        # hazy blue ridges (vv009): above the photo skyline where it was found
        c0, c1 = view.get("sky_cols", [0, W])
        _, _, c, r, _ = skyline(view["photo_path"], c0, c1, view.get("sky_max_row", H))
        for x, y in zip(c.astype(int), r.astype(int)):
            sky[:y + 2, x] = True
    M &= ~sky
    # wires: long thin dark lines (darker than their 7 px vertical median, 8-connected components
    # spanning over 150 px with under 6 px of width on average)
    g = photo_rgb[..., 1] + photo_rgb[..., 2]
    med = ndimage.median_filter(g, size=(7, 1))
    dark = (med - g) > 15
    lab, n = ndimage.label(dark, structure=np.ones((3, 3)))
    wires = np.zeros((H, W), bool)
    if n:
        area = np.bincount(lab.ravel(), minlength=n + 1)
        for k, sl in enumerate(ndimage.find_objects(lab), 1):
            if sl is None: continue
            span = math.hypot(sl[0].stop - sl[0].start, sl[1].stop - sl[1].start)
            if span > 150 and area[k] / span < 6:
                wires[sl] |= lab[sl] == k
    wires = ndimage.binary_dilation(wires, iterations=2)
    return M & ~wires, sky, wires


def bandpass(Y, M, k0, k1):
    """Box mean minus wider box mean on the region, both over region pixels only."""
    m = M.astype(np.float64)
    f = [np.divide(boxmean(Y * m, k), w, out=np.zeros_like(Y), where=M) for k in (k0, k1) for w in [boxmean(m, k)]]
    return f[0] - f[1]


def structure_corr(a, b):
    """Correlation of two band-passes; 0 for a picture without any structure."""
    return float(np.corrcoef(a, b)[0, 1]) if min(a.std(), b.std()) > 1e-9 else 0.0


def stats(rgb, M, dist, bins):
    lin = srgb_to_lin(rgb.astype(np.float64))
    Y = lin @ np.array([0.2126, 0.7152, 0.0722])
    L, a, b = lab(lin)
    C = np.hypot(a, b)
    y = Y[M]
    p5, p50, p95 = np.percentile(y, [5, 50, 95])
    out = {"Y_p5": p5, "Y_p50": p50, "Y_p95": p95, "Y_p95_over_p5": p95 / max(p5, 1e-6), "Y_cv": y.std() / y.mean(),
           "L_p5": np.percentile(L[M], 5), "L_p50": np.percentile(L[M], 50), "L_p95": np.percentile(L[M], 95),
           "C_mean": C[M].mean(), "a_mean": a[M].mean(), "b_mean": b[M].mean()}
    bands = {}
    for k0, k1 in ((2, 8), (8, 32)):
        bp = bandpass(Y, M, k0, k1)
        bands[f"{2 * k0}-{2 * k1}px"] = bp
        out[f"relief_{2 * k0}_{2 * k1}px"] = bp[M].std() / y.mean()
    hz = []
    if dist is not None:
        for d0, d1 in bins:
            mm = M & (dist >= d0 * 1000) & (dist < d1 * 1000)
            if mm.sum() < 500:
                hz.append(None); continue
            hz.append({"km": [d0, d1], "px": int(mm.sum()), "Y_mean": Y[mm].mean(), "Y_cv": Y[mm].std() / Y[mm].mean(), "C_mean": C[mm].mean()})
    out["haze"] = hz
    return out, bands


def lin_to_srgb(x):
    x = np.clip(x, 0, 1)
    return 255 * np.where(x <= 0.0031308, 12.92 * x, 1.055 * x ** (1 / 2.4) - 0.055)


def white_balance(ph, boxes):
    """Photo (sRGB 0-255 float) balanced on its neutral boxes; per-box g/r, b/r and the gains."""
    lin = srgb_to_lin(ph)
    per = []
    for b in boxes:
        x0, y0, x1, y1 = b["box"]
        m = np.median(lin[y0:y1, x0:x1].reshape(-1, 3), 0)
        per.append({"box": b["box"], "what": b.get("what", ""), "g_over_r": float(m[1] / m[0]), "b_over_r": float(m[2] / m[0])})
    gr = float(np.exp(np.mean([np.log(q["g_over_r"]) for q in per])))
    br = float(np.exp(np.mean([np.log(q["b_over_r"]) for q in per])))
    gain = np.array([gr, 1.0, gr / br])  # R up by g/r, B to G's level
    cast = {"g_over_r": gr, "b_over_r": br, "boxes": per,
            "spread_g_over_r": float(np.ptp([q["g_over_r"] for q in per]) / gr),
            "spread_b_over_r": float(np.ptp([q["b_over_r"] for q in per]) / br)}
    return lin_to_srgb(lin * gain), cast


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("view"); ap.add_argument("render")
    ap.add_argument("--out"); ap.add_argument("--sheet")
    a = ap.parse_args()
    V = json.loads((HERE / "views.json").read_text())[a.view]
    V["photo_path"] = str(DATA / V["photo"])
    ph = np.asarray(Image.open(V["photo_path"]).convert("RGB")).astype(np.float64)
    H, W = ph.shape[:2]
    rd = np.asarray(Image.open(a.render).convert("RGB").resize((W, H), Image.LANCZOS)).astype(np.float64)
    M, sky, wires = region(V, ph)
    dist = None
    dp = DATA / "derived/bench/mountains" / f"{a.view}_dist.npy"
    if dp.exists():
        dist = np.load(dp).astype(np.float64)
    if dist is not None:
        demsky = ndimage.binary_dilation(~np.isfinite(dist), iterations=3)
        M &= ~demsky
        sky |= demsky
    shot = ph
    cast = None
    if V.get("neutral"):
        ph, cast = white_balance(shot, V["neutral"])
    bins = [tuple(b) for b in V.get("haze_bins_km", [[3, 6], [6, 9], [9, 12], [12, 16], [16, 25]])]
    sp, bp = stats(ph, M, dist, bins)
    sr, br = stats(rd, M, dist, bins)
    ss = stats(shot, M, dist, bins)[0] if cast else sp
    corr = {k: structure_corr(bp[k][M], br[k][M]) for k in bp}
    # exposure: render / photo luminance on the photo's sky within 60 px above the region, where the
    # DEM sees no terrain either (geology-0008: vv009's whole frame is 0.75 of the photo's there)
    expo = None
    if dist is not None:
        band = ndimage.binary_dilation(M, structure=np.ones((121, 1))) & ~M & sky & ~np.isfinite(dist) & ~wires
        if band.sum() > 500:
            lum = np.array([0.2126, 0.7152, 0.0722])
            expo = float(np.median(srgb_to_lin(rd[band]) @ lum) / np.median(srgb_to_lin(ph[band]) @ lum))
    # render sky inside the region (pose or silhouette error): bright smooth blue
    rsky = (rd[..., 2] > rd[..., 0] + 40) & (boxmean(rd.mean(2), 2) > 120) & M
    res = {"view": a.view, "render": a.render, "region_px": int(M.sum()), "wire_px": int(wires.sum()),
           "render_sky_in_region": float(rsky.sum() / max(M.sum(), 1)), "photo": sp, "render": sr,
           "structure_corr": corr, "photo_as_shot": ss, "photo_cast": cast, "aod550": V.get("aod550"),
           "colour_note": V.get("colour_note"), "exposure_sky_ratio": expo}

    def r3(x):
        if isinstance(x, dict): return {k: r3(v) for k, v in x.items()}
        if isinstance(x, list): return [r3(v) for v in x]
        if isinstance(x, (float, np.floating)): return round(float(x), 4)
        return x
    res = r3(res)
    keys = ["Y_p5", "Y_p50", "Y_p95", "Y_p95_over_p5", "Y_cv", "C_mean", "a_mean", "b_mean", "relief_4_16px", "relief_16_64px"]
    print(f"{a.view}: region {res['region_px']} px (wires {res['wire_px']}), render sky in region {res['render_sky_in_region']:.3f}")
    if cast:
        print(f"  photo cast (neutral boxes): g/r {cast['g_over_r']:.2f}, b/r {cast['b_over_r']:.2f}; spread "
              f"{100 * cast['spread_g_over_r']:.0f}% / {100 * cast['spread_b_over_r']:.0f}%; photo white-balanced on them")
    print(f"  view aod550 (render.sh passes --aod): {res['aod550'] if res['aod550'] is not None else 'none, engine default'}")
    if res["colour_note"]:
        print(f"  colour note: {res['colour_note']}")
    for k, why in V.get("low_confidence", {}).items():
        print(f"  low confidence {k}: {why}")
    # headline: luminance levels at matched exposure (ADR 0035 amendment 1); the as-rendered ratio stays
    # beside it so a wrong engine sky (the band's assumption) cannot hide
    e = res["exposure_sky_ratio"] or 1.0
    print(f"  exposure (render/photo, sky above the ridge): {res['exposure_sky_ratio']}; ratio = render / photo, "
          "Y levels divided by it (exposure-matched), 'as rend.' undivided")
    print(f"  {'':16s} {'photo':>9s} {'render':>9s} {'ratio':>7s} {'as rend.':>8s} {'as shot':>9s} {'ratio':>7s}")
    for k in keys:
        p, r, q = res["photo"][k], res["render"][k], res["photo_as_shot"][k]
        ee = e if k in ("Y_p5", "Y_p50", "Y_p95") else 1.0
        low = "  low confidence (views.json low_confidence)" if k in V.get("low_confidence", {}) else ""
        print(f"  {k:16s} {p:9.4f} {r:9.4f} {r / p / ee if p else float('nan'):7.2f} {r / p if p else float('nan'):8.2f} "
              f"{q:9.4f} {r / q / ee if q else float('nan'):7.2f}{low}")
    print("  structure corr (band-pass, same pixels):", res["structure_corr"])
    for hp, hr in zip(res["photo"]["haze"], res["render"]["haze"]):
        if hp and hr:
            print(f"  haze {hp['km'][0]:>2}-{hp['km'][1]:<2} km ({hp['px']:6d} px): Y {hp['Y_mean']:.3f} / {hr['Y_mean']:.3f}, cv {hp['Y_cv']:.3f} / {hr['Y_cv']:.3f}, C* {hp['C_mean']:.1f} / {hr['C_mean']:.1f}")
    if a.out:
        Path(a.out).write_text(json.dumps(res, indent=1))
    if a.sheet:
        top = int(max(0, np.argmax(M.any(1)) - 20)); bot = int(min(H, H - np.argmax(M[::-1].any(1)) + 20))
        ov = ph.copy(); ov[~M] = ov[~M] * 0.35
        tiles = [Image.fromarray(x[top:bot].astype(np.uint8)) for x in (ph, rd, ov)]
        w, h = tiles[0].size
        sh = Image.new("RGB", (w, h * 3), "black")
        for i, (t, lab_) in enumerate(zip(tiles, ["photo " + a.view, "live engine at the solved pose", "scored region"])):
            sh.paste(t, (0, i * h)); dd = ImageDraw.Draw(sh); dd.rectangle((0, i * h, 9 * len(lab_), i * h + 16), fill="black"); dd.text((4, i * h + 3), lab_, fill="white")
        if w > 1920:
            sh = sh.resize((1920, int(sh.size[1] * 1920 / w)), Image.LANCZOS)
        sh.save(a.sheet, quality=88)


if __name__ == "__main__":
    main()
