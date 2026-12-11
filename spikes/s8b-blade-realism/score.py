#!/usr/bin/env python3
"""S8b scoring: micro/blade_realism_score = (A + I + T) / 3, each in [0, 1].

A  anatomy: cell statistics measured from the GPU classification grid
   (`anatomy` mode) vs literature ranges (sources in README.md).
I  image: matched-scale renders (`micro` mode) vs evaluation-only reference
   micrographs (bench/references/heldout/micro/, manifest references.json):
   radially averaged power spectrum, normalised luminance histogram, oriented
   subband texture statistics. Each distance is expressed relative to the
   distance between two different real micrographs of the same kind, so 1.0
   means "as close to this micrograph as another real specimen is".
T  temporal stability: 16-sample reference shimmer / 1-sample shimmer
   (`shimmer` mode), mean over the distances.
Cost (GPU ms, `zoom` under the exclusive lock) is reported as a gate, not in
the score.

Usage:
  score.py jobs                 write out/s8b/jobs.txt for the micro mode
  score.py anatomy              A from out/s8b/anatomy_grid.bin
  score.py image [tag]          I from out/s8b/micro-<tag>/*.png
  score.py shimmer [tag]        T from out/s8b/shimmer-<tag>.json
  score.py cost <tag>           cost from out/s8b/zoom-<tag>.jsonl + pstate-<tag>.csv
  score.py all <shimmer_tag> <micro_tag>   A, I, T and the composite (JSON on stdout)
"""
import bisect, datetime, json, math, os, sys

import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "../../out/s8b")
REFDIR = os.environ.get("STW_MICRO_REFS", os.path.join(HERE, "../../bench/references/heldout/micro"))
POSITIONS = [(0.0, -120.0), (240.0, 60.0), (-310.0, -300.0)]  # um offsets from the target stoma

# ---- A: anatomy ----------------------------------------------------------------
# (name, statistic, lo, hi, source). Ranges are literature ranges for the
# adaxial blade surface of Festuca pratensis unless noted.
LIT = [
    ("long_len_um", "median length of intercostal long cells", 90, 354,
     "Dani and Kovacs 2011 (near vein 144-354, between stomata 41-84; general long cells 90+)"),
    ("long_wid_um", "median width of intercostal long cells", 9.5, 19, "Dani and Kovacs 2011"),
    ("costal_len_um", "median length of costal long cells", 108, 185, "Dani and Kovacs 2011"),
    ("costal_wid_um", "median width of costal long cells", 4.5, 5.9, "Dani and Kovacs 2011"),
    ("interst_len_um", "median length of interstomatal cells", 41, 84, "Dani and Kovacs 2011"),
    ("stoma_len_um", "median length of stomatal complexes", 24, 37, "Dani and Kovacs 2011 (adaxial)"),
    ("stoma_wid_um", "median width of stomatal complexes", 13, 18, "Dani and Kovacs 2011"),
    ("stoma_density_mm2", "stomata per mm2", 32, 94, "Dani and Kovacs 2011"),
    ("prickle_density_mm2", "prickles per mm2", 8, 100, "Dani and Kovacs 2011"),
    ("stoma_min_gap_um", "smallest gap between stomata in one file (one-cell spacing rule: > 0)", 1, 1e4,
     "one-cell spacing rule, e.g. Nunes et al. 2020 Plant J. (Brachypodium)"),
    ("stomatal_files_per_zone", "stomatal files per intercostal zone", 2, 4, "Dani and Kovacs 2011"),
]


