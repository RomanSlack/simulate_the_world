"""geology-0008: decompose the valley views' bright-rock gap (bench/mountains Y p95) before fixing it.

For a bench/mountains view with a saved pair ($STW_DATA/refs/pairs/VIEW, valley-view-0004) and one or
more live renders at its pose, on the scorecard's mountain region (photo white-balanced, ADR 0035):

  coverage  the render's rock share: the --rock-coverage debug render's dithered cover bit (red over
            170 of 255 after the frame's haze and tone map; the 160 to 180 bin is empty) as a share
            of the region and of the render's own top 5%
  bright    a two-class split (Otsu on ln Y, per distance bin) of photo and render: share and mean Y
            of the bright class (the photo's slabs; in the render, mostly rock)
  shading   cos i (5 m DEM normal at the pixel against the sun at the photo time) of the region, the
            photo's top 5% and the render's top 5%; and the render's Y p95 within cos i bins
  exposure  render / photo luminance on the photo's own sky within 60 px above the region (the DEM sees
            no terrain there either): the frame's exposure and sky difference, which scales every
            pixel (atmosphere-0015 found the engine meters vv009's frame on tan grass)
  arms      for each extra render (e.g. rock end members x s): Y p95 ratio and the bright class

  python layers/geology/tools/slab_gap.py VIEW BASE.ppm [NAME=ARM.ppm ...] [--json OUT]
"""
import json
import math
import os
import sys
from datetime import datetime, timezone
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "bench/mountains"))
import score  # noqa: E402

DATA = Path(os.environ.get("STW_DATA", "/data/stw"))
LUM = np.array([0.2126, 0.7152, 0.0722])


def sun_enu(utc, lat, lon):
    """Unit vector to the sun (east, north, up): NOAA low-precision solar position, about 0.01 deg."""
    t = datetime.fromisoformat(utc).replace(tzinfo=timezone.utc)
    jd = t.timestamp() / 86400.0 + 2440587.5
    n = jd - 2451545.0
    L = math.radians((280.460 + 0.9856474 * n) % 360)
    g = math.radians((357.528 + 0.9856003 * n) % 360)
    lam = L + math.radians(1.915) * math.sin(g) + math.radians(0.020) * math.sin(2 * g)
    eps = math.radians(23.439 - 4e-7 * n)
    ra = math.atan2(math.cos(eps) * math.sin(lam), math.cos(lam))
    dec = math.asin(math.sin(eps) * math.sin(lam))
    gmst = (18.697374558 + 24.06570982441908 * n) % 24
    ha = math.radians(gmst * 15 + lon) - ra
    la = math.radians(lat)
    el = math.asin(math.sin(la) * math.sin(dec) + math.cos(la) * math.cos(dec) * math.cos(ha))
    az = math.atan2(-math.sin(ha), math.tan(dec) * math.cos(la) - math.sin(la) * math.cos(ha))
    return np.array([math.sin(az) * math.cos(el), math.cos(az) * math.cos(el), math.sin(el)]), math.degrees(az) % 360, math.degrees(el)


def otsu(x):
    h, e = np.histogram(x, 128)
    c = (e[:-1] + e[1:]) / 2
    w = np.cumsum(h); m = np.cumsum(h * c)
    wt, mt = w[-1], m[-1]
    with np.errstate(divide="ignore", invalid="ignore"):
        s = (mt * w / wt - m) ** 2 / (w * (wt - w))
    return c[np.nanargmax(s[:-1])]


def bright(Y, M, dist, bins):
    """Per distance bin, Otsu split on ln Y; the share and mean Y of the bright class over the region."""
    hi = np.zeros_like(M)
    for d0, d1 in bins:
        m = M & (dist >= d0 * 1000) & (dist < d1 * 1000)
        if m.sum() < 500:
            continue
        lt = np.log(np.maximum(Y[m], 1e-4))
        hi[m] = lt > otsu(lt)
    return hi


