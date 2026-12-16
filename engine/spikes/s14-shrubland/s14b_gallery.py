#!/usr/bin/env python3
"""S14b gallery: hotspot curves (R and J along the principal-plane ring, L1 vs old and new L2)
and before/after band strips. Usage:
  python3 s14b_gallery.py curves BASE_DIR NEW_DIR OUT.png
  python3 s14b_gallery.py strip BASE_BANDS_DIR NEW_BANDS_DIR TAG OUT.jpg   (TAG e.g. sage-50-Side)
"""
import json, os, sys

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt


def ring(d, com, lv):
    for f in ("gonio.json", "gonio-quick.json"):
        p = os.path.join(d, f)
        if os.path.exists(p):
            g = json.load(open(p))
            rows = [r for r in g[com][lv] if r["tag"].startswith("ring")]
            return sorted((r["sun"], r["view"] - r["sun"], r["R_luma"], r["J"]) for r in rows)
    return []


def curves(base, new, out):
    fig, axs = plt.subplots(2, 2, figsize=(11, 7))
    for ci, com in enumerate(("sage", "oak")):
        for qi, (q, name) in enumerate(((2, "R (BRF luma)"), (3, "J (sunlit visible ground)"))):
            ax = axs[qi][ci]
            for d, lv, lab, st in ((new, "L1", "L1 (reference)", "k-"), (base, "L2", "L2 S14 (turbid ellipsoid)", "r--"), (new, "L2", "L2 S14b (Kuusk + clump M)", "g-")):
                rows = ring(d, com, lv)
                for sun, mk in ((40.0, "o"), (60.0, "^")):
                    pts = [(o, r[q]) for r in rows for o in [r[1]] if r[0] == sun]
                    if pts:
                        ax.plot([p[0] for p in pts], [p[1] for p in pts], st, marker=mk, ms=4, label=f"{lab}, sun {sun:.0f}")
            ax.set_title(f"{com}: {name}")
            ax.set_xlabel("view zenith minus sun zenith (deg), principal plane")
            ax.grid(alpha=.3)
            if q == 3 and com == "oak":
                ax.set_yscale("log")
    axs[0][0].legend(fontsize=7)
    fig.suptitle("S14b hotspot: L2 aggregate crown vs L1 along the hotspot ring (quick goniometer)")
    fig.tight_layout()
    fig.savefig(out, dpi=100)


def strip(bd, nd, tags, out):
    """Rows (one per comma-separated tag): brute force | S14 engine | S14b engine | S14 - ref | S14b - ref.
    Difference columns: 8-bit luma of 16 x 16 block means, red = engine brighter, blue = darker, full at 8 levels."""
    import numpy as np
    from PIL import Image, ImageDraw

    def luma(im):
        a = np.asarray(im.convert("RGB"), dtype=np.float64)
        return a @ np.array([0.2126, 0.7152, 0.0722])

    def diff(a, b):
        d = luma(a) - luma(b)
        h, w = (d.shape[0] // 16) * 16, (d.shape[1] // 16) * 16
        m = d[:h, :w].reshape(h // 16, 16, w // 16, 16).mean(axis=(1, 3))
        m = np.kron(m, np.ones((16, 16)))
        t = np.clip(m / 8.0, -1, 1)
        rgb = np.stack([1 - np.clip(-t, 0, 1), 1 - np.abs(t), 1 - np.clip(t, 0, 1)], -1)
        o = np.ones(d.shape + (3,))
        o[:h, :w] = rgb
        return Image.fromarray((o * 255).astype(np.uint8)), m.mean()

    tags = tags.split(",")
    rows = []
    for tag in tags:
        ref = Image.open(os.path.join(bd, f"{tag}-ref.png"))
        e0 = Image.open(os.path.join(bd, f"{tag}-engine.png"))
        e1 = Image.open(os.path.join(nd, f"{tag}-engine.png"))
        (d0, m0), (d1, m1) = diff(e0, ref), diff(e1, ref)
        rows.append(([ref, e0, e1, d0, d1], ["brute force", "S14 chain", "S14b chain", f"S14 - ref ({m0:+.2f})", f"S14b - ref ({m1:+.2f})"]))
    w, h = rows[0][0][0].size
    o = Image.new("RGB", (5 * w, len(rows) * h))
    dr = ImageDraw.Draw(o)
    for j, (tag, (ims, labs)) in enumerate(zip(tags, rows)):
        for i, (im, lab) in enumerate(zip(ims, labs)):
            o.paste(im, (i * w, j * h))
            dr.text((i * w + 6, j * h + 4), f"{tag} {lab}", fill=(0, 0, 0) if i >= 3 else (255, 255, 255))
    o.save(out, quality=88)


if __name__ == "__main__":
    if sys.argv[1] == "curves":
        curves(*sys.argv[2:5])
    else:
        strip(*sys.argv[2:6])
