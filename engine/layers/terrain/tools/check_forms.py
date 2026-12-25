"""check-forms: judges landform generators on windows it draws itself. Rules and margins: docs/research/landforms/check.md.

    python check_forms.py prep            1 m and 16 m grids, then `fields`: what form-place says of every 16 m cell
    python check_forms.py judge FORM ...  one JSON line per form in out.jsonl, windows and pictures beside it
"""
import json
import os
import subprocess
import sys
from pathlib import Path

import numpy as np
import tifffile
from scipy.ndimage import map_coordinates
from scipy.optimize import nnls

R = Path("/root/l6/check-forms")
L = Path("/root/l6/lidar")
MOSAIC = [L / "usgs_3dep_1m" / f for f in ("USGS_1M_12_x42y451_UT_2023SaltLakeCo_C24.tif", "USGS_1M_12_x43y450_UT_2023SaltLakeCo_C24.tif",
          "USGS_1M_12_x43y451_UT_2023SaltLakeCo_C24.tif", "USGS_1M_12_x44y450_UT_StatewideNCentral_2020_A20.tif")]
MARGIN = np.array([2.5, 0.5, 0.3, 0.5])
SEEDS = (1,)


def load(path):
    with tifffile.TiffFile(path) as t:
        p = t.pages[0]
        dx, tie = p.tags["ModelPixelScaleTag"].value[0], p.tags["ModelTiepointTag"].value
        h = p.asarray().astype(np.float32)
    h[(h < -500) | (h > 9000)] = np.nan
    if dx < 0.75:
        h = h[:h.shape[0] // 2 * 2, :h.shape[1] // 2 * 2]
        h = (h[::2, ::2] + h[1::2, ::2] + h[::2, 1::2] + h[1::2, 1::2]) / 4
    return h[::-1], int(round(tie[3])), int(round(tie[4])) - h.shape[0]  # rows run north; south-west corner


def grids():
    """name -> (1 m heights, west, south): the 3DEP mosaic and each 1 km tile, corners on the 32 m grid."""
    out = {}
    w, s, n = 420000, 4489984, 30016
    m = np.full((n, n), np.nan, np.float32)
    for p in MOSAIC:
        h, e0, n0 = load(p)
        y, x = n0 - s, e0 - w
        a, b = max(0, -y), max(0, -x)
        q = h[a:min(h.shape[0], n - y), b:min(h.shape[1], n - x)]
        t = m[y + a:y + a + q.shape[0], x + b:x + b + q.shape[1]]
        np.copyto(t, q, where=np.isnan(t))
    out["mosaic"] = (m, w, s)
    for p in sorted((L / "ugrc_wasatch_2013_0p5m").glob("*.tif")):
        h, e0, n0 = load(p)
        a, b = -n0 % 32, -(e0 - 440000) % 32
        a = -(n0 - 4500000) % 32
        k = min(h.shape[0] - a, h.shape[1] - b) // 32 * 32
        out[p.stem] = (h[a:a + k, b:b + k], e0 + b, n0 + a)
    return out


def block(a, k):
    s = a.shape
    return a.reshape(s[0] // k, k, s[1] // k, k).mean((1, 3))


def prep():
    meta = {}
    for name, (h, w, s) in grids().items():
        np.save(R / f"{name}.npy", h)
        g = block(h, 16)
        hole = np.isnan(g)
        g[hole] = 1200.0
        g.astype("<f4").tofile(R / f"{name}.h16")
        np.save(R / f"{name}.hole.npy", hole)
        meta[name] = (w, s, g.shape[0])
    (R / "meta.json").write_text(json.dumps(meta))

    fields()


def fields():
    for name, (w, s, n) in json.load(open(R / "meta.json")).items():
        subprocess.run([R / "check", "fields", R / f"{name}.h16", str(n), str(w - 440000), str(s - 4500000), R / "utah.ground", R / f"{name}.cells"], check=True)


def basis(n=10):
    """Cubic interpolation of n cells of 32 m to 1 m as a matrix that keeps the cell means."""
    t = (np.arange(n * 32) + .5) / 32 - .5
    a = np.array([map_coordinates(r, [t], order=3, mode="nearest") for r in np.eye(n)]).T
    return a @ np.linalg.inv(a.reshape(n, 32, n).mean(1))


BASIS = basis()


def smooth_surface(m):
    """1 m surface over 10 x 10 cells of 32 m whose block means are m."""
    return BASIS @ m @ BASIS.T


def slopes(z, k):
    gy, gx = np.gradient(z)
    return np.quantile(np.degrees(np.arctan(np.hypot(gx, gy)))[k], [.25, .5, .75, .9])


def octaves(r, k):
    out, k = [], k.astype(float)
    for _ in range(4):
        b, kb = block(r, 2), block(k, 2)
        d = (r - b.repeat(2, 0).repeat(2, 1)) ** 2
        out.append(np.sqrt((d * k).sum() / k.sum()))
        r, k = b, kb
    return np.array(out)


def bend(z, d, lag):
    y, x = np.indices(z.shape, dtype=float)
    at = lambda q: map_coordinates(z, [y + q * d[1], x + q * d[0]], order=1, mode="nearest")
    c = (at(lag) + at(-lag) - 2 * z) / lag ** 2
    c[:lag], c[-lag:], c[:, :lag], c[:, -lag:] = 0, 0, 0, 0
    return c


def numbers(z, c, k):
    """k: where to look. Slopes, octaves, along over across, tails."""
    r = z - c
    gy, gx = np.gradient(c)
    s = np.hypot(gx, gy) + 1e-9
    d = np.array([-gx / s, -gy / s])
    q = np.array([-d[1], d[0]])
    inner = k.copy()
    inner[:8], inner[-8:], inner[:, :8], inner[:, -8:] = False, False, False, False
    rms = lambda a: np.sqrt(np.mean(a[inner] ** 2)) + 1e-12
    ratio = [rms(bend(z, d, l)) / rms(bend(z, q, l)) for l in (2, 4, 8)]
    b = bend(r, q, 4)
    tails = np.abs(np.quantile(b[inner], [.01, .99])) / rms(b) if r.std() > 1e-6 else np.full(2, np.nan)
    return [slopes(z, k), octaves(r, k), np.array(ratio), tails]


def errors(a, b):
    lg = lambda x, y: np.abs(np.log2(np.maximum(x, 1e-9) / np.maximum(y, 1e-9))).clip(0, 3).mean()
    return np.array([np.abs(a[0] - b[0]).mean(), lg(a[1], b[1]), lg(a[2], b[2]), np.abs(a[3] - b[3]).mean()])


def score(e):
    return float(np.nanmean((e / MARGIN).clip(0, 4)))


def bands(rng, n):
    f = np.fft.fft2(rng.standard_normal((n, n)))
    k = np.hypot(*np.meshgrid(np.fft.fftfreq(n), np.fft.fftfreq(n)))
    out = []
    for o in range(4):
        b = np.fft.ifft2(f * ((k <= 1 / (2 << o)) & (k > 1 / (4 << o)))).real
        out.append(b / b.std())
    return out


def noise(amp, rng):
    """Isotropic Gaussian field whose block octaves are amp."""
    b = bands(rng, 128)
    allk = np.ones((128, 128), bool)
    p = np.array([octaves(x, allk) ** 2 for x in b]).T
    v = nnls(p / amp[:, None] ** 2, np.ones(4))[0]
    return sum(x * np.sqrt(s) for x, s in zip(b, v))


def hump():
    t = (np.arange(128) % 32 + .5) / 32
    k = 30 * t * t * (1 - t) ** 2
    return np.outer(k, k)


HUMP = hump()


def off_mean(h, form):
    m = block(h, 32)
    if form == "benches":  # true addresses: its cells are not these, and it takes its own means out
        return h, float(np.sqrt((m ** 2).mean()))
    return h - m.repeat(32, 0).repeat(32, 1) * HUMP, float(np.sqrt((m ** 2).mean()))


COMMITS = dict(l.split() for l in open(R / "src/commits.txt"))


def commit(form):
    return COMMITS[form]


def pool():
    """Places for every form in one seeded random order: whole in one 1 km square, no holes, no town."""
    meta = json.load(open(R / "meta.json"))
    names = list(meta)
    area = np.array([meta[n][2] ** 2 for n in names], float)
    rng = np.random.default_rng(20261225)
    hole = {n: np.load(R / f"{n}.hole.npy") for n in names}
    elev = {n: np.fromfile(R / f"{n}.h16", "<f4").reshape(meta[n][2], -1) for n in names}
    lines = []
    for g in rng.choice(len(names), 60000, p=area / area.sum()):
        name = names[g]
        w, s, n = meta[name]
        x, y = (6 + 2 * int(rng.integers(0, (n - 20) // 2)) for _ in range(2))
        if hole[name][y - 6:y + 14, x - 6:x + 14].any() or (name == "mosaic" and elev[name][y:y + 8, x:x + 8].mean() < 1650):
            continue
        e, no = w + x * 16, s + y * 16
        sq = (e // 1000, no // 1000)
        if sq == ((e + 127) // 1000, (no + 127) // 1000):
            lines.append(f"{'test' if sum(sq) % 3 == 0 else 'fit'} {name}.cells {n} {w - 440000} {s - 4500000} {e - 440000} {no - 4500000} {sq[0]}_{sq[1]}")
    (R / "pool.txt").write_text("\n".join(lines) + "\n")
    print(len(lines), "places", len({l.split()[-1] for l in lines if l[0] == "t"}), "test squares")


def drawn(form):
    subprocess.run([R / "check", "run", "pool.txt", form], check=True, cwd=R)
    a = np.fromfile(R / f"{form}.bin", "<f4")
    fit, test, info, o = [], [], {}, 0
    for l in (R / f"{form}.list").read_text().splitlines():
        q = l.split()
        if q[0] in ("fit", "test"):
            k = 2 if q[0] == "test" else 1
            win = (q[1][:-6], int(float(q[2])) + 440000, int(float(q[3])) + 4500000)
            (test if k == 2 else fit).append((win, *a[o:o + k * 16384].reshape(k, 128, 128)))
            o += k * 16384
        else:
            info[" ".join(q[:-1])[:12] if q[0] == "us" else q[0] + q[1]] = q[1:]
    return fit, test, info


def ground(win, meta):
    name, e, n = win
    w, s, _ = meta[name]
    h = np.load(R / f"{name}.npy", mmap_mode="r")
    y, x = n - s, e - w
    z = np.array(h[y - 96:y + 224, x - 96:x + 224], dtype=np.float64)
    return z[96:224, 96:224], smooth_surface(block(z, 32))[96:224, 96:224]


def shade(z):
    gy, gx = np.gradient(z)
    v = (0.5 * gx - 0.5 * gy + 0.7071) / np.sqrt(1 + gx ** 2 + gy ** 2)  # light from the north-west, 45 degrees
    return (v.clip(0, 1) * 255).astype(np.uint8)[::-1]


def control(form):
    """Is the judge fair? Real lidar relief from the fit windows, turned to the nearest quarter to run with the fall, in the generator's place."""
    meta = json.load(open(R / "meta.json"))
    fit, test, _ = drawn(form)
    away = lambda c: np.arctan2(-(c[-1] - c[0]).mean(), -(c[:, -1] - c[:, 0]).mean())
    src = [(z - c, away(c), k > .5) for z, c, k in ((*ground(w, meta), k) for w, k in fit)]
    amp = np.median([octaves(r, k) for r, _, k in src], 0)
    sc, last, whole = [], dict(lidar=[], real=[]), []
    for i, (w, wt, _) in enumerate(test):
        z, c = ground(w, meta)
        k = wt > .5
        lid = numbers(z, c, k)
        e = lambda r: score(errors(numbers(c + r, c, k), lid))
        turned = [np.rot90(r, -int(np.round((away(c) - a) / (np.pi / 2)))) for r, a, _ in src]
        sc.append((np.median([e(r) for r in turned]), np.median([e(noise(amp, np.random.default_rng([s, i]))) for s in range(1, 9)])))
        last["lidar"].append(lid[2])
        whole.append((lid, *[numbers(c + r, c, k) for r in turned]))
        last["real"].append(np.median([numbers(c + r, c, k)[2] for r in turned], 0))
    sc = np.array(sc)
    print("control", form, "real/noise", np.median(sc, 0).round(2).tolist(), "won", int((sc[:, 0] < sc[:, 1]).sum()), "of", len(sc),
          "along/across lidar", np.median(last["lidar"], 0).round(2).tolist(), "real moved here", np.median(last["real"], 0).round(2).tolist())
    med = lambda v: [np.median([q[j] for q in v], 0) for j in range(4)]
    each = np.array([errors(med([q[s + 1] for q in whole]), med([q[0] for q in whole])) for s in range(len(src))])
    print("   one real window everywhere: errors", np.median(each, 0).round(2).tolist(), "inside all margins", int((each <= MARGIN).all(1).sum()), "of", len(each), flush=True)


def judge(form):
    meta = json.load(open(R / "meta.json"))
    fit, test, info = drawn(form)
    if len(test) < 3 or not fit:
        print(form, "only", len(test), "test windows and", len(fit), "fit windows", info, flush=True)
        return
    amp = []
    for w, k in fit:
        z, c = ground(w, meta)
        amp.append(octaves(z - c, k > .5))
    amp = np.median(amp, 0)
    rows, vals, pics = [], dict(lidar=[], coarse=[], noise=[], gen=[]), []
    for i, (w, wt, raw) in enumerate(test):
        z, c = ground(w, meta)
        k = wt > .5
        lid = numbers(z, c, k)
        coa = numbers(c, c, k)
        gs, ns, mean = [], [], 0
        for s in SEEDS:
            r, m = off_mean(raw.astype(np.float64), form)
            mean += m / len(SEEDS)
            gs.append(numbers(c + r, c, k))
            nz = c + noise(amp, np.random.default_rng([s, i]))
            ns.append(numbers(nz, c, k))
            if s == 1:
                pics.append(np.hstack([shade(z), shade(c), shade(nz), shade(c + r)]))
        avg = lambda v: [np.mean([q[j] for q in v], 0) for j in range(4)]
        es = [errors(coa, lid), np.mean([errors(q, lid) for q in ns], 0), np.mean([errors(q, lid) for q in gs], 0)]
        rows.append(dict(win=w, scores=[round(score(e), 3) for e in es], mean=round(mean, 3), share=round(float(k.mean()), 2)))
        for n, v in zip(vals, (lid, coa, avg(ns), avg(gs))):
            vals[n].append(v)
    med = {n: [np.median([q[j] for q in v], 0) for j in range(4)] for n, v in vals.items()}
    e = {n: errors(med[n], med["lidar"]) for n in ("coarse", "noise", "gen")}
    sc = np.array([r["scores"] for r in rows])
    wins = int((sc[:, 2] < sc[:, 1]).sum())
    beats = bool(np.median(sc[:, 2]) < np.median(sc[:, 1]) and wins >= .75 * len(rows))
    ok = [bool(v) for v in e["gen"] <= MARGIN]
    out = dict(form=form, commit=commit(form), windows=len(rows), drawn=info,
               errors={n: [None if np.isnan(x) else round(float(x), 2) for x in v] for n, v in e.items()},
               score=[round(float(v), 2) for v in np.median(sc, 0)], beats_noise=f"{wins}/{len(rows)}", beats=beats, within=ok, ok=beats and all(ok),
               medians={n: [np.round(x, 3).tolist() for x in v] for n, v in med.items()}, rows=rows)
    with open(R / "out.jsonl", "a") as f:
        f.write(json.dumps(out) + "\n")
    os.makedirs(R / "pics", exist_ok=True)
    img = np.vstack(pics[:6])
    tifffile.imwrite(R / "pics" / f"{form}.tif", img)
    print(json.dumps({k: v for k, v in out.items() if k not in ("rows", "medians")}), flush=True)
    for n in med:
        print(f"  {n:7}", *[np.round(x, 3).tolist() for x in med[n]])
    for r in rows:
        print("  ", *r.values())


if __name__ == "__main__":
    dict(prep=prep, fields=fields, pool=pool, control=lambda: [control(f) for f in sys.argv[2:]], judge=lambda: [judge(f) for f in sys.argv[2:]])[sys.argv[1]]()
