"""How much of a view's colour is air (ADR 0184): takes the fixed-exposure renders of
`bench/haze.sh split` (full, surface without air, air alone, gases only, layered haze) and the
photo, undoes the camera curve (DoRF median, optics.slang) and compares boxes and distance bands
in linear light.
  /data/stw/.venv/bin/python bench/haze_split.py out/split vv014 [more views]"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent

DATA = Path(__import__("os").environ.get("STW_DATA", "/data/stw"))
REC709 = np.array([0.2126, 0.7152, 0.0722])
# x0, y0, x1, y1 in full-size pixels
BOXES = {
    "vv014": {"oak brush": (1000, 1080, 1700, 1230), "cliff": (1290, 420, 1530, 680), "conifers in shade": (1310, 700, 1400, 860),
              "conifers left": (230, 1050, 500, 1190)},
    "vv001": {"right face": None, "whole range": None},
    "vv009": {"far range": None},
}


def linear(path):
    c = np.asarray(Image.open(path).convert("RGB"), dtype=np.float64) / 255.0
    n = 1.0976
    kn = 0.2343 ** n
    y = np.minimum(c / (1.0 + kn), 0.999 / (1.0 + kn))  # c = x^n / (x^n + kn) (1 + kn)
    return (y * kn / (1.0 - y)) ** (1.0 / n)


def ratios(rgb):
    return np.log(rgb[2] / rgb[1]), np.log(rgb[0] / rgb[1])


out = Path(sys.argv[1])
for v in sys.argv[2:]:
    view = json.loads((HERE / "mountains/views.json").read_text())[v]
    photo8 = np.asarray(Image.open(DATA / view["photo"]).convert("RGB"))
    photo = linear(DATA / view["photo"])
    im = {k: linear(out / f"{v}-{k}.png") for k in ("full", "surface", "air", "noaer", "layer") if (out / f"{v}-{k}.png").exists()}
    dist = np.load(DATA / f"derived/bench/mountains/{v}_dist.npy")
    mask = Image.new("L", photo8.shape[1::-1], 0)  # the scorecard's mountain polygon, foreground objects out
    ImageDraw.Draw(mask).polygon([tuple(p) for p in view["region"]], fill=255)
    for poly in view.get("exclude", []):
        ImageDraw.Draw(mask).polygon([tuple(p) for p in poly], fill=0)
    M = np.asarray(mask) > 0
    if "neutral" in view:  # the photo camera's cast, as score.py
        g = np.mean([photo[b[1]:b[3], b[0]:b[2]].reshape(-1, 3).mean(0) for b in (n["box"] for n in view["neutral"])], 0)
        photo = photo * (g[1] / g)
    M &= np.isfinite(dist)
    print(f"== {v}")
    sets = {}
    for name, b in BOXES[v].items():
        if b is None:
            continue
        m = np.zeros_like(M); m[b[1]:b[3], b[0]:b[2]] = True
        sets[name] = m & np.isfinite(dist)
    edges = np.nanpercentile(dist[M], [0, 33, 67, 100])
    for a, b in zip(edges[:-1], edges[1:]):
        sets[f"range {a / 1e3:.1f}-{b / 1e3:.1f} km"] = M & (dist >= a) & (dist < b)
    for name, m in sets.items():
        km = np.nanmedian(dist[m]) / 1e3
        px = {k: x[m] for k, x in im.items()}
        px["photo"] = photo[m]
        for tone in ("all", "dark"):
            pick = {}
            for k in ("full", "photo"):
                y = px[k] @ REC709
                pick[k] = y <= np.percentile(y, 25) if tone == "dark" else np.ones(len(y), bool)
            mean = {k: px[k][pick["photo" if k == "photo" else "full"]].mean(0) for k in px}
            full, surf, air, ph = mean["full"], mean["surface"], mean["air"], mean["photo"]
            gap = ratios(full)[0] - ratios(ph)[0]
            line = [f"{name:22s} {km:5.1f} km {tone:4s}", "air share rgb " + " ".join(f"{x:.2f}" for x in air / full)]
            line.append("b/g photo %.2f full %.2f surface %.2f" % tuple(np.exp(ratios(x)[0]) for x in (ph, full, surf)))
            line.append("r/g photo %.2f full %.2f surface %.2f" % tuple(np.exp(ratios(x)[1]) for x in (ph, full, surf)))
            for k in ("noaer", "layer"):
                if k in mean:
                    line.append(f"{k} b/g {np.exp(ratios(mean[k])[0]):.2f}")
            line.append(f"gap ln b/g {gap:+.2f}, air 10% lower closes {100 * (ratios(full)[0] - ratios(full - 0.1 * air)[0]) / gap if abs(gap) > 0.02 else float('nan'):.0f}%")
            print(" | ".join(line))
        con = {k: (lambda y: np.percentile(y, 95) / np.percentile(y, 5))(px[k] @ REC709) for k in px}
        print(f"{'':22s} contrast p95/p5 " + " ".join(f"{k} {x:.2f}" for k, x in con.items()))
