"""CPU port of four resolve formulas (shaders/app.slang), old against new. Run: python check_resolve_edges.py [old]
With `old` the same checks run on the formulas before the fix, and must fail."""
import sys
import numpy as np

OLD = "old" in sys.argv[1:]
F32 = np.float32
UP, NORTH, EAST = np.eye(3)[2], np.eye(3)[1], np.eye(3)[0]
SUN, SKY = np.array([1.0, .93, .80]), np.array([.20, .25, .33])
bad = []


def check(name, ok, text):
    print("ok  " if ok else "FAIL", name, text)
    if not ok:
        bad.append(name)


def step(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def quad_normal(p, right, down):
    with np.errstate(over="ignore", invalid="ignore"):
        c = np.cross((right - p).astype(F32), (down - p).astype(F32)).astype(F32)
        length = np.sqrt((c * c).sum(dtype=F32), dtype=F32)
        n = (c / length).astype(float) if length > 0 else np.zeros(3)
    return (-n if n @ p > 0 else n), length


def sky_vis(n):
    """sun_vis.slang sky_sector over 16 sectors, open horizon."""
    total = 0.0
    for a in np.arange(16) * np.pi / 8:
        nd, nu = n @ (NORTH * np.cos(a) + EAST * np.sin(a)), n @ UP
        t = max(0.0, np.clip(np.arctan2(-nd, max(nu, 1e-4)), -np.pi / 2, np.pi / 2))
        total += max(nd * (np.pi / 4 - t / 2 - np.sin(t) * np.cos(t) / 2) + nu * np.cos(t) ** 2 / 2, 0)
    return min(total / 8, 1)


# 1. The last ground pixel under the sky, 5 km away, slope of 35 degrees facing the eye.
tilt = np.radians(35)
ns = np.array([0, -np.sin(tilt), np.cos(tilt)])
l = np.array([0, -np.cos(np.radians(25)), np.sin(np.radians(25))])
p, down_slope = np.array([0, 5000., 300.]), np.array([0, -np.cos(tilt), -np.sin(tilt)])
sky = (p / np.linalg.norm(p) + [0, 0, 5.4e-4]) * 8e28  # depth 0 read as 1e-30
for place, other in (("inside", p + 5 * down_slope), ("skyline", sky)):
    n, length = quad_normal(p, p + 2.7 * EAST, other)
    split = not OLD and not length < 1e18
    v, v0, rho = sky_vis(n), (1 + ns @ UP) / 2, .12
    k = 1.0 if split else (v + max(v0 - v, 0) * rho * .5) / v0
    check(f"sky term, {place}", abs(k - 1) < .05, f"{k:.2f} of the open sky")
    num = SUN * (ns @ l) + SKY * (.6 + .4 * ns @ UP) * k
    num_n = SUN * max(n @ l, 0) + SKY * (.6 + .4 * n @ UP) * k
    stand = np.clip(num / num_n, .5, 2)
    if not OLD:
        stand = np.ones(3) if split else 1 + (stand - 1) * step(.3, .7, n @ ns)
    check(f"stand_k, {place}", abs(stand[1] - 1) < .05, f"{stand[1]:.2f}")


# 2. Crowns on class 1 rock while the alpine share w passes one half.
def crowns(w, a=.8, ground=.10, rock=.15, crown=.03):
    m = .6 * (1 - w)
    keep = (ground * (1 - m) + rock * m) * (1 - a)
    return keep if OLD and w > .5 else keep + crown * a


lo, hi = crowns(.499), crowns(.501)
check("crowns over alpine ground", abs(hi / lo - 1) < .02, f"{lo:.4f} to {hi:.4f}")


# 3. A thin tuft shadow (own 0, one of 8 neighbours lit) at 30 m in full canopy.
def tuft_sun(d, own=0.0, mean=1 / 8):
    b = (mean * .8 + own * .2) * (1 - step(12, 40, d)) + step(12, 40, d)
    w = float(d < 30) if OLD else 1 - step(20, 30, d)
    return own + (b - own) * w


check("tuft shadow at 30 m", abs(tuft_sun(29.95) - tuft_sun(30.05)) < .02, f"{tuft_sun(29.95):.2f} to {tuft_sun(30.05):.2f}")

# 4. Soaked soil (wetness 1) in a full thaw is no darker than soaked soil.
rain = 1 - .91 * .48
both = rain * (1 - .32 * (1 if OLD else 0))
check("rain and thaw", both >= rain - 1e-9, f"{both:.2f} of dry, rain alone {rain:.2f}")
sys.exit(bool(bad))
