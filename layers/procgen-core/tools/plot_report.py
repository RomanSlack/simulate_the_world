"""Gallery charts for procgen-core (2026-12-10).

Reads out/procgen-core/ (written by `cargo run --release -p stw-procgen-core
--example procgen_report`) and writes PNGs to gallery/2026-12-10/:

  90-procgen-octave-bias.png       octave mean bias per transform (log scale)
  91-procgen-fbm-ridged.png        hillshaded fbm, zero-mean ridged vs S1 ridged
  92-procgen-f32-error-by-w.png    GPU-path f32 error by wavelength, fade fix

Run: /data/stw/.venv/bin/python layers/procgen-core/tools/plot_report.py
"""
import json
import pathlib

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

ROOT = pathlib.Path(__file__).resolve().parents[3]
OUT = ROOT / "out" / "procgen-core"
GAL = ROOT / "gallery" / "2026-12-10"
GAL.mkdir(parents=True, exist_ok=True)

# 90: bias chart
d = json.loads((OUT / "bias.json").read_text())
names = []
for r in d["rows"]:
    if r["transform"] not in names:
        names.append(r["transform"])
ws = sorted({r["w"] for r in d["rows"]})
fig, ax = plt.subplots(figsize=(8, 4.2), dpi=110)
width = 0.25
for k, w in enumerate(ws):
    vals = [abs(next(r["mean"] for r in d["rows"] if r["transform"] == n and r["w"] == w)) for n in names]
    ax.bar(np.arange(len(names)) + (k - 1) * width, vals, width, label=f"wavelength 2^{w} units")
ax.axhline(0.01, color="#b33", lw=1.2, ls="--")
ax.text(len(names) - 0.6, 0.0115, "target 0.01", color="#b33", ha="right", fontsize=8)
ax.set_yscale("log")
ax.set_ylim(1e-5, 1)
ax.set_xticks(np.arange(len(names)))
ax.set_xticklabels(names, fontsize=8)
ax.set_ylabel("|mean| / amplitude (10^6 samples)")
ax.set_title("procgen-core octave mean bias: zero-mean transforms vs S1's 0.55 - |n|", fontsize=10)
ax.legend(fontsize=8, loc="upper left")
fig.tight_layout()
fig.savefig(GAL / "90-procgen-octave-bias.png")
plt.close(fig)


# 91: hillshaded heightfields
def hillshade(h, spacing=4.0):
    gy, gx = np.gradient(h, spacing)
    az, alt = np.radians(315), np.radians(40)
    slope = np.arctan(np.hypot(gx, gy))
    aspect = np.arctan2(-gx, gy)
    return np.clip(np.sin(alt) * np.cos(slope) + np.cos(alt) * np.sin(slope) * np.cos(az - aspect), 0, 1)


fig, axs = plt.subplots(1, 2, figsize=(9, 4.8), dpi=100)
for ax, (name, title) in zip(
    axs,
    [("ridged_zero_mean", "zero-mean ridged (E|n| - |n|)"), ("s1_ridged", "S1 ridged (0.55 - |n|)")],
):
    h = np.fromfile(OUT / f"fbm_{name}.f32", dtype="<f4").reshape(512, 512)
    ax.imshow(hillshade(h), cmap="gray", origin="lower")
    ax.set_title(f"{title}\nmean {h.mean():+.0f} m, std {h.std():.0f} m", fontsize=9)
    ax.set_xticks([])
    ax.set_yticks([])
fig.suptitle("Same lattice, same seeds, 11 octaves (8.6 km to 8 m), 2 km patch of face 4", fontsize=9)
fig.tight_layout()
fig.savefig(GAL / "91-procgen-fbm-ridged.png")
plt.close(fig)

# 92: f32 error by wavelength (CPU f32 path vs f64 reference, 10^5 samples per w,
# measured 2026-12-10 before and after the symmetric fade; GPU 10^7-sample max shown too)
w = [1, 4, 8, 16, 20, 24, 25, 28, 32]
before = [1.109e-6, 1.378e-6, 2.005e-6, 1.917e-6, 2.024e-6, 2.349e-6, 1.854e-6, 1.927e-6, 1.571e-6]
after = [2.335e-7, 2.469e-7, 2.928e-7, 2.702e-7, 2.498e-7, 2.614e-7, 3.231e-7, 3.030e-7, 2.852e-7]
fig, ax = plt.subplots(figsize=(7, 3.8), dpi=110)
ax.semilogy(w, before, "o-", label="direct quintic fade (before)")
ax.semilogy(w, after, "o-", label="symmetric fade, 1 - fade(1 - t) for t > 0.5 (after)")
ax.axhline(3.075e-7, color="#555", lw=1, ls=":")
ax.text(32, 3.4e-7, "GPU max, 10^7 samples: 3.1e-7", ha="right", fontsize=8, color="#555")
ax.axhline(1e-6, color="#b33", lw=1.2, ls="--")
ax.text(1, 1.1e-6, "spec tolerance 1e-6", color="#b33", fontsize=8)
ax.set_xlabel("octave wavelength 2^w finest units")
ax.set_ylabel("max |f32 - f64| / amplitude")
ax.set_title("procgen-core gnoise f32 error by wavelength", fontsize=10)
ax.legend(fontsize=8, loc="center right")
fig.tight_layout()
fig.savefig(GAL / "92-procgen-f32-error-by-w.png")
plt.close(fig)
print("wrote", GAL)
