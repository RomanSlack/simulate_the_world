"""Areas of the leaf outlines in shaders/litter_floor.slang (`lf_leaf`), half length 1."""
import numpy as np

n = 4001
x, y = np.meshgrid(np.linspace(-1.6, 1.6, n), np.linspace(-1.6, 1.6, n))
ss = lambda a, b, v: (lambda t: t * t * (3 - 2 * t))(np.clip((v - a) / (b - a), 0, 1))
body, ay = np.maximum(1 - x * x, 0), abs(y)
q = x + 0.25
r, a = np.hypot(q, y), np.arctan2(y, q)
t = a * 0.875 + 0.5
lobe = abs(t - np.floor(t) - 0.5) * 2
side = 1 - 0.38 * ss(0.6, 2.4, abs(a)) - 0.25 * ss(2.3, 2.9, abs(a))
forms = {
    "round": 0.92 * np.sqrt(body) * (1 - 0.22 * ss(0.35, 1.0, x)) - ay,
    "lobed": (0.20 + 0.36 * (0.5 + 0.5 * np.cos(10.5 * (x - 0.12)))) * (1 + 0.35 * x) * (1 - ss(0.82, 1.0, abs(x))) - ay,
    "palmate": 0.72 * ((1.22 - 0.80 * np.sqrt(lobe)) * side - r),
    "narrow": 0.24 * body * (2 - body) - ay,
}
for k, d in forms.items():
    m = d > 0
    print(k, "area", round(m.mean() * 3.2**2, 3), "reach", round(np.hypot(x, y)[m].max(), 3))
    e = 0.05  # shaded rim, per unit of `lf_leaf` distance; the shader draws none past the tips
    print("   rim", round(((d > -e) & ~m & (abs(x) < 1)).mean() * 3.2**2 / e, 2))
