"""Rule 4 check of the rock margins (geology-0001): per masked cell, the near cover (zero contour
of the bilinear margin plus the cell's edge offset and edge noise, as rock.slang's mask_contour) against the margin-sign
mean, which is the cell's f = n / 256 and what the box means give from one sub-cell on.

Usage: python3 -I check_margins.py [FIELD_DIR] [--cells N]
"""

import argparse
import os
import struct
from pathlib import Path

import numpy as np

NOISE_AMP = 5.0  # as rock.slang
EDGE_BIAS = 0.0  # extra offset on top of each cell's edge offset (word 32)


def load(path):
    b = path.read_bytes()
    assert b[:8] == b"STWRMK02"
    level, n, words, step = struct.unpack("<IIIf", b[8:24])
    counts = [struct.unpack("<IIII", b[24 + 16 * k:40 + 16 * k])[3] for k in range(n)]
    w = np.frombuffer(b, np.uint32, offset=24 + 16 * n).reshape(-1, words)
    assert len(w) == sum(counts)
    return w, step


def decode(w, step):
    u = (w[:, :32, None] >> (4 * np.arange(8, dtype=np.uint32))) & 15  # [mask][word][nibble]
    return ((u.reshape(-1, 16, 16).astype(np.float64)) - 7.5) * step  # [mask][y][x]


def value_noise(x, y, rng_table):
    """Smoothed value noise on a unit lattice (statistics of edge_noise, not its exact hash)."""
    gx, gy = np.floor(x).astype(np.int64), np.floor(y).astype(np.int64)
    tx, ty = x - gx, y - gy
    tx, ty = tx * tx * (3 - 2 * tx), ty * ty * (3 - 2 * ty)
    def v(i, j):
        return rng_table[(i * 73856093 ^ j * 19349663) % len(rng_table)]
    return (v(gx, gy) * (1 - tx) + v(gx + 1, gy) * tx) * (1 - ty) + (v(gx, gy + 1) * (1 - tx) + v(gx + 1, gy + 1) * tx) * ty


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dir", nargs="?", default=os.path.join(os.environ.get("STW_DATA", "/data/stw"), "derived/geology/rock/v2"))
    ap.add_argument("--cells", type=int, default=2000)
    ap.add_argument("--bias", type=float, default=EDGE_BIAS, help="degrees added to the margin (rock.slang EDGE_BIAS)")
    a = ap.parse_args()
    w, step = load(Path(a.dir) / "M18.masks")
    rng = np.random.default_rng(1)
    pick = rng.choice(len(w), min(a.cells, len(w)), replace=False)
    m = decode(w[pick], step)
    off_c = w[pick, 32].view(np.float32)
    f = (m > 0).mean((1, 2))
    # sample positions 0..16 at 8 per sub-cell, bilinear between sub-cell centres clamped inside
    s = (np.arange(128) + 0.5) / 8
    u = np.clip(s - 0.5, 0, 15)
    i0 = np.floor(u).astype(int); i1 = np.minimum(i0 + 1, 15); t = u - i0
    table = rng.uniform(-1, 1, 1 << 16)
    cover = []
    for k in range(len(m)):
        mk = m[k]
        rows = mk[i0] * (1 - t)[:, None] + mk[i1] * t[:, None]          # [y][x16]
        v = rows[:, i0] * (1 - t)[None, :] + rows[:, i1] * t[None, :]   # [y][x]
        off = rng.uniform(0, 1e4, 2)
        nz = (0.67 * value_noise(s[None, :] * 2 + off[0], s[:, None] * 2 + off[1], table)   # 1.2 m lattice
              + 0.33 * value_noise(s[None, :] * 4 + off[1], s[:, None] * 4 + off[0], table))  # 0.6 m
        cover.append((v + off_c[k] + a.bias + NOISE_AMP * nz > 0).mean())
    cover = np.array(cover)
    d = cover - f
    sp = f < 0.1
    print(f"sparse cells (f < 0.1) {sp.sum()}: f mean {f[sp].mean():.4f}, contour {cover[sp].mean():.4f}, per-cell |d| mean {np.abs(d[sp]).mean():.4f}")
    print(f"bias {a.bias:+.2f} deg, cells {len(m)}: f mean {f.mean():.4f}, contour cover mean {cover.mean():.4f}, "
          f"error {d.mean():+.4f}, per-cell |d| mean {np.abs(d).mean():.4f} p95 {np.percentile(np.abs(d), 95):.4f}")


if __name__ == "__main__":
    main()