def anatomy():
    meta = json.load(open(os.path.join(OUT, "anatomy_grid.json")))
    nx, ny, st = meta["nx"], meta["ny"], meta["step_um"]
    g = np.fromfile(os.path.join(OUT, "anatomy_grid.bin"), dtype=np.uint32).reshape(ny, nx, 2)
    kind = g[..., 1] & 15
    cfile = g[..., 1] >> 4
    key = (cfile.astype(np.uint64) << np.uint64(32)) | g[..., 0].astype(np.uint64)
    flat = key.ravel()
    uniq, inv = np.unique(flat, return_inverse=True)
    yy, xx = np.indices((ny, nx))
    n = len(uniq)
    umin = np.full(n, 1 << 30); umax = np.full(n, -1); vmin = np.full(n, 1 << 30); vmax = np.full(n, -1)
    np.minimum.at(umin, inv, xx.ravel()); np.maximum.at(umax, inv, xx.ravel())
    np.minimum.at(vmin, inv, yy.ravel()); np.maximum.at(vmax, inv, yy.ravel())
    ck = np.zeros(n, dtype=np.uint32); ck[inv] = kind.ravel()
    inner = (umin > 0) & (umax < nx - 1) & (vmin > 0) & (vmax < ny - 1)
    L = (umax - umin + 1) * st
    W = (vmax - vmin + 1) * st
    area_mm2 = nx * ny * st * st * 1e-6
    # cells cut by the grid edge count as half for densities
    def dens(k):
        m = ck == k
        return (np.sum(m & inner) + 0.5 * np.sum(m & ~inner)) / area_mm2
    def med(k, arr):
        m = (ck == k) & inner
        return float(np.median(arr[m])) if m.any() else float("nan")
    # stomatal gaps along each file: sort stomata by u within a file
    gaps = []
    sk = np.where((ck == 4) & inner)[0]
    files = (uniq[sk] >> np.uint64(32)).astype(np.int64)
    for f in np.unique(files):
        s = sk[files == f]
        o = np.argsort(umin[s])
        a, b = umin[s][o], umax[s][o]
        gaps += list((a[1:] - b[:-1] - 1) * st)
    # stomatal files per intercostal zone: distinct stomatal files per vein period
    sfiles = np.unique(files)
    per_period = {}
    for f in sfiles:
        per_period.setdefault(int(f) // 21, set()).add(int(f) % 21)
    spz = float(np.median([len(v) for v in per_period.values()])) if per_period else 0.0
    m = {
        "long_len_um": med(0, L), "long_wid_um": med(0, W),
        "costal_len_um": med(1, L), "costal_wid_um": med(1, W),
        "interst_len_um": med(5, L),
        "stoma_len_um": med(4, L), "stoma_wid_um": med(4, W),
        "stoma_density_mm2": dens(4), "prickle_density_mm2": dens(6),
        "stoma_min_gap_um": float(min(gaps)) if gaps else 0.0,
        "stomatal_files_per_zone": spz,
        # informational (no literature target)
        "silica_density_mm2": dens(2), "cork_density_mm2": dens(3),
        "kind_area_frac": {str(k): float(np.mean(kind == k)) for k in range(8)},
    }
    sub = {}
    for name, _, lo, hi, _ in LIT:
        x = m[name]
        if not (x == x):
            sub[name] = 0.0
            continue
        # distance outside the range in units of the range's log half-width
        hw = max(math.log(hi / lo) / 2, 0.05)
        d = 0.0 if lo <= x <= hi else min(abs(math.log(max(x, 1e-6) / lo)), abs(math.log(max(x, 1e-6) / hi))) / hw
        sub[name] = math.exp(-d * d)
    A = float(np.mean(list(sub.values())))
    res = {"A": A, "measured": m, "sub": sub}
    json.dump(res, open(os.path.join(OUT, "anatomy.json"), "w"), indent=1)
    return res


# ---- I: image statistics -------------------------------------------------------

def refs():
    return json.load(open(os.path.join(HERE, "references.json")))


def jobs():
    lines = []
    for i, r in enumerate(refs()):
        look = "sem" if r["kind"] == "sem" else "lm"
        for j, (du, dv) in enumerate(POSITIONS):
            lines.append(f"r{i:02d}p{j} {look} {r['um_per_px']:.5f} {du} {dv} 0 0")
    open(os.path.join(OUT, "jobs.txt"), "w").write("\n".join(lines) + "\n")
    return len(lines)


def lum(path, box=None):
    im = Image.open(path).convert("RGB")
    if box:
        im = im.crop(tuple(box))
    a = np.asarray(im, dtype=np.float64)
    return 0.2126 * a[..., 0] + 0.7152 * a[..., 1] + 0.0722 * a[..., 2]


def resample(img, s_from, s_to):
    """Resample an image from s_from um/px to s_to um/px (s_to >= s_from: area average)."""
    if abs(s_to / s_from - 1) < 1e-3:
        return img
    h, w = img.shape
    nw, nh = max(int(round(w * s_from / s_to)), 8), max(int(round(h * s_from / s_to)), 8)
    return np.asarray(Image.fromarray(img.astype(np.float32), mode="F").resize((nw, nh), Image.BOX if s_to > s_from else Image.BICUBIC), dtype=np.float64)


def center_crop(img, h, w):
    H, W = img.shape
    y, x = (H - h) // 2, (W - w) // 2
    return img[y:y + h, x:x + w]


def spectrum(img, s, fbins):
    """Radially averaged power spectrum on physical frequencies (cycles/um), normalised to unit total."""
    a = img - img.mean()
    h, w = a.shape
    win = np.outer(np.hanning(h), np.hanning(w))
    P = np.abs(np.fft.fftshift(np.fft.fft2(a * win))) ** 2
    fy = np.fft.fftshift(np.fft.fftfreq(h, d=s))
    fx = np.fft.fftshift(np.fft.fftfreq(w, d=s))
    fr = np.sqrt(fy[:, None] ** 2 + fx[None, :] ** 2)
    out = []
    for lo, hi in zip(fbins[:-1], fbins[1:]):
        m = (fr >= lo) & (fr < hi)
        out.append(P[m].mean() if m.any() else np.nan)
    out = np.array(out)
    return out / np.nansum(out)


def norm_hist_samples(img):
    q25, q50, q75 = np.percentile(img, [25, 50, 75])
    return np.clip((img.ravel() - q50) / max(q75 - q25, 1e-6), -6, 6)


def wasserstein(a, b):
    qs = np.linspace(0.005, 0.995, 199)
    return float(np.mean(np.abs(np.quantile(a, qs) - np.quantile(b, qs))))


def texture_stats(img):
    """Oriented log-Gabor subband statistics (Portilla-Simoncelli style marginals):
    relative energy per (scale, orientation), orientation-aligned so the dominant
    orientation comes first, plus subband kurtosis per scale (edge sparsity)."""
    a = (img - img.mean()) / (img.std() + 1e-9)
    h, w = a.shape
    F = np.fft.fft2(a)
    fy = np.fft.fftfreq(h)[:, None]
    fx = np.fft.fftfreq(w)[None, :]
    fr = np.sqrt(fx ** 2 + fy ** 2) + 1e-9
    th = np.arctan2(fy, fx)
    nsc, nor = 5, 4
    E = np.zeros((nsc, nor))
    K = np.zeros(nsc)
    for si in range(nsc):
        f0 = 0.25 / 2 ** si
        rad = np.exp(-(np.log(fr / f0) ** 2) / (2 * 0.55 ** 2))
        ks = []
        for oi in range(nor):
            t0 = oi * np.pi / nor
            dt = np.angle(np.exp(1j * 2 * (th - t0))) / 2
            ang = np.exp(-(dt ** 2) / (2 * (np.pi / nor / 1.5) ** 2))
            r = np.real(np.fft.ifft2(F * rad * ang))
            E[si, oi] = np.mean(r ** 2)
            ks.append(np.mean(r ** 4) / (np.mean(r ** 2) ** 2 + 1e-12))
        K[si] = np.log(np.mean(ks))
    tot = E.sum()
    dom = int(np.argmax(E.sum(axis=0)))
    E = np.roll(E, -dom, axis=1) / tot
    return np.log10(E + 1e-6).ravel(), K


CROP_MAX = 768


def feats(img, s, h, w):
    """Features of a luminance image at s um/px, centre-cropped to h x w."""
    a = center_crop(img, h, w)
    field = min(h, w) * s
    fb = np.geomspace(3.0 / field, 0.4 / s, 21)
    e, k = texture_stats(a)
    return {"ps": spectrum(a, s, fb), "hist": norm_hist_samples(a), "tex_e": e, "tex_k": k}


def fdist(fa, fb):
    pa, pb = fa["ps"], fb["ps"]
    ok = np.isfinite(pa) & np.isfinite(pb) & (pa > 0) & (pb > 0)
    d_ps = float(np.sqrt(np.mean((np.log10(pa[ok]) - np.log10(pb[ok])) ** 2)))
    d_h = wasserstein(fa["hist"], fb["hist"])
    d_t = float(np.sqrt(np.mean((fa["tex_e"] - fb["tex_e"]) ** 2)) + 0.5 * np.sqrt(np.mean((fa["tex_k"] - fb["tex_k"]) ** 2)))
    return {"ps": d_ps, "hist": d_h, "tex": d_t}


def pair_dist(a, sa, b, sb):
    """Distances between two luminance images at scales sa, sb (um/px), compared
    at the coarser scale over the common field (at most CROP_MAX px square)."""
    s = max(sa, sb)
    a2, b2 = resample(a, sa, s), resample(b, sb, s)
    h, w = min(a2.shape[0], b2.shape[0], CROP_MAX), min(a2.shape[1], b2.shape[1], CROP_MAX)
    return fdist(feats(a2, s, h, w), feats(b2, s, h, w))


def ref_images():
    out = []
    for i, r in enumerate(refs()):
        p = os.path.join(REFDIR, r["file"])
        if not os.path.exists(p):
            continue
        out.append((i, r, lum(p, r.get("crop_hint"))))
    return out


_RR = None


def ref_spread(rimgs):
    """Median distance between pairs of different real micrographs of the same kind."""
    global _RR
    if _RR is not None:
        return _RR
    cache = os.path.join(OUT, "ref_spread.json")
    key = sorted(r["file"] for _, r, _ in rimgs)
    if os.path.exists(cache):
        c = json.load(open(cache))
        if c.get("key") == key:
            _RR = c["spread"]
            return _RR
    spread = {}
    for kind in ["sem", "lm"]:
        sel = [(r, im) for _, r, im in rimgs if r["kind"] == kind]
        ds = {"ps": [], "hist": [], "tex": []}
        for x in range(len(sel)):
            for y in range(x + 1, len(sel)):
                d = pair_dist(sel[x][1], sel[x][0]["um_per_px"], sel[y][1], sel[y][0]["um_per_px"])
                for k in ds:
                    ds[k].append(d[k])
        spread[kind] = {k: float(np.median(v)) if v else None for k, v in ds.items()}
    json.dump({"key": key, "spread": spread}, open(cache, "w"), indent=1)
    _RR = spread
    return spread


def image_score(micro_dir=None):
    micro_dir = micro_dir or os.path.join(OUT, "micro")
    rimgs = ref_images()
    spread = ref_spread(rimgs)
    per = []
    for i, r, rim in rimgs:
        s = r["um_per_px"]
        ds = []
        rf = None
        for j in range(len(POSITIONS)):
            p = os.path.join(micro_dir, f"r{i:02d}p{j}.png")
            if os.path.exists(p):
                im = lum(p)
                h, w = min(im.shape[0], rim.shape[0], CROP_MAX), min(im.shape[1], rim.shape[1], CROP_MAX)
                if rf is None:
                    rf = feats(rim, s, h, w)
                ds.append(fdist(feats(im, s, h, w), rf))
        if not ds:
            continue
        d = {k: float(np.mean([x[k] for x in ds])) for k in ds[0]}
        sp = spread[r["kind"]]
        sc = {k: (min(1.0, sp[k] / max(d[k], 1e-9)) if sp[k] else None) for k in d}
        vals = [v for v in sc.values() if v is not None]
        per.append({"ref": r["file"], "kind": r["kind"], "dist": d, "score": sc, "mean": float(np.mean(vals))})
    I = float(np.mean([p["mean"] for p in per])) if per else float("nan")
    by_kind = {k: float(np.mean([p["mean"] for p in per if p["kind"] == k])) for k in ["sem", "lm"] if any(p["kind"] == k for p in per)}
    by_metric = {m: float(np.mean([p["score"][m] for p in per if p["score"][m] is not None])) for m in ["ps", "hist", "tex"]}
    res = {"I": I, "by_kind": by_kind, "by_metric": by_metric, "spread": spread, "per_ref": per}
    json.dump(res, open(os.path.join(OUT, "image.json"), "w"), indent=1)
    return res


# ---- T: shimmer ----------------------------------------------------------------

def shimmer(tag="quick"):
    sh = json.load(open(os.path.join(OUT, f"shimmer-{tag}.json")))
    ratios = [min(1.0, x["d2_rms_16spp"] / max(x["d2_rms_1spp"], 1e-9)) for x in sh]
    return {"T": float(np.mean(ratios)), "d2_rms_1spp_mean": float(np.mean([x["d2_rms_1spp"] for x in sh])),
            "d2_rms_1spp": {str(x["d_mm"]): round(x["d2_rms_1spp"], 3) for x in sh},
            "d2_rms_16spp": {str(x["d_mm"]): round(x["d2_rms_16spp"], 3) for x in sh}}


# ---- cost ----------------------------------------------------------------------

def load_pstate(path):
    rows = []
    if not os.path.exists(path):
        return rows
    for line in open(path):
        p = [x.strip() for x in line.split(",")]
        try:
            t = datetime.datetime.strptime(p[0], "%Y/%m/%d %H:%M:%S.%f").timestamp() * 1e3
            rows.append((t, p[1], float(p[2].split()[0])))
        except (ValueError, IndexError):
            pass
    return rows


def pct(v, q):
    s = sorted(v)
    return s[round((len(s) - 1) * q)] if s else float("nan")


def cost(tag):
    frames = [json.loads(l) for l in open(os.path.join(OUT, f"zoom-{tag}.jsonl"))]
    ps = load_pstate(os.path.join(OUT, f"pstate-{tag}.csv"))
    pt = [r[0] for r in ps]
    ok = []
    for f in frames:
        if not ps:
            break
        i = min(bisect.bisect_left(pt, f["wall_ms"]), len(ps) - 1)
        j = max(i - 1, 0)
        k = i if abs(pt[i] - f["wall_ms"]) < abs(pt[j] - f["wall_ms"]) else j
        if ps[k][1] == "P0" and ps[k][2] >= 2500:
            ok.append(f)
    rel = [f for f in ok if f["relief"]]
    return {"frames": len(frames), "full_clock": len(ok),
            "main_ms_p99": pct([f["main_ms"] for f in ok], 0.99), "main_ms_max": max([f["main_ms"] for f in ok], default=None),
            "total_ms_p99": pct([f["total_ms"] for f in ok], 0.99),
            "relief_main_ms_p50": pct([f["main_ms"] for f in rel], 0.5), "relief_main_ms_p99": pct([f["main_ms"] for f in rel], 0.99)}


def main():
    cmd = sys.argv[1] if len(sys.argv) > 1 else "all"
    if cmd == "jobs":
        print(jobs(), "jobs")
    elif cmd == "anatomy":
        print(json.dumps(anatomy(), indent=1))
    elif cmd == "image":
        r = image_score(os.path.join(OUT, f"micro-{sys.argv[2]}") if len(sys.argv) > 2 else None)
        print(json.dumps({k: v for k, v in r.items() if k != "per_ref"}, indent=1))
        for p in r["per_ref"]:
            print(f"  {p['ref']:40s} {p['kind']:3s} mean {p['mean']:.3f}  " + " ".join(f"{k} {v:.3f}" for k, v in p["dist"].items()))
    elif cmd == "shimmer":
        print(json.dumps(shimmer(sys.argv[2] if len(sys.argv) > 2 else "quick"), indent=1))
    elif cmd == "cost":
        print(json.dumps(cost(sys.argv[2]), indent=1))
    elif cmd == "all":
        tag = sys.argv[2] if len(sys.argv) > 2 else "quick"
        mtag = sys.argv[3] if len(sys.argv) > 3 else tag
        A = anatomy()["A"]
        im = image_score(os.path.join(OUT, f"micro-{mtag}"))
        T = shimmer(tag)
        score = (A + im["I"] + T["T"]) / 3
        print(json.dumps({"score": round(score, 4), "A": round(A, 4), "I": round(im["I"], 4), "I_by_kind": im["by_kind"],
                          "I_by_metric": im["by_metric"], "T": round(T["T"], 4), "shimmer_1spp_mean": round(T["d2_rms_1spp_mean"], 3),
                          "shimmer_1spp": T["d2_rms_1spp"]}))


if __name__ == "__main__":
    main()
