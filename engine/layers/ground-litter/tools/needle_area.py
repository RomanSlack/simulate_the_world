"""Real area of the needle combs in shaders/litter_floor.slang: strands are clipped where they
leave their slot, so their area and shadow are not the nominal ones. Prints both per pixel width."""
import numpy as np

r = np.random.default_rng(3)
N = 3_000_000
NW = 0.32


def band(y, w, f):
    return np.clip((np.minimum(y + f / 2, w) - np.maximum(y - f / 2, -w)) / f, 0, 1)


def comb(cell, strands, hl, foot, wide, shift):
    x, y = (r.random((2, N)) - 0.5) * cell
    a = r.random(N) * 2 * np.pi
    ex, ey = x * np.cos(a) + y * np.sin(a), y * np.cos(a) - x * np.sin(a)
    ey = ey + (r.random(N) - 0.5) * 0.12 * ex * ex / (cell / 16)
    sp = 0.70 * cell / strands
    at = ey / sp + strands / 2
    k = np.clip(np.floor(at), 0, strands - 1)
    h = r.random((4, N))
    yy = (at - k - 0.5) * sp - (h[0] - 0.5) * 0.25 * sp - ex * (h[1] - 0.5) * 0.24 / (cell / 16)
    ln = hl * (0.5 + 0.5 * h[2])
    along = np.clip((ln - np.abs(ex - (h[3] - 0.5) * 2 * (hl - ln))) / max(foot, 0.6) + 0.5, 0, 1) * (at >= 0) * (at <= strands)
    d = band(yy, NW, foot) * along
    o = np.maximum(d, band(yy + shift, wide * NW, foot) * along)
    nominal = strands * 4 * NW * hl * 0.75 / cell**2
    return d.mean() / nominal, o.mean() / d.mean()


for cell, strands in ((16, 8), (32, 14)):
    for hl in (0.2 * cell, 0.33 * cell):
        for foot in (0.25, 0.7, 1.0, 1.5, 2.0, 3.0):
            a, o = comb(cell, strands, hl, foot, 1.9, 0.12)
            print(f"cell {cell} half length {hl:4.1f} pixel {foot:4.2f}  area {a:.3f} of nominal, with shadow {o:.2f} x")
