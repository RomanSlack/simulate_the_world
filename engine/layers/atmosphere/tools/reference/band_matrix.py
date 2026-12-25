#!/usr/bin/env python3
"""How many wavelengths does the sky need? (scout-skylight, 2026-12-24)

Takes the spectra of the reference cases (skylight_ref.py), keeps only N wavelengths, and fits one
N x 3 matrix to linear Rec.709. Each sun elevation is predicted by a matrix fitted WITHOUT it.
Prints the worst group (sun x {high sky, horizon, haze path}) and the overall rms error of r/g
and b/g. `python3 band_matrix.py` also prints the matrices (rows r, g, b) fitted on all cases, for
spectral radiance per unit TOA solar irradiance in, W m-2 sr-1 out. `--rust` prints the shipping
matrix as BANDS_TO_RGB of src/params.rs (per unit TOA irradiance of each channel).
"""
import json
import sys

import numpy as np

import sky_mc as S

R = [json.loads(x) for x in open(S.WORK / "ref.jsonl")]
Q, T = np.array([r["spectral"] for r in R]), np.array([r["rgb"] for r in R])
SUN = np.array([r["sun"] for r in R])
KIND = np.array(["path" if r["kind"] == "path" else "high" if float(r["zen"]) < 80 else "horizon" for r in R])
Y = T @ [0.2126, 0.7152, 0.0722]
SUNS = (60, 20, 5, 0, -6)


def fit(cols, m):
    w = np.array([1 / (Y[i] * np.sqrt((SUN[m] == SUN[i]).sum())) for i in np.flatnonzero(m)])
    return np.linalg.lstsq(Q[m][:, cols] * w[:, None], T[m] * w[:, None], rcond=None)[0].T


def errors(P):
    e = [np.log(np.maximum(P[:, c] / P[:, 1], 1e-3) / (T[:, c] / T[:, 1])) for c in (0, 2)]
    groups = [g for s in SUNS for k in ("high", "horizon", "path") if (g := (SUN == s) & (KIND == k)).any()]
    rms = lambda x: float(np.sqrt((x ** 2).mean()))
    return max(rms(x[g]) for x in e for g in groups), rms(e[0]), rms(e[1])


if __name__ == "__main__":
    i = lambda nm: [int(np.argmin(abs(S.WL - w))) for w in nm]
    toa = S.rgb(np.ones(len(S.WL)))[1]
    shipping = np.array([np.interp(w, S.WL, q) for q in Q for w in (630, 550, 445)]).reshape(-1, 3) * toa * [0.8837, 1.0222, 1.0146]
    print("630 550 445, fixed band factors (shipping): worst group %.3f, rms r/g %.3f, b/g %.3f" % errors(shipping))
    for nm in ((630, 550, 450), (610, 550, 450), (620, 560, 460, 440), (660, 590, 560, 500, 440)):
        P = np.zeros_like(T)
        for s in SUNS:
            P[SUN == s] = Q[SUN == s][:, i(nm)] @ fit(i(nm), SUN != s).T
        print(*nm, "held-out sun: worst group %.3f, rms r/g %.3f, b/g %.3f" % errors(P))
        print(np.array2string(fit(i(nm), SUN < 99), precision=2, suppress_small=True))
    if "--rust" in sys.argv:
        m = fit(i((620, 560, 460, 440)), SUN < 99) / toa[:, None]
        print("\n".join("    [%.5f, %.5f, %.5f, %.5f]," % tuple(r) for r in m), "// sums", m.sum(1).round(3))
