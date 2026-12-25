"""Which numbers tell real relief from noise of the same strength? No generator. Runs beside check_forms.py on the pod.

Windows of 256 m round the places check_forms drew for its forms. Kinds of noise per window: `iso`, isotropic Gaussian with the window's
own octaves, and `phase`, the window's own spectrum (so also its direction) with random phases. Third, the cheat: `patch`, `iso` times a smooth
random strength, which makes noise patchy and gives it heavy tails without making one line. A measure is chosen on the `fit` windows and read on `test`.
"""
import numpy as np
from numba import njit
from scipy.ndimage import gaussian_filter, label, uniform_filter

import check_forms as c

N = 256
BASIS = c.basis(14)
FORMS = "moraines ribs fans taluscones chutes debrisflows cirques".split()


@njit
def pits(z):
    """Share of ground under more than 5 cm of standing water, after filling."""
    n = z.shape[0]
    f = np.full_like(z, 1e9)
    f[0], f[-1], f[:, 0], f[:, -1] = z[0], z[-1], z[:, 0], z[:, -1]
    moved = True
    while moved:
        moved = False
        for turn in range(2):
            for a in range(n * n):
                q = a if turn == 0 else n * n - 1 - a
                y, x = q // n, q % n
                if 0 < y < n - 1 and 0 < x < n - 1 and f[y, x] > z[y, x]:
                    v = max(z[y, x], f[y - 1:y + 2, x - 1:x + 2].min())
                    if v < f[y, x]:
                        f[y, x], moved = v, True
    return np.mean(f - z > 0.05)


def measures(r, co):
    """r: relief without the coarse surface co."""
    r = r - r.mean()
    out = {}
    for s in (1, 2, 4):
        g = gaussian_filter(r, s)
        lap = (np.roll(g, 1, 0) + np.roll(g, -1, 0) + np.roll(g, 1, 1) + np.roll(g, -1, 1) - 4 * g)[8:-8, 8:-8]
        lap = lap / lap.std()
        out[f"creases_{s}m"] = np.mean(lap ** 4)
        out[f"skew_{s}m"] = np.mean(lap ** 3)
        for name, m in (("hollow", lap > np.quantile(lap, .9)), ("rib", lap < np.quantile(lap, .1))):
            size = np.bincount(label(m, np.ones((3, 3)))[0].ravel())[1:]
            out[f"longest_{name}_{s}m"] = size.max() / m.sum()
        gy, gx = np.gradient(g)
        w = 6 * s
        a, b, d = (gaussian_filter(v, w) for v in (gx * gx, gy * gy, gx * gy))
        out[f"grain_{s}m"] = np.mean((np.hypot(a - b, 2 * d) / (a + b + 1e-12))[8:-8, 8:-8])
        band = g - gaussian_filter(r, 2 * s)
        local = np.log(np.sqrt(uniform_filter(band ** 2, 12 * s)) + 1e-4)[8:-8, 8:-8]
        out[f"patchy_{s}m"] = local.std()
    out["pits"] = pits(co + r)
    return out


def phase(r, rng):
    w = np.outer(np.hanning(N), np.hanning(N)) ** .1  # little weight on the frame, so the edges make no cross in the spectrum
    f = np.fft.fft2((r - r.mean()) * w)
    p = np.fft.fft2(rng.standard_normal((N, N)))
    q = np.fft.ifft2(np.abs(f) * p / np.abs(p)).real
    return q * r.std() / q.std()


def iso(r, rng):
    every = np.ones((N, N), bool)
    f = np.fft.fft2(rng.standard_normal((N, N)))
    k = np.hypot(*np.meshgrid(np.fft.fftfreq(N), np.fft.fftfreq(N)))
    b = [np.fft.ifft2(f * ((k <= 1 / (2 << o)) & (k > 1 / (4 << o)))).real for o in range(4)]
    p = np.array([c.octaves(x, every) ** 2 for x in b]).T
    amp = c.octaves(r, every)
    v = c.nnls(p / amp[:, None] ** 2, np.ones(4))[0]
    return sum(x * np.sqrt(s) for x, s in zip(b, v))


