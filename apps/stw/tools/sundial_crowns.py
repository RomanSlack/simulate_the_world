"""Repack measured 2 m canopy surfaces as porous crown clusters for the Sundial study."""

import sys
import struct
import numpy as np
from pathlib import Path


def tuft(v, meta, center):
    # One porous lobe at each supported 2m return. Preserve measured top,
    # shading, and shadow horizon. No sheet stretched to the ground.
    ok = v[:, 6] > 2.5
    v, meta = v[ok], meta[ok]
    up = center / np.linalg.norm(center)
    east = np.cross([0, 0, 1], up)
    east /= np.linalg.norm(east)
    north = np.cross(up, east)
    i, j, k = np.rint((center + v[:, :3]).T * 4).astype("u4")
    seed = i * 73856093 ^ j * 19349663 ^ k * 83492791

    def noise(s):
        z = seed ^ np.uint32(s)
        z = (z ^ (z >> 16)) * np.uint32(0x7FEB352D)
        z = (z ^ (z >> 15)) * np.uint32(0x846CA68B)
        return (z >> 8) / 16777216

    h = v[:, 6]
    a = noise(77) * 6.283185
    rad = np.clip(0.56 * np.sqrt(h), 0.83, 2.10)
    vs = [v.copy()]
    ix = []
    for t in range(6):
        theta = a + t * 1.047198
        x, y = np.cos(theta), np.sin(theta)
        r = rad * (0.66 + 0.62 * noise(687 + t))
        drop = np.minimum(h * 0.91, 2.7 + rad * 2.7) * (0.64 + 0.42 * noise(927 + t))
        w = v.copy()
        w[:, :3] += (x[:, None] * east + y[:, None] * north) * r[:, None] - up * drop[
            :, None
        ]
        w[:, 3:5] = 0.44 * w[:, 3:5] + 1.2 * np.stack([x, y], 1)
        w[:, 5] *= 0.53 + 0.32 * noise(809 + t)
        w[:, 6] = 1.85 + 1.05 * noise(105 + t)
        vs.append(w)
        ix.extend([0, t + 1, 1 + (t + 1) % 6])
    vs[0][:, 6] = np.minimum(vs[0][:, 6], 7.2)
    out = np.stack(vs, axis=1).reshape(-1, 8)
    index = np.arange(len(v), dtype="u4")[:, None] * 7 + np.array(ix, dtype="u4")
    return out, np.repeat(meta, 7), index.flatten()


def bake(src, dst):
    fmt = struct.Struct("<3dfII")
    tmp = dst.with_suffix(".partial")
    with src.open("rb") as f, tmp.open("wb") as out:
        while True:
            x, y, z, r, n, c = fmt.unpack(f.read(fmt.size))
            if not n:
                out.write(bytes(fmt.size))
                out.write(f.read())
                break
            v = np.fromfile(f, "<f4", count=8 * n).reshape(n, 8)
            meta = np.fromfile(f, "<u4", count=n)
            f.seek(c * 4, 1)
            v, meta, ix = tuft(v, meta, np.array([x, y, z]))
            if len(v) == 0:
                continue
            out.write(fmt.pack(x, y, z, r + 10, len(v), len(ix)))
            v.astype("<f4").tofile(out)
            meta.tofile(out)
            ix.astype("<u4").tofile(out)
    tmp.replace(dst)


if __name__ == "__main__":
    root, output = map(Path, sys.argv[1:])
    output.mkdir(parents=True, exist_ok=True)
    for src in sorted(root.glob("*.roof")):
        dst = output / src.name
        if not dst.exists():
            bake(src, dst)
