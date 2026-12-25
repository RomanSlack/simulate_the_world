#!/usr/bin/env python3
"""Mean colour, cover and shade of talus in every form it is drawn in (agree-talus).

Runs the real shaders (talus.slang, rockface.slang, scree.slang) on the CPU over the pixels that
`agree_dump` (src/talus_agree.rs) wrote from the real settled blocks. On the pod:
  STW_AGREE_OUT=/root/agree cargo test --release -p stw-terrain-micro agree_dump -- --ignored
  python3 layers/terrain-micro/tools/agree/stones.py /root/agree
"""
import ctypes, os, re, subprocess, sys
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
L = os.path.join(HERE, "../../..")
OUT = sys.argv[1]
SLANG = os.environ.get("SLANGC", os.environ.get("STW_DATA", "/data/stw") + "/tools/slang/2026.23.1/bin/slangc")
Y = np.array([.2126, .7152, .0722])
G = np.array([0, -.5, np.sqrt(.75)])  # the 30 deg slope of agree_dump, falling south
PX = 0.000675                         # pixel angle (rad): 45 deg over 1080 lines
SUNS = [(e, az) for e in (20, 45, 65) for az in (150, 330)]
SKY = {20: .15, 45: .11, 65: .10}     # clear sky on flat ground over the beam's normal irradiance
SKY_RGB = np.array([.62, .95, 1.55])  # and its colour over the beam's: assumed, not from the engine
END = {2: (.2358, .2075, .1519), 3: (.1503, .1323, .0818), 5: (.1998, .1832, .1233)}  # rock/v21q index.json


def lib(name, entry):
    cpp, so = f"{OUT}/{name}.cpp", f"{OUT}/{name}.so"
    inc = [x for d in ("materials/shaders/include", "procgen-core/shaders", "geology/shaders", "terrain-micro/shaders") for x in ("-I", f"{L}/{d}")]
    subprocess.run([SLANG, f"{HERE}/{name}.slang", "-entry", entry, "-stage", "compute", "-target", "cpp", *inc, "-o", cpp], check=True, capture_output=True)
    subprocess.run(["g++", "-O2", "-shared", "-fPIC", "-w", "-I", os.path.dirname(SLANG) + "/../include", cpp, "-o", so], check=True)
    return getattr(ctypes.CDLL(so), entry)


