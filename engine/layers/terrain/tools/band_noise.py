"""What the engine draws today outside the lidar, per wavelength (band-30-10).

    python band_noise.py V4_PAGES_DIR UGRC_0P5M_DIR [threads]

Level-19 page plus the refinement noise of `height.rs` (same octaves, amplitude, slope factor and fade;
the gradients are random ones, not the engine's, which changes the pattern but not the spectrum), against
0.5 m lidar averaged to 1 m. Prints relief over the lidar's relief (RMS ratio, median of windows):
  page    the page alone
  today   with the octaves drawn now, noise cells of 16 m and finer
  rule    with three more, cells of 33, 66 and 131 m, every octave times lacks(wave, 80)
  tuned   the same with the slope factor clamp(0.10 + 0.55 slope, 0.10, 0.55), chosen on the fit tiles
"""
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

import band_held as b
from landform_stats import load

UNIT = 16.4 / 2**13  # m
WAVE = 1.4  # main wavelength of gradient noise, in noise cells


def gnoise(ci, cj, rng):
    """Gradient noise of unit RMS on cell coordinates."""
    i0, j0 = np.floor(ci).astype(int), np.floor(cj).astype(int)
    fx, fy = ci - i0, cj - j0
    i0, j0 = i0 - i0.min(), j0 - j0.min()
    a = rng.uniform(0, 2 * np.pi, (j0.max() + 2, i0.max() + 2))
    gx, gy = np.cos(a), np.sin(a)
    f = lambda t: t**3 * (t * (6 * t - 15) + 10)
    v = lambda p, q: gx[j0 + q, i0 + p] * (fx - p) + gy[j0 + q, i0 + p] * (fy - q)
    ux, uy = f(fx), f(fy)
    n = (v(0, 0) * (1 - ux) + v(1, 0) * ux) * (1 - uy) + (v(0, 1) * (1 - ux) + v(1, 1) * ux) * uy
    return n / 0.2157  # RMS with unit gradients, checked below


def one(args):
    k, path, lev = args
    full, dx, e0, n0 = load(path)
    n = min(full.shape) // 4 * 2
    for r in (0, n):
        for c in (0, n):
            h = full[r:r + n, c:c + n]
            if h.shape != (n, n) or np.isnan(h).any():
                continue
            h = h[:n // 2 * 2, :n // 2 * 2].reshape(n // 2, 2, n // 2, 2).mean((1, 3)).astype(np.float64)
            m, d = h.shape[0], 2 * dx
            e, nn = np.meshgrid(e0 + c * dx + (np.arange(m) + .5) * d, n0 - r * dx - (np.arange(m) + .5) * d)
            ci, cj = b.to_cell(19, *b.utm_to_latlon(e, nn))
            p = b.surface(lev, ci, cj)
            if not np.isfinite(p).all():
                return None
            slope = np.hypot(*np.gradient(p, d))
            f, g = np.clip(slope / 0.7, .1, 1), np.clip(.10 + .55 * slope, .10, .55)
            rng = np.random.default_rng(k)
            now, rule, tuned = p.copy(), p.copy(), p.copy()
            for w in range(9, 17):
                lam = UNIT * 2**w
                z = 0.047 * (lam / 1.41) ** 1.07 * gnoise(ci * 2.0 ** (13 - w), cj * 2.0 ** (13 - w), rng)
                now += f * z * (w <= 13)
                z /= np.sqrt(1 + (WAVE * lam / 80) ** 4)
                rule += f * z
                tuned += g * z
            return path.stem, *(np.sqrt(b.spectra(h, s, d)[0][2:, 0]) for s in (p, now, rule, tuned))
    return None


if __name__ == "__main__":
    g = np.meshgrid(np.arange(800) / 16.0, np.arange(800) / 16.0)
    print("noise RMS", round(float(gnoise(*g, np.random.default_rng(1)).std()), 3))
    lev = b.pages(Path(sys.argv[1]) / "L19.pages")
    tiles = [p for p in sorted(Path(sys.argv[2]).glob("*.tif")) if "quarry" not in p.name]
    with ThreadPoolExecutor(int(sys.argv[3]) if len(sys.argv) > 3 else 2) as pool:
        rows = [r for r in pool.map(one, [(k, t, lev) for k, t in enumerate(tiles)]) if r]
    # inside the lidar the level-19 page is a mean of lidar and no guide to the land outside
    inside = {"foothill_424_4518", "foothill_432_4480", "steep_mountain_433_4499", "steep_mountain_433_4520", "steep_mountain_435_4501"}
    rows = [r for r in rows if r[0] not in inside]
    print("wavelength m  " + " ".join(f"{2 ** o:5.1f}" for o in np.arange(2, 8.01, .5)))
    test = lambda t: sum(int(v) for v in t.split("_")[-2:]) % 3 == 0
    for what in ("steep fit", "steep test", "foothill fit", "foothill test", "fan fit", "fan test", "valley fit", "valley test"):
        sel = [r for r in rows if what.split()[0] in r[0] and test(r[0]) == what.endswith("test")]
        if not sel:
            continue
        print(f"{what}, {len(sel)} tiles")
        for k, name in ((1, "page"), (2, "today"), (3, "rule"), (4, "tuned")):
            print(f"  {name:11s} " + " ".join(f"{x:5.2f}" for x in np.median([r[k] for r in sel], 0)))
