"""S10: roughness spectrum of the generated ground, research 05's method.

Reads probe grids written by `s10-ground-surface probe` (f32 heights, n x n,
spacing s, LOD footprint = s), removes the best-fit plane, Hann window, FFT,
radially averages P (sum of P dk^2 = variance) in 1/6-octave bins, and
reports beta in research 05's bands plus per-octave RMS. Several grids at
different spacings are stitched into one spectrum from 64 m to 2 um.

Usage: python3 -I psd.py out/s10/psd_<site>_*.f32 ... (file names carry n and spacing)
       python3 -I psd.py --site talus   (all scales of one site, from out/s10/psd/)
"""

import glob
import json
import os
import re
import sys

import numpy as np

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "out", "s10")


def spectrum(h, dx):
    n = h.shape[0]
    y, x = np.mgrid[0:n, 0:n].astype(np.float64)
    A = np.c_[x.ravel(), y.ravel(), np.ones(n * n)]
    coef, *_ = np.linalg.lstsq(A, h.ravel(), rcond=None)
    h = h - (A @ coef).reshape(n, n)
    w1 = np.hanning(n)
    w = np.outer(w1, w1)
    F = np.fft.fftshift(np.fft.fft2(h * w))
    P = np.abs(F) ** 2 * dx * dx / (n * n * np.mean(w**2))
    k1 = np.fft.fftshift(np.fft.fftfreq(n, dx))
    kx, ky = np.meshgrid(k1, k1)
    kr = np.hypot(kx, ky)
    dk = 1.0 / (n * dx)
    kmin, kmax = 2.0 / (n * dx), 0.5 / dx
    edges = kmin * 2 ** (np.arange(0, np.log2(kmax / kmin) * 6 + 1) / 6)
    idx = np.digitize(kr.ravel(), edges)
    Pr = P.ravel()
    ks, ps = [], []
    for i in range(1, len(edges)):
        m = idx == i
        if m.sum() > 3:
            ks.append(np.sqrt(edges[i - 1] * edges[i]))
            ps.append(Pr[m].mean())
    ks, ps = np.array(ks)[2:], np.array(ps)[2:]
    # per-octave RMS: sum of P dk^2 over the annulus [1/(2L), 1/L)
    octs = {}
    for L in [2 ** e for e in range(-18, 8)]:
        m = (kr >= 1 / (2 * L)) & (kr < 1 / L)
        if kr.max() >= 1 / L and 1 / (2 * L) >= kmin:
            octs[L] = float(np.sqrt(P[m].sum() * dk * dk))
    return ks, ps, octs


def beta(ks, ps, lo_m, hi_m):
    m = (ks >= 1 / hi_m) & (ks <= 1 / lo_m)
    if m.sum() < 3:
        return None
    return float(-np.polyfit(np.log(ks[m]), np.log(ps[m]), 1)[0])


def load(path):
    m = re.search(r"_n(\d+)_s([0-9.e-]+)\.f32$", path)
    n, s = int(m.group(1)), float(m.group(2))
    h = np.fromfile(path, dtype=np.float32).astype(np.float64).reshape(n, n)
    return h, s


def main():
    if "--site" in sys.argv:
        site = sys.argv[sys.argv.index("--site") + 1]
        tag = sys.argv[sys.argv.index("--tag") + 1] if "--tag" in sys.argv else "grains"
        files = sorted(glob.glob(os.path.join(OUT, "psd", f"{site}_{tag}_n*_s*.f32")), key=lambda p: -load(p)[1])
    else:
        files = [a for a in sys.argv[1:] if a.endswith(".f32")]
    res = {"files": [], "bands": {}, "octave_rms": {}, "curve": []}
    allk, allp = [], []
    prev_kmax = None
    for f in files:
        h, s = load(f)
        ks, ps, octs = spectrum(h, s)
        # stitch: from each finer grid keep only wavenumbers above the coarser grid's range
        keep = ks > prev_kmax if prev_kmax else np.ones_like(ks, bool)
        # also drop the top half-octave (window and LOD fade)
        keep &= ks < 0.35 / s
        allk += list(ks[keep])
        allp += list(ps[keep])
        prev_kmax = ks[keep].max() if keep.any() else prev_kmax
        for L, r in octs.items():
            if L >= 4 * s and L not in res["octave_rms"]:
                res["octave_rms"][L] = r
        res["files"].append({"file": os.path.basename(f), "spacing": s, "n": h.shape[0], "rms": float(h.std())})
    ks, ps = np.array(allk), np.array(allp)
    for name, lo, hi in [("1-4 m", 1, 4), ("4-32 m", 4, 32), ("0.25-1 m", 0.25, 1), ("1-25 cm", 0.01, 0.25), ("1-10 mm", 0.001, 0.01), ("0.1-1 mm", 0.0001, 0.001), ("10-100 um", 1e-5, 1e-4)]:
        res["bands"][name] = beta(ks, ps, lo, hi)
    res["curve"] = [[float(k), float(p)] for k, p in zip(ks, ps)]
    out = os.path.join(OUT, "psd", f"{site}_{tag}_spectrum.json") if "--site" in sys.argv else os.path.join(OUT, "psd_spectrum.json")
    with open(out, "w") as fo:
        json.dump(res, fo)
    print(json.dumps({"bands": res["bands"], "octave_rms": {str(k): round(v, 6) for k, v in sorted(res["octave_rms"].items(), reverse=True)}}, indent=1))


if __name__ == "__main__":
    main()
