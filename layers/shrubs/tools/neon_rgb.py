"""shrubs-0005: canopy reflectance of the Wasatch thickets as linear Rec.709 RGB, from the full
NEON spectrum (not Sentinel-2 bands taken as r, g, b).

Same tiles, communities, canopy selection (BpS code, CHM band, NDVI) and "all" / "sunlit"
split as data-pipeline-0013 (pipeline/studies/neon_redb_canopy.py, reused). Per community the
mean reflectance spectrum over 380 to 780 nm is integrated against the CIE 1931 2 degree colour
matching functions under illuminant D65 and taken to linear Rec.709 (sRGB primaries, D65 white):
a perfect white reflector maps to (1, 1, 1). This is the reflectance an object of that
spectrum shows under daylight in the engine's linear Rec.709 working space. The Sentinel-2
band means are kept beside it for comparison.

Run (pod, needs h5py, rasterio, colour-science): python3 neon_rgb.py extract | summary
Writes $STW_DATA/studies/neon_redb/canopy_rgb709.jsonl, one line per tile as it finishes
(skips tiles already there), and deletes each tile after use.
"""
import json
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "pipeline/studies"))
import neon_redb_canopy as nc  # noqa: E402

OUT = nc.OUT / "canopy_rgb709.jsonl"
VIS = (380.0, 780.0)
# XYZ (D65 white) to linear Rec.709 (IEC 61966-2-1)
M709 = np.array([[3.2404542, -1.5371385, -0.4985314], [-0.9692660, 1.8760108, 0.0415560], [0.0556434, -0.2040259, 1.0572252]])


def weights(wl):
    """Per band: (3, nb) weights so rgb = W @ R (R reflectance per band), white -> (1, 1, 1)."""
    import colour
    cmf = colour.MSDS_CMFS["CIE 1931 2 Degree Standard Observer"]
    d65 = colour.SDS_ILLUMINANTS["D65"]
    x = np.interp(wl, cmf.wavelengths, cmf.values[:, 0], left=0, right=0)
    y = np.interp(wl, cmf.wavelengths, cmf.values[:, 1], left=0, right=0)
    z = np.interp(wl, cmf.wavelengths, cmf.values[:, 2], left=0, right=0)
    s = np.interp(wl, d65.wavelengths, d65.values, left=0, right=0)
    dl = np.gradient(wl)  # band widths (NEON bands are about 5 nm, evenly spaced)
    xyz = np.stack([x, y, z]) * s * dl
    xyz /= (y * s * dl).sum()  # Y of the perfect white = 1
    w = M709 @ xyz
    return w / (w @ np.ones(len(wl)))[:, None]  # remove the few-1e-3 rounding so white is exactly 1


def reduce_tile(h5path, chmpath, e, n):
    import h5py
    import rasterio
    with h5py.File(h5path, "r") as f:
        g = f["REDB"]["Reflectance"]
        data = g["Reflectance_Data"]
        scale = float(data.attrs.get("Scale_Factor", 10000.0))
        nodata = float(data.attrs.get("Data_Ignore_Value", -9999.0))
        wl_all = g["Metadata"]["Spectral_Data"]["Wavelength"][:]
        lo = int(np.searchsorted(wl_all, VIS[0])); hi = int(np.searchsorted(wl_all, 899.0, side="right"))
        sub = data[:, :, lo:hi].astype(np.float32)
        wl = wl_all[lo:hi]
    valid = sub[..., 0] != nodata
    refl = sub / scale
    with rasterio.open(chmpath) as src:
        chm = src.read(1).astype(np.float32)
    codes = np.kron(nc.bps_codes_utm(e, n, step=20), np.ones((20, 20), int))[::-1]
    bm = nc.band_means(refl, wl, np.ones(valid.shape, bool))
    b4, b8 = bm["B4"].reshape(valid.shape), bm["B8"].reshape(valid.shape)
    ndvi = (b8 - b4) / np.maximum(b8 + b4, 1e-6)
    vis = wl <= VIS[1]
    W = weights(wl[vis])
    res = {"e": e, "n": n, "communities": {}}
    for k, (cs, (h0, h1)) in nc.COMMUNITIES.items():
        m = valid & np.isin(codes, list(cs)) & (chm >= h0) & (chm <= h1) & (ndvi >= nc.NDVI_MIN)
        if m.sum() < 200:
            continue
        lit = m & (b8 >= np.median(b8[m]))
        r = {"pixels": int(m.sum())}
        for name, mm in (("all", m), ("sunlit", lit)):
            spec = refl[mm][:, vis].mean(0)
            rgb = W @ spec
            r[name] = {"rgb709": [round(float(v), 4) for v in rgb],
                       "s2": {b: round(float(refl[mm][:, (wl >= a) & (wl <= c)].mean()), 4) for b, (a, c) in nc.S2.items() if b != "B8"}}
        res["communities"][k] = r
    return res


def extract():
    nc.TMP.mkdir(parents=True, exist_ok=True)
    done = {(r["e"], r["n"]) for r in map(json.loads, OUT.read_text().splitlines())} if OUT.exists() else set()
    for c in json.loads((nc.OUT / "plan.json").read_text()):
        e, n = c["e"], c["n"]
        if (e, n) in done:
            print("skip", e, n, flush=True)
            continue
        h5 = nc.fetch(nc.REFL.format(e=e, n=n), nc.TMP / f"{e}_{n}.h5")
        chm = nc.fetch(nc.CHM.format(e=e, n=n), nc.TMP / f"{e}_{n}_chm.tif")
        try:
            res = reduce_tile(h5, chm, e, n)
        finally:
            h5.unlink(missing_ok=True)
            chm.unlink(missing_ok=True)
        with open(OUT, "a") as fh:
            fh.write(json.dumps(res) + "\n")
        print(e, n, {k: (v["pixels"], v["all"]["rgb709"]) for k, v in res["communities"].items()}, flush=True)


def summary():
    rows = [json.loads(s) for s in OUT.read_text().splitlines()]
    for k in nc.COMMUNITIES:
        for name in ("all", "sunlit"):
            items = [(r["communities"][k]["pixels"], r["communities"][k][name]) for r in rows if k in r["communities"]]
            if not items:
                continue
            w = np.array([p for p, _ in items], float)
            rgb = np.average([v["rgb709"] for _, v in items], axis=0, weights=w)
            s2 = {b: float(np.average([v["s2"][b] for _, v in items], weights=w)) for b in ("B4", "B3", "B2")}
            print(f"{k:18s} {name:6s} tiles {len(items)} px {int(w.sum()):8d}  rgb709 {rgb[0]:.4f} {rgb[1]:.4f} {rgb[2]:.4f}   S2 B4/B3/B2 {s2['B4']:.4f} {s2['B3']:.4f} {s2['B2']:.4f}")


if __name__ == "__main__":
    {"extract": extract, "summary": summary}[sys.argv[1]]()
