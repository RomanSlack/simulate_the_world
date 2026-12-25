#!/usr/bin/env python3
"""Compare the two sides of each hand-over between representations, on the CPU, for any git ref.

    tools/handover-audit.py [--only=grass,sage] [REF ...]      (default: the working tree, printed as "work")

Constants are read out of the sources at that ref; the formulas around them are twins written
here, so a lane that changes a formula (not only a number) needs its twin updated. A constant
that is not found prints as None. Findings and method: docs/research/handover-audit.md.
"""
import math, re, subprocess, sys
from pathlib import Path
import numpy as np
import cairo

ROOT = Path(__file__).resolve().parents[1]


def src(ref, path):
    if ref == "work":
        p = ROOT / path
        return p.read_text() if p.exists() else ""
    r = subprocess.run(["git", "-C", str(ROOT), "show", f"{ref}:engine/{path}"], capture_output=True, text=True)
    return r.stdout if r.returncode == 0 else ""


def nums(text, pattern, n=None):
    m = re.search(pattern, text, re.S)
    if not m:
        return None
    v = [float(x.replace("_", "")) for x in re.findall(r"-?\d[\d_]*\.?\d*(?:e-?\d+)?|-?\.\d+", m.group(1))]
    return v[0] if n == 1 else v


def sstep(a, b, x):
    t = np.clip((np.asarray(x, float) - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


# ---------------------------------------------------------------- grass: blades against canopy
def species(text):
    out = {}
    named = {k: nums(text, rf"const {k}: \[f32; 3\] = \[(.*?)\]") for k in ("GREEN", "GLAUCOUS", "STRAW")}
    col = lambda s, k: named.get(re.search(rf"\b{k}: (\w+)", s).group(1)) if re.search(rf"\b{k}: [A-Z]", s) else nums(s, rf"\b{k}: \[(.*?)\]")
    for line in re.findall(r"Species \{ code: (.*?) \},?\n", text):
        f = lambda k: float(re.search(rf"\b{k}: (-?[\d.]+)", line).group(1))
        out[re.match(r'"(\w+)"', line).group(1)] = dict(
            green=col(line, "green"), cured=col(line, "cured"), head=col(line, "head"), cs=f("cured_share"),
            leaf=f("leaf_m"), culm=f("culm_m"), w=f("width_m"), base=f("base_r_m"), lean=nums(line, r"lean: \[(.*?)\]"),
            droop=f("droop"), crown=f("crown_r_m"), nl=int(f("leaves")), nc=int(f("culms")), round="involute: true" in line)
    return out


def profiles(text):
    out = []
    for name, slots, dens in re.findall(r'Profile \{ name: "(.*?)", slots: \[(.*?)\], density: ([\d.]+)', text):
        out.append((name, [(c, float(s)) for c, s in re.findall(r'\("(\w+)", ([\d.]+)\)', slots)], float(dens)))
    return out


def blade_patch(sp, prof, elev_deg, lane, rng, size=3.0, px=0.0012):
    """Cover, mean pigment and mean tuft sun access of explicit blades, seen at `elev_deg`."""
    _, slots, dens = prof
    n = rng.poisson(dens * size * size)
    share = np.array([s for _, s in slots]) / sum(s for _, s in slots)
    cot = 1 / math.tan(math.radians(elev_deg)) if elev_deg < 89 else 0.0
    v = np.array([-math.cos(math.radians(elev_deg)), 0, math.sin(math.radians(elev_deg))])  # toward the eye
    quads = []
    for k in rng.choice(len(slots), n, p=share):
        S = sp[slots[k][0]]
        hs = 0.75 + 0.5 * rng.random()
        root = np.append(rng.random(2) * size, 0.0)
        cr = rng.random(5)
        age, tone, flowered = cr[0], cr[1], cr[2]
        slump = 2 * math.pi * cr[3]
        for i in range(S["nl"] + S["nc"]):
            culm = i >= S["nl"]
            r = rng.random(13)
            ang = 2 * math.pi * r[1]
            rad = S["base"] * math.sqrt(r[2]) * hs
            base = root + [math.cos(ang) * rad, math.sin(ang) * rad, 0]
            phi = ang + (r[3] - 0.5) * 1.2
            d = np.array([math.cos(phi), math.sin(phi), 0.0])
            keep = 1.0
            if lane:
                d += np.array([math.cos(slump), math.sin(slump), 0]) * (0.25 + 0.5 * age)
                d /= np.linalg.norm(d)
            if culm:
                ln = S["culm"] * hs * ((0.62 + 0.55 * r[4]) if lane else (0.8 + 0.4 * r[4]))
                w = max(S["w"] * 0.45, 0.0012) * ((0.8 + 0.4 * r[6]) if lane else 1)
                lean = (0.03 + 0.34 * r[5] ** 2) if lane else (0.12 + 0.2 * r[5])
                col = np.array(S["head"]) * ((0.75 + 0.5 * r[6]) if lane else (0.85 + 0.3 * r[6]))
                if lane:
                    keep = float(sstep(0, 0.12, 0.30 + 1.1 * flowered - r[12]))
            else:
                ln = S["leaf"] * hs * ((0.38 + 0.84 * r[4]) if lane else (0.5 + 0.7 * r[4]))
                w = S["w"] * ((0.6 + 0.7 * r[6]) if lane else (0.75 + 0.5 * r[6]))
                lean = S["lean"][0] + (S["lean"][1] - S["lean"][0]) * r[5]
                cs = S["cs"] + (0.85 * (float(sstep(0.15, 0.85, tone)) - 0.5) if lane else 0)
                cured = r[7] < min(max(cs, 0), 1)
                col = np.array(S["cured"] if cured else S["green"])
                if lane and r[9] < 0.06 + 0.42 * age * age:
                    col = np.array([0.195, 0.155, 0.112]) * (1 + r[11] * np.array([0.22, 0.12, -0.08]))
                    lean = 0.70 + 0.75 * math.sqrt(r[5])
                    cured = True
                col = col * ((0.72 + 0.56 * r[8]) if lane else (0.8 + 0.4 * r[8]))
                cure = 0 if cured else ((0.15 + 0.75 * r[8]) if lane else (0.25 + 0.5 * r[8]))
            w *= min(1.0, hs) * keep
            if w <= 1e-6:
                continue
            up = np.array([0, 0, 1.0])
            l1 = min(lean * (1 + S["droop"]) + 0.1, 2.2)
            p1 = base + (up * math.cos(lean) + d * math.sin(lean)) * ln / 2
            p2 = p1 + (up * math.cos(l1) + d * math.sin(l1)) * ln / 2
            side0 = np.cross(up, d)
            t = np.linspace(0, 1, 7)
            P = np.outer((1 - t) ** 2, base) + np.outer(2 * t * (1 - t), p1) + np.outer(t * t, p2)
            T = np.outer(2 * (1 - t), p1 - base) + np.outer(2 * t, p2 - p1)
            T /= np.linalg.norm(T, axis=1)[:, None]
            tw = (r[8] - 0.5) * 1.5 * t
            sd = side0 * np.cos(tw)[:, None] + np.cross(T, side0) * np.sin(tw)[:, None]
            across = np.cross(T, v)
            across /= np.maximum(np.linalg.norm(across, axis=1), 1e-6)[:, None]
            wid = w * (np.where(t > 0.82, 3.2 * (1 - 0.7 * sstep(0.92, 1, t)), 1) if culm else np.maximum(1 - t ** 3, 0.08))
            if not (culm or S["round"]):
                wid = wid * np.abs((sd * across).sum(1))
            for s in range(6):
                q = [P[s] - across[s] * wid[s] / 2, P[s] + across[s] * wid[s] / 2,
                     P[s + 1] + across[s + 1] * wid[s + 1] / 2, P[s + 1] - across[s + 1] * wid[s + 1] / 2]
                q = [(a[0] + a[2] * cot, a[1]) for a in q]
                mid = (P[s] + P[s + 1]) / 2
                tm = (s + 0.5) / 6
                c = col
                if not culm and cure > 0:
                    k2 = float(sstep(1 - cure * 0.6, 1, tm))
                    c = c * (1 - k2) + np.array(S["cured"]) * k2
                if culm and tm > 0.82:
                    c = np.array(S["head"]) * [1.34, 1.32, 1.48]
                hf = min(max(mid[2] / max(S["leaf"] * hs, 0.05), 0), 1)
                quads.append((mid[2], q, c, 0.23 + 0.77 * float(sstep(0, 0.72, hf))))
    quads.sort(key=lambda q: q[0])  # of two points on one view ray the higher is nearer the eye
    N = int(size / px)
    img = cairo.ImageSurface(cairo.FORMAT_ARGB32, N, N)
    vis = cairo.ImageSurface(cairo.FORMAT_ARGB32, N, N)
    for surf, pick in ((img, lambda q: q[2]), (vis, lambda q: np.repeat(q[3], 3))):
        cr2 = cairo.Context(surf)
        for q in quads:
            xs = [a[0] for a in q[1]]
            cr2.set_source_rgba(*np.clip(pick(q)[::-1], 0, 1), 1)
            for k in range(math.floor(min(xs) / size), math.floor(max(xs) / size) + 1):
                cr2.move_to((q[1][0][0] - k * size) / px, q[1][0][1] / px)
                for a in q[1][1:]:
                    cr2.line_to((a[0] - k * size) / px, a[1] / px)
                cr2.close_path()
                cr2.fill()
    a = np.frombuffer(img.get_data(), np.uint8).reshape(N, N, 4).astype(float)
    b = np.frombuffer(vis.get_data(), np.uint8).reshape(N, N, 4).astype(float)
    cov = a[..., 3].mean() / 255
    return cov, a[..., :3].sum((0, 1)) / max(a[..., 3].sum(), 1), b[..., 0].sum() / max(b[..., 3].sum(), 1)


def canopy(sp, prof, elev_deg, r_rule, lane, cal):
    _, slots, dens = prof
    tot = sum(s for _, s in slots)
    r1 = r2 = h = 0.0
    refl = np.zeros(3)
    W = 0.0
    for c, s in slots:
        S, k = sp[c], s / tot
        a = S["crown"] ** 2
        r1 += k * S["crown"]
        r2 += k * a
        h += k * a * S["leaf"] * 0.8
        nl, nc = S["nl"] * S["leaf"] * S["w"], S["nc"] * S["culm"] * S["w"] * 0.45 * 1.4
        leaf = np.array(S["green"]) * (1 - S["cs"]) + np.array(S["cured"]) * S["cs"]
        if lane:
            leaf = leaf * 0.8 + np.array([0.195, 0.155, 0.112]) * 0.2
        refl += k * a * (leaf * nl + np.array(S["head"]) * nc) / (nl + nc)
        W += k * a
    r = math.sqrt(r2) if r_rule == "rms" else r1
    tan = 1 / math.tan(math.radians(elev_deg)) if elev_deg < 89 else 0
    A = (math.pi * r * r + 2 * r * h / W * tan) * 0.5
    hv = 0.45 + 0.30 * min(tan / 4, 1)
    return 1 - math.exp(-dens * A), refl / W * cal, 0.23 + 0.77 * float(sstep(0, 0.72, hv))


def grass(ref):
    t = src(ref, "layers/grass/src/species.rs")
    g = src(ref, "layers/grass/shaders/grass.slang")
    sp, pr = species(t), profiles(t)
    lane = "tussock_cure" in g
    cal = np.array(nums(g, r"CANOPY_CAL = float3\((.*?)\)"))
    rule = "rms" if "crown_r_m * s.crown_r_m).sqrt" in t or "r2.sqrt()" in t else "mean"
    print(f"\n## Grass blades to canopy (22 to 54 m), radius rule: {rule}")
    print("profile | view elev | cover blades / canopy | pigment ratio canopy/blades r g b | sun access blades / canopy")
    rng = np.random.default_rng(1)
    for p in pr:
        fit = []
        for e in (10, 30, 90):
            b = [blade_patch(sp, p, e, lane, rng) for _ in range(2)]
            cov = np.mean([x[0] for x in b]); col = np.mean([x[1] for x in b], 0); vis = np.mean([x[2] for x in b])
            c = canopy(sp, p, e, rule, lane, cal)
            q = c[1] / col
            fit.append(math.log(1 - cov) / math.log(max(1 - c[0], 1e-9)) * 0.5)
            print(f"{p[0][:24]:24} | {e:2} | {cov:.2f} / {c[0]:.2f} | {q[0]:.2f} {q[1]:.2f} {q[2]:.2f} | {vis:.2f} / {c[2]:.2f}")
        print(f"{'':24} | fill that gives the blades' cover at 10, 30, 90 deg: " + " ".join(f"{x:.2f}" for x in fit) + " (now 0.50)")


# ---------------------------------------------------------------- steppe shrubs in the grass layer
def patches(rng, n):
    """patch8's distribution: bilinear value noise of byte corners, four octaves."""
    out = np.zeros(n)
    for w in (2, 2, 2, 1):
        c = rng.integers(0, 256, (4, n)); x, y = rng.random((2, n))
        out += w * ((c[0] * (1 - x) + c[1] * x) * (1 - y) + (c[2] * (1 - x) + c[3] * x) * y)
    return out / 7


def sage(ref):
    g = src(ref, "layers/grass/shaders/grass.slang")
    t = src(ref, "layers/grass/src/species.rs")
    rng = np.random.default_rng(2)
    ps = patches(rng, 400_000)
    r0, r1 = nums(src(ref, "layers/grass/src/lib.rs"), r"r0: ([\d.]+)", 1), nums(src(ref, "layers/grass/src/lib.rs"), r"r1: ([\d.]+)", 1)
    k = nums(g, r"chance = \(ps \* ps \* \(prof == 0u \? (\d+)u", 1)
    hs = nums(g, r"if \(sage\) hs = (.*?);")
    spread = nums(g, r"stem = \(up \* \(\.34.*?axis \* \((\.\d+)", 1)
    cover = nums(g, r"SHRUB_COVER\[5\] = \{(.*?)\}")
    f = nums(g, r"float near = (\.?\d*\.?\d+) \* \(sh\.x", 1)
    dens = profiles(t)[0][2]
    cell = 0.0226  # level-26 cell (m2) at 40.7 N
    alive = np.minimum(dens * cell / 4 * (13 + ps * 486 / 255) / 256, 1).mean()
    per_m2 = (1 - alive) * (np.floor(ps * ps * k / 1024) / 65536).mean() / cell
    shrub_f = (np.exp(6 * (ps / 255 - 0.5)) * 0.83).mean()
    print("\n## Steppe shrubs in the grass layer (drained flats)")
    if spread:
        rad = lambda h: spread * h + 0.10 * h
        h = hs[0] + hs[1] * rng.random(100_000)
        env = 1 - math.exp(-per_m2 * (math.pi * rad(h) ** 2).mean())
        print(f"explicit: {per_m2:.3f} plants/m2, crown envelope cover {env:.3f} (inside 15 m)")
    else:
        env = 0.0
        print(f"explicit sagebrush: none (its slot now holds small forbs, {per_m2:.2f}/m2)")
    if f is not None:
        for d in (5, 15, 25, 36, 54, 80, 120, 216):
            c = (f * cover[0] * float(sstep(15, 36, d)) * (1 - float(sstep(r1, 4 * r1, d))) + cover[0] * float(sstep(r1, 4 * r1, d))) * shrub_f
            print(f"  {d:4} m: explicit {env * (1 - float(sstep(15, 36, d))):.3f} + canopy {c:.3f} = {env * (1 - float(sstep(15, 36, d))) + c:.3f}")


# ---------------------------------------------------------------- broadleaf edge against the stand
def broadleaf(ref):
    p = src(ref, "layers/trees-broadleaf/src/pass.rs")
    s = src(ref, "layers/trees-conifer/stand/src/pass.rs")
    R = nums(p, r"pub const RADIUS_M: f64 = ([\d_.]+)", 1)
    own = nums(p, r"OWN_FADE_M: \[f64; 2\] = \[(.*?)\]")
    fade = own[::-1] if "[OWN_FADE_M[1]" in s else nums(s, r"near_drawn_fade: \[([\d_., ]+)\]")
    lvl = nums(p, r"ANCHOR_LEVEL: u8 = (\d+)", 1)
    # level-14 cell edges on the cube sphere at 40.7 N, 111.8 W (equal-angle within 2%)
    edge = 6_371_000 * math.pi / 2 / 2 ** lvl
    rng = np.random.default_rng(3)
    off = (rng.random((200_000, 2)) - 0.5) * edge
    az = rng.random(200_000) * 2 * math.pi
    u = np.stack([np.cos(az), np.sin(az)], 1)
    b = (off * u).sum(1)
    reach = -b + np.sqrt(b * b - (off ** 2).sum(1) + R * R)
    print("\n## Placed broadleaves to the stand")
    print(f"placement radius {R:.0f} m round a cell centre up to {np.linalg.norm(off, axis=1).max():.0f} m off; trees end {reach.min():.0f} to {reach.max():.0f} m from the camera")
    print(f"stand fades in {fade}, own-tree fade {own}")
    for d in (2300, 2500, 2600, 2700, 2800, 2900, 3000, 3100, 3200, 3400):
        tree = (reach > d).astype(float) * (1 if not own else float(sstep(own[0], own[1], d)))
        st = float(sstep(fade[0], fade[1], d))
        tot = 1 - (1 - tree) * (1 - st)
        print(f"  {d} m: trees in {tree.mean():.2f} of directions, stand weight {st:.2f}; no tree {np.mean((1 - tree) * (1 - st)):.2f}, doubled {np.mean(tree * st):.2f}")


# ---------------------------------------------------------------- shadows of trees on the ground
def tree_shadow(ref):
    a = src(ref, "apps/stw/shaders/app.slang")
    m = re.search(r"smoothstep\((\.\d+),\s*(\.\d+),\s*edge\)", a) or re.search(r"smoothstep\((0?\.\d+), (0?\.\d+), .*?edge", a)
    lo, hi = (float(m.group(1)), float(m.group(2))) if m else (0.84, 0.998)
    mapped = re.search(r"float dark = smoothstep\(([\d.]+), ([\d.]+), dist\)", src(ref, "layers/trees-conifer/stand/shaders/stand.slang"))
    print("\n## Tree shadows on the ground")
    print(f"sun map ends {lo * 256:.0f} to {hi * 256:.0f} m; mapped conifer shadows from {mapped.groups() if mapped else 'none'}")
    # ground luminance between crowns of cover c, sphere-ish crowns at height ratio k over radius
    print("open-ground luminance step past the map (sun : sky 5 : 1 at the zenith):")
    for c in (0.1, 0.25, 0.5):
        row = []
        for el in (20, 40, 60):
            mu = math.sin(math.radians(el))
            shade = 1 - (1 - c) ** (1 / mu)
            row.append(f"{el} deg {(5 * mu + 1) / (5 * mu * (1 - shade) + 1):.2f}x")
        print(f"  cover {c}: " + ", ".join(row))


# ---------------------------------------------------------------- rain darkening
def wetness(ref):
    a = src(ref, "apps/stw/shaders/app.slang")
    i = a.find("outc -= substrate * saturation")
    blk = a[a.rfind("if (rp.shower.x", 0, i):i]
    j = a.find("if (rp.snow.z > 0.0)")
    melt = a[j:a.find("if (rp.runoff.w > 0.0", j)]
    marked, plants = "stand_hides(" in blk, "canopy_plants(" in blk
    marked_m, stand_m = "stand_hides(" in melt, "stand_surface" in melt
    tau = lambda e: 1 - math.exp(-(0.36 + 0.24 / math.tan(math.radians(e))))
    grass = lambda e: 1 - tau(e) * plants
    print("\n## Share of the light kept: full rain (saturation 0.91), full thaw")
    rows = [("bare soil", 1, 1), ("grass field at 15 m, view 10 deg", 1 - tau(10), 1 - tau(10)), ("grass field at 60 m, view 10 deg", grass(10), 1 - tau(10) * ("canopy_plants(" in melt)),
            ("grass field at 15 m, view 30 deg", 1 - tau(30), 1 - tau(30)), ("grass field at 60 m, view 30 deg", grass(30), 1 - tau(30) * ("canopy_plants(" in melt)),
            ("placed tree (early return)", 0, 0), ("stand canopy, a = 1", 0, 1 - stand_m), ("shrub canopy", 0, 1 - stand_m),
            ("mapped conifer, a = -4", 1 - marked, 1 - marked_m), ("stand crown on class 1 rock, a = -2", 1 - marked, 1 - marked_m)]
    for n, e, m in rows:
        print(f"  {n:36} {1 - 0.91 * 0.48 * e:.2f} {1 - 0.32 * m:.2f}")


# ---------------------------------------------------------------- snow kept by plants
def snow_load(ref):
    s = src(ref, "layers/trees-conifer/stand/shaders/stand.slang")
    q = re.search(r"smoothstep\(([\d.]+), ([\d.]+), length\(F\.plant_snow\.yz\)\).*?\(1\.0 - \.?0?\.?(\d+) \* scour\) \* \(1\.0 - \.?0?\.?(\d+) \* F", s, re.S)
    print("\n## Snow left on crowns, near trees against the stand (load 1)")
    if not q:
        print("  stand formula changed shape"); return
    a, b, w, m = float(q[1]), float(q[2]), float("0." + q[3]), float("0." + q[4])
    az = np.linspace(0, 2 * math.pi, 361)[:-1]
    for sp, th in ((0, 0), (5, 0), (10, 0), (0, 1), (5, 0.5)):
        wind = float(sstep(1, 10, sp)) * (0.23 + 0.74 * np.clip(0.5 - 0.5 * np.cos(az), 0, 1))
        # sun 30 degrees up, crowns' radials level
        melt = th * (0.43 + 0.57 * np.clip(np.cos(az) * math.cos(math.radians(30)), 0, 1))
        near = ((1 - wind) * (1 - melt)).mean()
        far = (1 - w * float(sstep(a, b, sp))) * (1 - m * th)
        shr = (1 - th) * (1 - 0.48 * float(sstep(2, 10, sp)))
        gr = (1 - th) * (1 - 0.5 * float(sstep(2, 10, sp)))
        print(f"  wind {sp:2} m/s thaw {th}: trees {near:.2f}, stand {far:.2f}, shrubs {shr:.2f}, grass {gr:.2f}")


parts = (sage, broadleaf, tree_shadow, wetness, snow_load, grass)
args = sys.argv[1:]
if args and args[0].startswith("--only="):
    only = args.pop(0)[7:].split(",")
    parts = [f for f in parts if f.__name__ in only]
for ref in args or ["work"]:
    print(f"\n# {ref}")
    for f in parts:
        try:
            f(ref)
        except Exception as e:
            print(f"  {f.__name__}: {type(e).__name__} {e}")