def patch(r, rng):
    e = gaussian_filter(rng.standard_normal((N, N)), 12)
    q = iso(r, rng) * np.exp(0.6 * e / e.std())
    return q * r.std() / q.std()


def main():
    meta = c.json.load(open(c.R / "meta.json"))
    seen, rows = set(), []
    for form in FORMS:
        for l in (c.R / f"{form}.list").read_text().splitlines():
            q = l.split()
            if q[0] not in ("fit", "test"):
                continue
            name, x, y = q[1][:-6], int(float(q[2])) + 440000 - 64, int(float(q[3])) + 4500000 - 64
            w, s, _ = meta[name]
            key = (name, x // 256, y // 256)
            h = np.load(c.R / f"{name}.npy", mmap_mode="r")
            a, b = y // 32 * 32 - s - 96, (x - w) // 32 * 32 - 96
            if key in seen or a < 0 or b < 0 or a + 448 > h.shape[0] or b + 448 > h.shape[1]:
                continue
            seen.add(key)
            z = np.array(h[a:a + 448, b:b + 448], dtype=np.float64)
            if np.isnan(z).any():
                continue
            co = (BASIS @ c.block(z, 32) @ BASIS.T)[96:352, 96:352]
            r = z[96:352, 96:352] - co
            rng = np.random.default_rng([x, y])
            rows.append((q[0], form, measures(r, co), measures(iso(r, rng), co), measures(phase(r, rng), co), measures(patch(r, rng), co)))
    print("windows fit", sum(r[0] == "fit" for r in rows), "test", sum(r[0] == "test" for r in rows))
    out = []
    for m in rows[0][2]:
        v = {s: np.array([[r[k][m] for k in (2, 3, 4, 5)] for r in rows if r[0] == s]) for s in ("fit", "test")}
        f, t = v["fit"], v["test"]
        up = np.median(f[:, 0]) > np.median(f[:, 1])
        sign = 1 if up else -1
        # one threshold, half way between the medians of real and iso on the fit windows
        cut = {k: (np.median(f[:, 0]) + np.median(f[:, k])) / 2 for k in (1, 2)}
        own = [np.mean(sign * (t[:, 0] - t[:, k]) > 0) for k in (1, 2)]
        right = [np.mean(np.r_[sign * (t[:, 0] - cut[k]) > 0, sign * (t[:, k] - cut[k]) < 0]) for k in (1, 2)]
        out.append((min(own), m, "above" if up else "below", *np.median(t, 0).round(3).tolist(), *np.round(own + right, 2).tolist()))
    print("measure | real is | median test: real, iso, phase | share of test windows real is on that side of iso, phase | right by one threshold: iso, phase")
    for o in sorted(out, reverse=True):
        print(*o[1:])
    # The rule to propose: inside the middle 80 % of the real fit windows, in every one of a few numbers.
    print("inside the band of real fit windows (10 to 90 %): real, iso, phase, patch, on test windows")
    ok = {}
    for m in rows[0][2]:
        lo, hi = np.quantile([r[2][m] for r in rows if r[0] == "fit"], [.1, .9])
        ok[m] = np.array([[lo <= r[k][m] <= hi for k in (2, 3, 4, 5)] for r in rows if r[0] == "test"])
        print(" ", m, "band", round(lo, 3), round(hi, 3), ok[m].mean(0).round(2).tolist())
    for s in (("patchy_4m", "longest_hollow_4m"), ("patchy_2m", "longest_hollow_2m"), ("longest_hollow_4m", "grain_4m"), ("patchy_4m", "longest_hollow_4m", "grain_4m")):
        print("  all of", s, np.all([ok[m] for m in s], 0).mean(0).round(2).tolist())


main()
