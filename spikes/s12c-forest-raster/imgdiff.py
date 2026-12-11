"""Quick image diff of two engine/reference images: python3 imgdiff.py <tagA> <tagB>"""
import sys

import numpy as np

from analyze import load, Y

a, b = load(sys.argv[1]), load(sys.argv[2])
ya, yb = a["rgb"] @ Y, b["rgb"] @ Y
m = (a["cov"] + a["gnd"]) > 0.5
print(f"mean Y {ya[m].mean():.5f} vs {yb[m].mean():.5f} (rel {yb[m].mean() / ya[m].mean() - 1:+.4f}); "
      f"C {a['cov'][m].mean():.4f} vs {b['cov'][m].mean():.4f}; px |dY|/Y mean {np.abs(yb - ya)[m].mean() / ya[m].mean():.4f}, "
      f"frac px |dY| > 1% of mean {(np.abs(yb - ya)[m] > 0.01 * ya[m].mean()).mean():.4f}")
