"""Judge soil-slope generators against ground that two surveys share.

    python creep_compare.py BINARY NAMES [fit|test] [PICTURE.png]     (NAMES: steered or steered,stamps)

Windows of 256 m in x43y450. The 2013 and 2023 surveys each lose the same smooth surface (32 m block
means, Catmull-Rom); the generators get only that surface's fields and are treated the same way. Products of the two
surveys keep the ground and drop the noise. Split by 1 km square as in landform_stats.py.
"""
import subprocess
import sys

import numpy as np
from creep_measure import D, F, N, W, down, fields, up32
from landform_stats import load, slopes

TEST = "test" in sys.argv
SIZE, PAD = 128 if TEST else 256, 64
O = (1, 2, 4, 8, 16)
# Test windows of creep.rs (its WINDOWS, 128 m), east and north of the middle. More are drawn by seed.
THEIRS = ((434416, 4498656), (433392, 4493920), (433264, 4493920), (433136, 4493920), (433392, 4493536), (433264, 4493536))
DRAWN, SEEDS = 12, 3


def crop(h, x, y):
    return h[y - PAD:y + SIZE + PAD, x - PAD:x + SIZE + PAD]


def grid(c, p=PAD // 32):
    """Bilinear from 32 m cells to 1 m, inner window only."""
    t = (np.arange(SIZE) + .5) / 32 - .5 + p
    i, f = np.floor(t).astype(int), (t % 1).astype(np.float32)
    r = c[i] * (1 - f)[:, None] + c[i + 1] * f[:, None]
    return (r[:, i] * (1 - f) + r[:, i + 1] * f).astype(np.float32)


def octs(a, b):
    """Shared power per octave, one value per 32 m cell."""
    out = []
    for q in O:
        A, B = down(a), down(b)
        p = (a - A.repeat(2, 0).repeat(2, 1)) * (b - B.repeat(2, 0).repeat(2, 1))
        out.append(down(p, 32 // q))
        a, b = A, B
    return np.array(out)


def shape(a, b, de, dn):
    """Across over down gradient variance at 2, 4, 8 m; curvature across over along at 4 m; skew at 4 m."""
    out = []
    for q in (2, 4, 8):
        E, G = down(de, q), down(dn, q)
        g = []
        for m in (down(a, q), down(b, q)):
            y, x = np.gradient(m, q)
            g.append((x * E - y * G, x * G + y * E))
        out.append(np.mean(g[0][1] * g[1][1]) / np.mean(g[0][0] * g[1][0]))
    m = down(a + b, 4)
    l = 4 * m - sum(np.roll(m, s, x) for s in (-1, 1) for x in (0, 1))
    l = l[2:-2, 2:-2]
    return np.array(out + [np.mean(l**3) / np.mean(l**2)**1.5, np.mean(l**4) / np.mean(l**2)**2])


def pick(hs, want, count, seed):
    """Seeded draw of soil windows: slope 8 to 40 degrees, no rock, both surveys whole."""
    rng, got = np.random.default_rng(seed), []
    while len(got) < count:
        x, y = (int(v) * 32 for v in rng.integers(4, 300, 2))
        e, n = W + x + SIZE / 2, N - y - SIZE / 2
        if ((e // 1000 + n // 1000) % 3 == 0) != (want == "test"):
            continue
        if ok(hs, x, y) and all(abs(x - a) + abs(y - b) > SIZE for a, b in got):
            got.append((x, y))
    return got


def ok(hs, x, y):
    w = [crop(h, x, y) for h in hs]
    if w[0].shape != (SIZE + 2 * PAD,) * 2 or not np.isfinite(w[0] + w[1]).all():
        return False
    s = fields(down(w[1], 32))[0][2:-2, 2:-2]
    gy, gx = np.gradient(down(w[1], 4), 4)
    steep = np.degrees(np.arctan(np.hypot(gx, gy)))[16:-16, 16:-16]
    t = np.degrees(np.arctan(s))
    return bool(t.min() > 8 and t.max() < 40 and np.quantile(steep, .99) < min(45, np.median(t) + 14))


def shade(h):
    y, x = np.gradient(h)
    n = np.sqrt(1 + x * x + y * y)
    return (np.clip((x * .5 + y * .5 + .7071) / n, 0, 1) * 255).astype(np.uint8)


def prepare(want):
    """Windows of a split: residuals of both surveys, smooth surface, fall; writes fields.f32."""
    hs = []
    for f in F:
        h, dx, e0, n0 = load(f)
        x, y = int(round(W - e0)), int(round(n0 - N))
        hs.append(h[y:y + 9984, x:x + 9984])
    if want == "fit":
        at = pick(hs, "fit", 16, 43)
    else:
        at = [(int(e - W - SIZE / 2) // 32 * 32, int(N - n - SIZE / 2) // 32 * 32) for e, n in THEIRS] + pick(hs, "test", DRAWN, 20261225)
    real, base, planes, falls = [], [], [], []
    k = slice(PAD, -PAD)
    for x, y in at:
        w = [crop(h, x, y) for h in hs]
        c = [down(h, 32) for h in w]
        real.append([(h - up32(m))[k, k] for h, m in zip(w, c)])
        base.append(up32(c[1])[k, k])
        s, de, dn, al, ac = fields(c[1])
        planes.append(np.stack([grid(v) for v in (-s * de, -s * dn, al, ac, c[1])]))
        l = np.hypot(*planes[-1][:2])
        falls.append((-planes[-1][0] / l, -planes[-1][1] / l))
    np.concatenate(planes).astype("<f4").tofile("fields.f32")
    return [(W + x + SIZE // 2, N - y - SIZE // 2) for x, y in at], real, base, falls


def lay(binary, names, count, seed=7):
    """Heights each generator adds, one (window, y, x) stack per name."""
    out = binary + ".f32"
    print(subprocess.run([binary, "fields.f32", str(SIZE), str(count), out, str(seed)], check=True, capture_output=True, text=True).stdout.strip())
    return dict(zip(names, np.fromfile(out, "<f4").reshape(count, len(names), SIZE, SIZE).swapaxes(0, 1)))


def rows(pairs, base, falls):
    out = []
    for (a, b), h, f in zip(pairs, base, falls):
        p = octs(a, b)
        out.append(dict(rms=np.sqrt(np.maximum(p.mean((1, 2)), 1e-8)), cells=p.reshape(5, -1),
                        slope=slopes(down(h + (a + b) / 2, 2), 2), shape=shape(a, b, *f)))
    return out


def report(name, t, L, short=False):
    ratio = np.array([r["rms"] for r in t]) / np.array([r["rms"] for r in L])
    sl = np.array([r["slope"] - q["slope"] for r, q in zip(t, L)])
    q = [np.sqrt(np.maximum(np.quantile(np.concatenate([r["cells"] for r in v], 1), (.1, .5, .9), axis=1), 0)) * 100 for v in (t, L)]
    gap = np.abs(np.log(np.maximum(q[0], .1) / np.maximum(q[1], .1)))
    print(f"\n{name}: octaves {np.abs(np.log(ratio)).mean():.3f}  cells {gap.mean():.3f}  slopes {np.abs(sl).mean():.3f}"
          f"\n  RMS over lidar, octaves 1..16 m, middle window {np.round(np.median(ratio, 0), 2)}"
          f"\n  slope quantiles minus lidar, degrees {np.round(sl.mean(0), 2)}"
          f"\n  across/down at 2, 4, 8 m; skew, kurtosis of curvature {np.round(np.median([r['shape'] for r in t], 0), 2)}"
          f"\n  cells p10, p50, p90, cm {np.round(q[0], 1).tolist()}")
    if not short:
        print("  per window: octaves", np.round(np.abs(np.log(ratio)).mean(1), 2), "slopes", np.round(np.abs(sl).mean(1), 2))


if __name__ == "__main__":
    names, want = sys.argv[2].split(","), sys.argv[3]
    at, real, base, falls = prepare(want)
    print("windows (east, north of the middle):", at)
    L = rows(real, base, falls)
    runs = [lay(sys.argv[1], names, len(at), s) for s in range(SEEDS if TEST else 1)]
    parts = [("its six windows", 0, 6), ("two drawn", 6, 8), ("all drawn", 6, len(at))] if TEST else [("fit", 0, len(at))]
    for title, a, b in parts:
        print(f"\n== {title}")
        report("lidar", L[a:b], L[a:b], True)
        for name in names:
            t = [r for m in runs for r in rows([(v, v) for v in m[name][a:b]], base[a:b], falls[a:b])]
            report(name, t, L[a:b] * len(runs), len(at) > 8 and b == len(at))
    if len(sys.argv) > 4:
        from PIL import Image
        line = [np.hstack([shade(h)] + [shade(h + sum(r) / 2)] + [shade(h + m[i]) for m in runs[0].values()])
                for i, (h, r) in enumerate(zip(base, real))][:8]
        Image.fromarray(np.vstack(line)).save(sys.argv[4], quality=88)
