"""Gallery figures for clouds-0004/0005 (evaluation visuals only; the engine never reads them).

  plot_clouds.py cover   SNAPSHOT.stwc OUT.png   global low / mid / high cover and random-overlap
                                                 total (1 - (1-l)(1-m)(1-h)) from one snapshot
  plot_clouds.py xsect   XSECTION.json OUT.png   Wasatch density cross-sections written by
                                                 layers/clouds/examples/wasatch_xsection.rs
  plot_clouds.py polar   BEFORE.f32 AFTER.f32 OUT.png   north-cap cover_vs_source error maps
                                                 written by layers/clouds/examples/polar_diag.rs
"""
import json
import os
import sys

import numpy as np
import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

from build_snapshot import read_snapshot  # noqa: E402


def cover(snap_path, out):
    s = read_snapshot(snap_path)
    c = [L["cover"].astype(float) / 255.0 for L in s["layers"]]
    total = 1 - (1 - c[0]) * (1 - c[1]) * (1 - c[2])
    # Centre on 180 so the Americas and Pacific read as one block; lon 0..360 -> -180..180.
    roll = lambda a: np.roll(a, 720, axis=1)  # noqa: E731
    fig, ax = plt.subplots(2, 2, figsize=(12, 6.6))
    panels = [(total, "total (random overlap of the 3 layers)"), (c[0], "low (surface to 0.8 ps)"),
              (c[1], "mid (0.8 to 0.45 ps)"), (c[2], "high (above 0.45 ps)")]
    for a, (f, t) in zip(ax.ravel(), panels):
        im = a.imshow(roll(f), extent=[-180, 180, -90, 90], vmin=0, vmax=1, cmap="Blues_r",
                      interpolation="nearest")
        a.plot([-111.72], [40.60], marker="+", color="orange", ms=8, mew=1.5)
        a.set_title(t, fontsize=10)
        a.set_xticks(range(-180, 181, 60))
        a.set_yticks(range(-90, 91, 30))
        a.tick_params(labelsize=7)
    fig.colorbar(im, ax=ax, shrink=0.8, label="cloud cover")
    fig.suptitle(f"{s['id']}: ERA5 cloud cover in the stw.clouds.snapshot/1 layers "
                 f"(+ Twin Peaks). Contains modified Copernicus Climate Change Service information.",
                 fontsize=9)
    fig.savefig(out, dpi=80)
    print("wrote", out, os.path.getsize(out), "bytes")


def xsect(json_path, out):
    meta = json.load(open(json_path))
    d = os.path.dirname(json_path)
    arrs = {(a["plane"], a["footprint_m"]): a for a in meta["arrays"]}
    fps = sorted({a["footprint_m"] for a in meta["arrays"] if a["plane"] == "we"})
    fig, ax = plt.subplots(len(fps) + 1, 2, figsize=(13, 3.0 * (len(fps) + 1)))
    vmax = 0
    data = {}
    for k, a in arrs.items():
        v = np.fromfile(os.path.join(d, a["file"]), dtype="<f4").reshape(a["nz"], a["nx"])
        data[k] = v
        if a["plane"] != "h6000":
            vmax = max(vmax, np.percentile(v, 99.9))
    vmax = max(vmax, 1e-4)
    for r, fp in enumerate(fps):
        for c, plane in enumerate(["we", "sn"]):
            a = arrs[(plane, fp)]
            ext = [-a["half_km"], a["half_km"], 0, a["z_top_m"] / 1000]
            im = ax[r, c].imshow(data[(plane, fp)], origin="lower", extent=ext, aspect="auto",
                                 vmin=0, vmax=vmax, cmap="magma")
            lab = "west-east" if plane == "we" else "south-north"
            ax[r, c].set_title(f"{lab} through Twin Peaks, footprint {fp:g} m", fontsize=9)
            ax[r, c].set_ylabel("km above ellipsoid", fontsize=8)
            ax[r, c].tick_params(labelsize=7)
    h = arrs[("h6000", 100)]
    hv = data[("h6000", 100)]
    ax[-1, 0].imshow(hv, extent=[-h["half_km"], h["half_km"], -h["half_km"], h["half_km"]],
                     vmin=0, vmax=max(np.percentile(hv, 99.9), 1e-4), cmap="magma")
    ax[-1, 0].set_title("horizontal slice at 6,000 m, footprint 100 m (km east / north)", fontsize=9)
    ax[-1, 0].tick_params(labelsize=7)
    ax[-1, 1].axis("off")
    col = meta["column"]
    txt = "Snapshot column at Twin Peaks:\n" + "\n".join(
        f"{n}: cover {c['cover']:.2f}, {c['base_m']:.0f} to {c['top_m']:.0f} m, "
        f"{c['wp_g_m2']:.0f} g/m2, ice {c['ice']:.2f}" for n, c in zip(["low", "mid", "high"], col))
    ax[-1, 1].text(0.0, 0.5, txt, fontsize=9, va="center", family="monospace")
    fig.colorbar(im, ax=ax[:-1, :], shrink=0.6, label="extinction sigma_t (1/m)")
    fig.suptitle(f"{meta['snapshot']}: stw-clouds cloud_density over the Wasatch "
                 f"(CPU f64 reference, dt = {meta['dt_s']} s)", fontsize=10)
    fig.savefig(out, dpi=70)
    print("wrote", out, os.path.getsize(out), "bytes")


def polar(before, after, out):
    """North-cap maps of per-cell max |generated - snapshot cover| over the 3 layers, before
    and after a calibration change (f32 rows x 1440 from examples/polar_diag.rs DIAG_OUT)."""
    from matplotlib.colors import BoundaryNorm
    levels = [0, 0.025, 0.05, 0.075, 0.10, 0.15, 0.20, 0.30]
    norm = BoundaryNorm(levels, 256)
    fig, ax = plt.subplots(1, 2, figsize=(12, 6.2), subplot_kw={"projection": "polar"})
    for a, (path, title) in zip(ax, [(before, "before: global slope, 3 iterations"),
                                     (after, "after: realized cell slope, pole-row stencil, 4 iterations")]):
        e = np.fromfile(path, dtype="<f4").reshape(-1, 1440)
        rows = e.shape[0]
        r_edges = np.clip(np.arange(rows + 1) * 0.25 - 0.125, 0, None)
        t_edges = np.radians(np.arange(1441) * 0.25 - 0.125)
        im = a.pcolormesh(t_edges, r_edges, e, cmap="magma_r", norm=norm, shading="flat",
                          rasterized=True)
        a.set_ylim(0, rows * 0.25)
        a.set_yticks([5, 10, 15, 20])
        a.set_yticklabels(["85N", "80N", "75N", "70N"], fontsize=7)
        a.tick_params(labelsize=7)
        n_bad = int((e > 0.10).sum())
        a.set_title(f"{title}\nmax {e.max():.3f}, {n_bad} cells above 0.10", fontsize=10)
    fig.colorbar(im, ax=ax, shrink=0.7, label="max over layers of |generated - snapshot cover|")
    fig.suptitle("clouds-0009: clouds.cover_vs_source per 0.25 deg cell north of 69.5 N, "
                 "era5-2012-06-25T18 (limit 0.10)", fontsize=11)
    fig.savefig(out, dpi=80)
    print("wrote", out, os.path.getsize(out), "bytes")


if __name__ == "__main__":
    if sys.argv[1] == "polar":
        polar(sys.argv[2], sys.argv[3], sys.argv[4])
    else:
        {"cover": cover, "xsect": xsect}[sys.argv[1]](sys.argv[2], sys.argv[3])
