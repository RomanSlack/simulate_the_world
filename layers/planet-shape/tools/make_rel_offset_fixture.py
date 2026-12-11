"""Reference vectors for planet-shape `rel_offset` (planet-shape-0004).

For an anchor at finest vertex (face, I0, J0), height h_ref, and a vertex at
(I0 + dI + sub_x, J0 + dJ + sub_y), height h_ref + h_rel, computes the exact
ECEF offset P(n) + h n - (P(n0) + h_ref n0) at 60 significant digits with
mpmath, straight from the definitions (S2 quadratic, S2 face frame, geodetic
normal mapping). Inputs are written with repr() so Rust parses the same
binary64 values.

Writes tests/fixtures/rel_offset.csv (committed).

Usage: /data/stw/.venv/bin/python -I make_rel_offset_fixture.py
"""

import csv
import os
import random

import mpmath as mp

mp.mp.dps = 60
A = mp.mpf(6378137)
F = 1 / mp.mpf("298.257223563")
E2 = F * (2 - F)
FINEST = 2**32

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "tests", "fixtures", "rel_offset.csv")


def uv(i):
    s = mp.mpf(i) / FINEST
    if s >= mp.mpf(1) / 2:
        return (4 * s * s - 1) / 3
    return (1 - 4 * (1 - s) ** 2) / 3


def face_xyz(face, u, v):
    return {
        0: (1, u, v),
        1: (-u, 1, v),
        2: (-u, -v, 1),
        3: (-1, -v, -u),
        4: (v, -1, -u),
        5: (v, u, -1),
    }[face]


def point(face, i, j, h):
    c = [mp.mpf(x) for x in face_xyz(face, uv(i), uv(j))]
    r = mp.sqrt(sum(x * x for x in c))
    n = [x / r for x in c]
    k = A / mp.sqrt(1 - E2 * n[2] ** 2)
    return [k * n[0] + h * n[0], k * n[1] + h * n[1], k * (1 - E2) * n[2] + h * n[2]]


def main():
    rng = random.Random(0x5354_5730_3034)
    rows = []
    subs = [0.0, 0.25, 0.5, 0.875, 0.0078125]
    for case in range(400):
        face = rng.randrange(6)
        i0 = rng.randrange(FINEST)
        j0 = rng.randrange(FINEST)
        if case % 10 == 0:
            i0 = FINEST // 2 + rng.randrange(-1000, 1000)  # straddles the face midline
        mag = 10 ** rng.uniform(0, 9.6)
        di = int(rng.choice([-1, 1]) * mag)
        dj = int(rng.uniform(-1, 1) * mag)
        if case % 7 == 0:
            di, dj = 0, rng.choice([0, 1])
        if case % 13 == 0:
            di = FINEST - i0  # vertex exactly on the u = +1 face edge
        di = max(-i0, min(FINEST - i0 - 1, di)) if di != FINEST - i0 else di
        dj = max(-j0, min(FINEST - j0 - 1, dj))
        sx, sy = rng.choice(subs), rng.choice(subs)
        h_ref = rng.choice([-11000.0, 0.0, 1300.0, 3453.0, 9000.0])
        h_rel = rng.choice([0.0, 0.001, -2.5, rng.uniform(-11000 - h_ref, 9000 - h_ref)])
        p0 = point(face, i0, j0, mp.mpf(h_ref))
        p = point(face, mp.mpf(i0 + di) + mp.mpf(sx), mp.mpf(j0 + dj) + mp.mpf(sy), mp.mpf(h_ref) + mp.mpf(h_rel))
        d = [p[k] - p0[k] for k in range(3)]
        rows.append([face, i0, j0, repr(h_ref), di, dj, repr(sx), repr(sy), repr(h_rel)] + [mp.nstr(x, 30) for x in d])
    with open(OUT, "w", newline="") as f:
        f.write("# planet-shape rel_offset reference: mpmath 60 digits, tools/make_rel_offset_fixture.py\n")
        w = csv.writer(f)
        w.writerow(["face", "i0", "j0", "h_ref", "di", "dj", "sub_x", "sub_y", "h_rel", "dx", "dy", "dz"])
        w.writerows(rows)
    print(f"wrote {len(rows)} rows to {OUT}")


if __name__ == "__main__":
    main()
