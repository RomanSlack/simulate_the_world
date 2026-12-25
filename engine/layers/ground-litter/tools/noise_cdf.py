"""Distribution of the value noise in shaders/litter_floor.slang, and the curve that evens it out."""
import numpy as np

r = np.random.default_rng(1)
N = 4_000_000


def octave():
    c, t = r.random((4, N)), r.random((2, N))
    s = t * t * (3 - 2 * t)
    return (c[0] * (1 - s[0]) + c[1] * s[0]) * (1 - s[1]) + (c[2] * (1 - s[0]) + c[3] * s[0]) * s[1] - 0.5


a, b, c = octave(), octave(), octave()
print("standard deviation of an octave", round(a.std(), 4))
q = np.array([0.02, 0.05, 0.1, 0.14, 0.2, 0.3, 0.4])
for name, w in {"near": (0.75, 0.65, 0.40), "two octaves": (0.75, 0.65, 0), "one": (0.75, 0, 0)}.items():
    x = w[0] * a + w[1] * b + w[2] * c
    z = x / (0.2145 * np.hypot(np.hypot(*w[:2]), w[2]))
    row = lambda u: " ".join(f"{(u > 1 - p).mean() / p - 1:+.2f}" for p in q)
    print(f"{name:<12} logistic", row(1 / (1 + np.exp(-1.7 * z))))
    # odd polynomial in t = z / 2.8, fitted to the distribution of all three octaves
    if name == "near":
        zs = np.sort(z)[:: N // 4000]
        u = (np.arange(len(zs)) + 0.5) / len(zs) - 0.5
        t = np.clip(zs / 2.8, -1, 1)
        w8 = 1 / (0.03 + np.minimum(u + 0.5, 0.5 - u))  # relative error in the tails counts
        k = np.linalg.lstsq(np.stack([t, t**3, t**5, t**7], 1) * w8[:, None], u * w8, rcond=None)[0]
        print("coefficients", k.round(3))
    t = np.clip(z / 2.8, -1, 1)
    print(f"{name:<12} fitted  ", row(np.clip(0.5 + t * (k[0] + t * t * (k[1] + t * t * (k[2] + t * t * k[3]))), 0, 1)))