def main():
    a = [x for x in sys.argv[1:] if not x.startswith("--")]
    out = sys.argv[sys.argv.index("--json") + 1] if "--json" in sys.argv else None
    if out:
        a.remove(out)
    view, base = a[0], a[1]
    arms = dict(x.split("=", 1) for x in a[2:])
    V = json.loads((ROOT / "bench/mountains/views.json").read_text())[view]
    V["photo_path"] = str(DATA / V["photo"])
    shot = np.asarray(Image.open(V["photo_path"]).convert("RGB")).astype(np.float64)
    H, W = shot.shape[:2]
    M, sky, wires = score.region(V, shot)
    dist = np.load(DATA / "derived/bench/mountains" / f"{view}_dist.npy").astype(np.float64)
    M &= np.isfinite(dist)
    ph = score.white_balance(shot, V["neutral"])[0] if V.get("neutral") else shot
    Yp = score.srgb_to_lin(ph) @ LUM
    pair = DATA / "refs/pairs" / view
    cov = np.asarray(Image.open(pair / "aux/rock_coverage.png").convert("RGB"))[..., 0] > 170
    nrm = np.load(pair / "normal_enu.npy").astype(np.float64)
    P = V["pose"]
    s, saz, sel = sun_enu(V["utc"], P["lat"], P["lon"])
    cosi = nrm @ s
    bins = [tuple(b) for b in V.get("haze_bins_km", [[3, 6], [6, 9], [9, 12], [12, 16], [16, 25]])]

    def load(p):
        return score.srgb_to_lin(np.asarray(Image.open(p).convert("RGB").resize((W, H), Image.LANCZOS)).astype(np.float64)) @ LUM

    from scipy import ndimage
    band = ndimage.binary_dilation(M, structure=np.ones((121, 1)))[: H] & ~M & sky & ~np.isfinite(dist) & ~wires
    res = {"sky_band_px": int(band.sum()), "view": view, "sun_az_el": [round(saz, 2), round(sel, 2)], "region_px": int(M.sum())}
    p95 = np.percentile(Yp[M], 95)
    top_p = M & (Yp >= p95)
    hp = bright(Yp, M, dist, bins)
    res["photo"] = {"Y_p95": p95, "bright_share": hp[M].mean(), "bright_Y": Yp[hp].mean(), "dark_Y": Yp[M & ~hp].mean(),
                    "cosi_region": cosi[M].mean(), "cosi_top5": cosi[top_p].mean(), "cosi_bright": cosi[hp].mean()}
    res["render_rock_share"] = cov[M].mean()
    for name, path in [("base", base)] + list(arms.items()):
        Yr = load(path)
        r95 = np.percentile(Yr[M], 95)
        top_r = M & (Yr >= r95)
        hr = bright(Yr, M, dist, bins)
        q = np.digitize(cosi, [0.2, 0.4, 0.6, 0.8])
        ex = float(np.median(Yr[band]) / np.median(Yp[band])) if band.sum() > 500 else None
        res[name] = {"exposure_sky_ratio": ex, "Y_p95": r95, "Y_p95_ratio": r95 / p95,
                     "Y_p95_ratio_exposure_matched": r95 / p95 / ex if ex else None, "Y_p50_ratio": np.percentile(Yr[M], 50) / np.percentile(Yp[M], 50),
                     "bright_share": hr[M].mean(), "bright_Y": Yr[hr].mean(), "dark_Y": Yr[M & ~hr].mean(),
                     "rock_share_of_top5": cov[top_r].mean(), "rock_share_of_bright": cov[hr].mean(),
                     "cosi_top5": cosi[top_r].mean(), "cosi_bright": cosi[hr].mean(),
                     "rock_Y_p95": np.percentile(Yr[M & cov], 95) if (M & cov).sum() > 100 else None,
                     "rock_Y_by_cosi": [float(np.median(Yr[M & cov & (q == k)])) if (M & cov & (q == k)).sum() > 200 else None for k in range(5)],
                     "photo_Y_p95_by_cosi": [float(np.percentile(Yp[M & (q == k)], 95)) if (M & (q == k)).sum() > 200 else None for k in range(5)],
                     "render_Y_p95_by_cosi": [float(np.percentile(Yr[M & (q == k)], 95)) if (M & (q == k)).sum() > 200 else None for k in range(5)],
                     "share_by_cosi": [float((M & (q == k)).sum() / M.sum()) for k in range(5)]}

    def r(x):
        if isinstance(x, dict): return {k: r(v) for k, v in x.items()}
        if isinstance(x, list): return [r(v) for v in x]
        if isinstance(x, (float, np.floating)): return round(float(x), 4)
        return x
    res = r(res)
    print(json.dumps(res, indent=1))
    if out:
        Path(out).write_text(json.dumps(res, indent=1))


if __name__ == "__main__":
    main()
