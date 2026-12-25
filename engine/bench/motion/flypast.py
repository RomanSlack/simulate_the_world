#!/usr/bin/env python3
"""flypast.py DIR [arm ...]: error of far conifers in fast flight (DIR from flypast.sh).
Per arm against the truth (16 samples per frame) and per class of pixel (spire: mapped conifers, which
have no depth of their own; near: plants drawn with depth; ground: the rest, sky left out):
  mae    mean |difference| in 8-bit luma levels
  sharp  gradient of the arm over the gradient of the truth (1 = as sharp)
  shift  sideways offset (px) that best explains the difference, + along x
Plus and minus: standard error over the frames. The classes come from the unjittered mask run."""
import json, subprocess, sys
from pathlib import Path
import numpy as np
W, H, SKIP, STRIDE = 1920, 1080, 16, 3  # frames before SKIP fill the history; every STRIDE-th after it counts


def load(p):
    raw = subprocess.run(["ffmpeg", "-loglevel", "error", "-i", str(p), "-f", "rawvideo", "-pix_fmt", "gray", "-"], capture_output=True, check=True).stdout
    return np.frombuffer(raw, np.uint8).reshape(-1, H, W)


D = Path(sys.argv[1])
arms = sys.argv[2:] or [a for a in ("on", "off") if (D / f"{a}.mp4").exists()]
truth, mask = load(D / "truth.mp4"), load(D / "mask.mp4")
video = {a: load(D / f"{a}.mp4") for a in arms}
n = len(truth)
depth = np.memmap(D / "mask.depth", np.float32, "r").reshape(-1, H // 2, W // 2)
poses = [json.loads(l) for l in (D / "mask.jsonl").open()]
y, x = np.mgrid[0:H, 0:W]
ndc = np.stack([(x + .5) / W * 2 - 1, 1 - (y + .5) / H * 2], -1)


def dist(i):
    d = np.maximum(depth[i].repeat(2, 0).repeat(2, 1), 1e-30)
    q = np.concatenate([ndc, d[..., None], np.ones_like(d)[..., None]], -1) @ np.linalg.inv(np.array(poses[i]["vp_cols"]).reshape(4, 4).T).T
    return np.linalg.norm(q[..., :3] / q[..., 3:], axis=-1)


rows = {a: {} for a in arms}
for i in range(SKIP, n, STRIDE):
    r = dist(i)
    sky = r > 2e4
    spire = (mask[i] > 250) & ~sky
    near = (mask[i] > 8) & (mask[i] <= 250) & ~sky
    ground = (mask[i] <= 8) & ~sky
    cls = {"spire": spire, "near": near, "ground": ground, "spire <400": spire & (r < 400), "spire 400-600": spire & (r >= 400) & (r < 600), "spire >600": spire & (r >= 600)}
    t = truth[i].astype(np.float32)
    ty, tx = np.gradient(t)
    tg = np.hypot(tx, ty)
    for a in arms:
        f = video[a][i].astype(np.float32)
        e = f - t
        fy, fx = np.gradient(f)
        fg = np.hypot(fx, fy)
        for k, m in cls.items():
            if m.sum() > 500:
                em, gm = e[m] - e[m].mean(), tx[m] - tx[m].mean()
                rows[a].setdefault(k, []).append((np.abs(e[m]).mean(), fg[m].sum() / tg[m].sum(), -(em * gm).sum() / (gm * gm).sum(), m.mean(), e[m].mean()))
print(f"{len(range(SKIP, n, STRIDE))} frames")
for a in arms:
    for k, v in rows[a].items():
        v = np.array(v); se = v.std(0) / len(v) ** .5
        print(f"{a:5} {k:14} share {v[:, 3].mean():.3f}  mae {v[:, 0].mean():6.3f} +- {se[0]:.3f}  sharp {v[:, 1].mean():.3f} +- {se[1]:.3f}  shift {v[:, 2].mean():+.3f} +- {se[2]:.3f} px  bias {v[:, 4].mean():+.2f}")