def run(fn, before, after, ins, words):
    """before, after: numpy arrays bound ahead of `ins` (a pointer) or None for an unused slot."""
    n = -(-len(ins) // 64) * 64
    a = np.zeros((n, ins.shape[1]), np.uint32)
    a[:len(ins)] = ins
    o = np.zeros((n, words), np.float32)
    slots = []
    for b in before:
        slots += [b.ctypes.data] if b.dtype == np.float32 else [b.ctypes.data, len(b)]  # constant or structured buffer
    slots += [0] * after + [a.ctypes.data, n, o.ctypes.data, n]
    g = (ctypes.c_uint64 * len(slots))(*slots)
    v = (ctypes.c_uint32 * 6)(0, 0, 0, n // 64, 1, 1)
    fn(v, None, g)
    return o[:len(ins)]


face_fn, scree_fn = lib("face", "face_main"), lib("scree_cpu", "scree_main")
rng = np.random.default_rng(7)
seeds = rng.integers(0, 2**32, (48, 4), dtype=np.uint32)
f32 = lambda x: np.asarray(x, np.float32).view(np.uint32)


def sun_dir(e, az):
    e, az = np.radians(e), np.radians(az)
    return np.array([np.sin(az) * np.cos(e), np.cos(az) * np.cos(e), np.sin(e)])


def place(n):
    """Lattice points spread over some km of mountain, in 2^-8 m units."""
    return (rng.uniform(-1500, 1500, (n, 3)) * 256 + np.array([-1.8e6, -4.5e6, 4.13e6]) * 256).astype(np.int64).astype(np.int32)


def faces(n, tint, edge, fp, lith, stone, sun, eye, q=None):
    """rock_face and fs_talus: reflectance over the end member, normal, own sun share, talus grey, past."""
    m = len(n)
    c = lambda v: np.broadcast_to(np.asarray(v, float), (m, 3))
    col = lambda v: np.broadcast_to(np.asarray(v, float), (m,))[:, None]
    ins = np.hstack([(place(m) if q is None else q).view(np.uint32), np.zeros((m, 1), np.uint32), f32(np.hstack([n, col(fp)])), f32(np.hstack([c(eye), col(edge)])),
                     f32(np.hstack([c(sun), col(0)])), f32(tint), f32(np.hstack([col(lith), col(float(stone)), col(0), col(0)]))])
    frame = np.zeros(28, np.float32)
    frame[16:] = [0, 0, 1, 0, 1, 1, 1, 1, 0, 0, 1, PX]
    o = run(face_fn, [seeds, frame], 6, ins, 12)
    grey = o[:, 8:11] / (0.6 + 0.4 * n[:, 2:3])
    return o[:, :3], o[:, 4:7], o[:, 3], grey, o[:, 11]


def scree(cover, fp, sun, sky, n=40000):
    q = place(n)
    ins = np.hstack([q.view(np.uint32), np.full((n, 1), int(cover * 1000), np.uint32), f32(np.hstack([np.tile(G, (n, 1)), np.full((n, 1), fp)]))])
    frame = np.zeros(44, np.float32)
    frame[16:20] = [*sun, 1]
    frame[20:24] = [1, 1, 1, sky]
    frame[24:28] = [0, 0, 1, PX]
    o = run(scree_fn, [frame], 3, ins, 8)
    return o[:, :3], o[:, 3], o[:, 4:7], o[:, 7]


def light(n, vis, sun, sky):
    return np.maximum(n @ sun, 0)[:, None] * vis[:, None] + sky * SKY_RGB * (0.6 + 0.4 * n[:, 2:3])


def seen(t):
    """linear rgb -> luminance, r/g, b/g"""
    return t @ Y, t[0] / t[1], t[2] / t[1]


def palettes():
    """The end colours of rf_palette per lithology, read from rockface.slang."""
    src = src0 = open(f"{L}/geology/shaders/rockface.slang").read()
    src = src[src.index("RfPalette rf_palette("):src.index("p.mean = ")]
    parts = re.split(r"lith == (\d)u", src)
    names = ("pale", "body", "iron", "varnish", "crust")
    get = lambda t: {n: np.array([float(x) for x in v.split(",")]) for n, v in re.findall(r"p\.(\w+) = float3\(([^)]*)\)", t)}
    base = get(parts[0])
    out = {2: base} | {int(k): base | get(t) for k, t in zip(parts[1::2], parts[2::2])}
    w = [float(x) for x in re.search(r"float3 rf_stone_mean.*?return ([\d.]+) \* \(([\d.]+) \* p.pale \+ ([\d.]+) \* p.body \+ ([\d.]+) \* p.iron \+ ([\d.]+) \* p.varnish \+ ([\d.]+)", src0, re.S).groups()]
    return {k: np.stack([v[n] for n in names]) for k, v in out.items()}, w[0] * np.array(w[1:])


def fit(tint, d, s):
    """Shares of the palette's colours in a loose block's mean, for rf_stone_mean."""
    pal, now = palettes()
    a, b = [], []
    for fp in (.01, .1, 1):
        for lith in (2, 3, 4, 5):
            r = faces(d, tint, 0, fp, lith, 1, s, d)[0].mean(0)
            print(f"  fit: lith {lith} fp {fp:4}: refl {r.round(3)}")
            a.append(pal[lith].T); b.append(r * (now @ pal[lith]))
    a, b = np.concatenate(a), np.concatenate(b)
    a, b = a / b[:, None], np.ones(len(b))
    use = list(range(5))
    while True:  # least squares with shares of 0 or more
        w = np.linalg.lstsq(a[:, use], b, rcond=None)[0]
        if (w >= 0).all():
            break
        use.pop(int(np.argmin(w)))
    full = np.zeros(5); full[use] = w
    print("  shares of pale, body, iron, varnish, crust:", full.round(4), "sum", full.sum().round(4), "| left over, largest", np.abs(a @ full - 1).max().round(3))


if __name__ == "__main__":
    print("1. Reflectance over the end member (should be 1) of loose blocks and of the cliff, by footprint")
    m = 60000
    d = rng.normal(size=(m, 3)); d /= np.linalg.norm(d, axis=1)[:, None]
    d[:, 2] = np.abs(d[:, 2])
    tint = np.stack([rng.uniform(size=m), rng.uniform(size=m), np.zeros(m), rng.uniform(.25, 1, m)], 1)
    s = sun_dir(45, 150)
    fit(tint, d, s)
    wall = np.tile([0, -np.sin(np.radians(60)), np.cos(np.radians(60))], (m, 1))
    for lith in (2, 3, 5):
        for fp in (.003, .01, .03, .1, .3, 1, 3):
            r, nr, sh, grey, past = faces(d, tint, 0, fp, lith, 1, s, d)
            w, nw, shw, _, _ = faces(wall, tint, 0, fp, lith, 0, s, [0, -1, 0])
            e = np.array(END[lith])
            a, b = (r * e).mean(0), (w * e).mean(0)
            print(f"  lith {lith} fp {fp:5}: stone refl {r.mean(0).round(3)} sun {sh.mean():.2f} colour {a.round(3)} | cliff refl {w.mean(0).round(3)} sun {shw.mean():.2f} | "
                  f"stone/cliff Y {a@Y/(b@Y):.3f} r/g {a[0]/a[1]/(b[0]/b[1]):.3f} | talus.slang grey {grey.mean(0).round(3)} grey/cliff Y {grey.mean(0)@Y/(b@Y):.2f}")
    if not os.path.exists(f"{OUT}/c0_k0.f32"):
        sys.exit()
    print("\n2. Patch of real blocks, smallest class drawn k: cover, light per unit albedo over the bare slope's")
    rows = {}
    for c, (small, big) in enumerate([(.9, 0), (.5, .3), (.2, .7)]):
        for k in range(9):
            a = np.fromfile(f"{OUT}/c{c}_k{k}.f32", np.float32).reshape(-1, 16)
            for vi, vn in enumerate(("above", "across")):
                p = a[a[:, 0] == vi]
                st = p[:, 1] >= 0
                n = p[:, 2:5].astype(float)
                txt = []
                for qi, (el, az) in enumerate(SUNS):
                    sun = sun_dir(el, az)
                    e = light(n, p[:, 9 + qi], sun, SKY[el])
                    g = light(G[None], np.ones(1), sun, SKY[el])[0]
                    rel = (e @ Y) / (g @ Y)
                    rows[c, k, vi, qi] = (st.mean(), rel.mean(), rel[st].mean() if st.any() else 0, rel[~st].mean() if (~st).any() else 0, (rel < .3).mean())
                    txt.append(f"{rel.mean():.2f}/{(rel < .3).mean():.2f}")
                print(f"  small {small} big {big} k>={k} {vn:6}: cover {st.mean():.3f} | light/dark share, sun 20f 20b 45f 45b 65f 65b: " + " ".join(txt))
    np.save(f"{OUT}/rows.npy", rows, allow_pickle=True)
    print("\n3. Scree: gain over the bare slope by cover and footprint")
    for cov in (.1, .3, .6, .9):
        for fp in (.03, .1, .3, 1, 3):
            t = []
            for el, az in SUNS:
                sun = sun_dir(el, az)
                n, tilt, gain, tone = scree(cov, fp, sun, SKY[el])
                e = light(n.astype(float) / np.linalg.norm(n, axis=1)[:, None], np.ones(len(n)), sun, SKY[el]) * tone[:, None]
                g = light(G[None], np.ones(1), sun, SKY[el])[0]
                rel = (e @ Y) / (g @ Y)
                t.append(f"{rel.mean():.2f}/{(rel < .3).mean():.2f}")
            print(f"  cover {cov} fp {fp:4}: stones on {np.mean(tilt > 0):.2f} tone {tone.mean():.3f} | " + " ".join(t))
