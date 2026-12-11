"""Computed counts for docs/explainers/massive-vegetation.md, section 1.

Flat ground, no curvature, pinhole camera 1920x1080 with a 60 degree vertical
field of view (the bench camera, 935 px per radian). Prints ground area in
view and how many plants stand on it at the densities the spikes used.
Run: python3 docs/explainers/tools/counts.py
"""
import numpy as np

W, H = 1920, 1080
P = (H / 2) / np.tan(np.radians(30))  # pixels per unit image plane distance


def footprint(h, pitch_deg, cap=None):
    """Ground area (m^2) per pixel for a camera at height h pitched down."""
    ys = np.arange(H) + 0.5 - H / 2
    xs = np.arange(W) + 0.5 - W / 2
    X, Y = np.meshgrid(xs, ys)
    p = np.radians(pitch_deg)
    f = np.array([np.cos(p), 0.0, -np.sin(p)])
    u = np.array([np.sin(p), 0.0, np.cos(p)])
    r = np.array([0.0, -1.0, 0.0])
    d = f * P + r * X[..., None] - u * Y[..., None]
    d /= np.linalg.norm(d, axis=-1, keepdims=True)
    dz = d[..., 2]
    hit = dz < -1e-9
    t = np.where(hit, h / np.maximum(-dz, 1e-12), np.inf)
    if cap is not None:
        hit &= t * np.sqrt(np.maximum(1 - dz**2, 0)) < cap
    solid = (P / np.sqrt(P**2 + X**2 + Y**2)) ** 3 / P**2
    area = np.where(hit, solid * t**2 / np.maximum(-dz, 1e-12), 0.0)
    return area, hit


if __name__ == "__main__":
    # S12 camera: looks 40 degrees down at every distance; stand 1,248 stems/ha.
    for slant in [16000, 4000, 1000, 200, 30, 3]:
        h = slant * np.sin(np.radians(40))
        area, hit = footprint(h, 40)
        a = area.sum()
        centre = area[H // 2, W // 2] * 1248 / 1e4
        print(
            f"S12 camera at {slant} m: ground {a / 1e6:.4g} km^2, "
            f"trees {a * 1248 / 1e4:.3g}, trees per centre pixel {centre:.3g}"
        )
    # Standing in a meadow: eye at 1.7 m, looking 10 degrees down.
    for cap in [30, 300, 2000]:
        area, hit = footprint(1.7, 10, cap)
        a = area.sum()
        print(
            f"standing, ground within {cap} m: {a:.4g} m^2, "
            f"blades at 3,200/m^2 {a * 3200:.3g}, sagebrush at 0.36/m^2 {a * 0.3608:.3g}, "
            f"ground pixels {hit.sum()}"
        )
