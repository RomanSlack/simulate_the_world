#!/usr/bin/env python3
"""Fit the 3x3 that takes MODIS bands 1, 4, 3 (620-670, 545-565, 459-479 nm: what terrain's albedo
pages hold) to linear Rec.709 (ADR 0034 step 3), and report the residual per class.

    band_matrix.py [--data DIR]

Rows sum to 1, so a grey surface (rock, snow, cloud shadow) stays exactly grey. Every class has
the same weight and every spectrum is divided by its own luminance, so dark forest counts as much
as bright soil. Spectra: the entries of measured_optics_entries.py by group, the Colorado rangeland plots of
splib07 (measured soil and plant mixtures), and NEON airborne spectra of Red Butte Canyon
(data-pipeline-0013) when neon/redb_canopy_spectra.npz is there.
"""
import argparse
import os
import pathlib

import numpy as np

from measured_optics import READERS
from measured_optics_entries import ENTRIES
from spectra_to_rgb import RESP, WL, to_bands, to_lab, to_rgb

Y = np.array([0.2126729, 0.7151522, 0.0721750])


def pairs(root, specs):
    out = []
    for reader, pat in specs:
        for _, wl, q in READERS[reader](root, pat):
            if wl is None:
                continue
            c, ok = to_rgb(wl, q), np.isfinite(q)
            if c is not None and c.max() < 1.2 and c @ Y > 0.005:
                out.append((to_bands(wl[ok], q[ok]), c))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", type=pathlib.Path,
                    default=pathlib.Path(os.environ.get("STW_DATA", "/data/stw")) / "raw/spectral_libraries")
    root = ap.parse_args().data
    cls = {}
    for e in ENTRIES:
        g, i = e["group"], e["id"]
        k = ("green leaf" if g.startswith("Green") else "canopy" if g.startswith("Whole") else "snow" if g.startswith("Snow")
             else None if i.startswith(("autumn", "lichen_orange", "lichen_bright")) else "dry plant, bark" if g.startswith("Autumn") else "rock, soil")
        if k:
            p = pairs(root, e["r"])
            cls.setdefault(k, []).extend(p[:: max(1, len(p) // 20)])  # at most about 20 per material
    cls["rangeland plot"] = pairs(root, [("splib", "Rangeland_*")])
    f = root / "neon/redb_canopy_spectra.npz"
    if f.exists():
        z = np.load(f)
        w, S = z["w"], z["S"]
        ndvi = (S[:, np.abs(w - 860).argmin()] - S[:, np.abs(w - 660).argmin()]) / (S[:, np.abs(w - 860).argmin()] + S[:, np.abs(w - 660).argmin()] + 1e-6)
        for name, m in (("NEON open ground", (ndvi > 0.15) & (ndvi < 0.5)), ("NEON canopy", ndvi > 0.7)):
            cls[name] = [(b, c) for q in S[m][::max(1, m.sum() // 400)]
                         for b, c in [(to_bands(w, q), to_rgb(w, q))] if c @ Y > 0.005]
    A, C, W = [], [], []
    for p in cls.values():
        b, c = (np.array(x) for x in zip(*p))
        s = 1 / (c @ Y)[:, None]
        A.append(b * s), C.append(c * s), W.append(np.full(len(b), 1 / len(b)))
    A, C, W = np.vstack(A), np.vstack(C), np.sqrt(np.concatenate(W))[:, None]
    M = np.zeros((3, 3))
    for c in range(3):  # row = e_c + x (b_j - b_c): sums to 1
        o = [j for j in range(3) if j != c]
        x, *_ = np.linalg.lstsq((A[:, o] - A[:, [c]]) * W, (C[:, c] - A[:, c]) * W[:, 0], rcond=None)
        M[c, o], M[c, c] = x, 1 - x.sum()
    print("bands (R 620-670, G 545-565, B 459-479) to Rec.709, rows sum to 1:\n", M.round(4).tolist())
    other = np.array([[0.686, 0.504, -0.149], [0.020, 0.737, 0.227], [-0.257, -0.180, 1.527]])
    print(f"{'class':18s} {'n':>4s}  colour/band (identity error)  | after matrix, median rel err R G B  | Lab bias a b before, after | NEON-only matrix rel err")
    for k, p in cls.items():
        b, c = (np.array(x) for x in zip(*p))
        s = (c @ Y)[:, None]
        e = lambda q: np.median((q - c) / s, 0)
        d = lambda q: np.median(to_lab(q) - to_lab(c), 0)[1:]
        print(f"{k:18s} {len(p):4d}  {np.median(c / b, 0).round(2)}  | {(e(b @ M.T) * 100).round(1)}% (was {(e(b) * 100).round(1)}%) | "
              f"{d(b).round(1)} {d(b @ M.T).round(1)} | {(e(b @ other.T) * 100).round(1)}% ab {d(b @ other.T).round(1)}")
    print("grey 0.3 through the NEON-only matrix:", (other @ np.full(3, 0.3)).round(3))
    return M


if __name__ == "__main__":
    main()
