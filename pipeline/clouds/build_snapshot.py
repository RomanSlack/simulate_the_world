"""Build `stw.clouds.snapshot/1` files from the raw ARCO-ERA5 chunks of one day (clouds-0004).

One file per UTC hour: global 0.25 deg grid (1440 x 721, rows 90 N to 90 S, columns 0 to
359.75 E), three layers per column split at ERA5's own sigma boundaries (low: p > 0.8 ps,
mid: 0.45 ps < p <= 0.8 ps, high: p <= 0.45 ps; the boundaries ECMWF uses for lcc/mcc/hcc).

Per layer and column:
  cover   u8   ERA5 lcc / mcc / hcc (model-level overlap, so it is exactly ERA5's number)
  base    u16  metres above the WGS84 ellipsoid = BASE_OFFSET_M + 4 q
  top     u16  same encoding
  wp      u16  in-cloud water path (liquid + ice), g/m^2, log-encoded (0 = none)
  ice     u8   ice fraction of that water path (0 = all liquid, 255 = all ice)
  wind_u  f16  m/s, eastward, at the layer's mid height
  wind_v  f16  m/s, northward
plus land u8 per column (ERA5 land-sea mask; the density function picks the land or ocean
droplet radius from it, CloudParams.r_eff_liquid_um).

How the numbers are derived from the 37 pressure levels (documented in layers/clouds/README.md):
  * Heights: geopotential / g0 = geopotential height, converted to geometric height above mean
    sea level (sphere of radius 6,371,229 m, the IFS constant), plus the EGM2008 undulation to get
    height above the ellipsoid (ERA5's mean sea level is taken as the geoid; error a few metres).
  * base/top: the lowest and highest levels inside the layer, above ground, with cloud fraction
    >= CC_MIN, extended half way to the neighbouring level and clipped to the layer's bounds.
    The lowest cloudy layer's base is replaced by ERA5's `cloud_base_height` (computed on the
    137 model levels, so finer than 37 pressure levels) when it falls inside the layer.
    Layers with no cloudy level get their bounds (nominal heights) so that bilinear
    interpolation next to cloudy cells does not pull bases to the ground.
  * Water: grid-mean liquid + ice per layer from the pressure levels (trapezoid in p, above
    ground), rescaled per column so the three layers sum to ERA5's model-level totals
    `tclw + tciw`, then divided by the layer cover to give the in-cloud path.

  python build_snapshot.py 2012-06-25 --out $STW_DATA/derived/clouds/snapshots [--hours 0-23]
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import struct
from datetime import date, datetime, timezone

import numpy as np
import zstandard

import arco

MAGIC = b"STWC"
VERSION = 1
SOURCE_ERA5 = 1
CODEC_ZSTD = 1
BASE_OFFSET_M = -1000.0
HEIGHT_STEP_M = 4.0
WP_LOG10_MIN, WP_LOG10_MAX = -2.0, 4.0  # 0.01 g/m^2 to 10 kg/m^2
CC_MIN = 0.01
G0 = 9.80665
R_IFS = 6_371_229.0
SIGMA_BOUNDS = (0.8, 0.45)
ATTRIBUTION = ("Contains modified Copernicus Climate Change Service information {year} "
               "(ERA5, Hersbach et al. 2020, doi:10.24381/cds.bd0915c6 and 10.24381/cds.adbb2d47; "
               "CC BY 4.0), read from Google ARCO-ERA5. Neither the European Commission nor ECMWF "
               "is responsible for any use that may be made of the Copernicus information or data "
               "it contains.")
HDR_FMT = "<4sHHHHBBBBq32sffffQQH"  # 90 bytes, then the attribution string, then the payload
FIELDS = [("cover", "u1"), ("base", "<u2"), ("top", "<u2"), ("wp", "<u2"), ("ice", "u1"),
          ("wind_u", "<f2"), ("wind_v", "<f2")]


def load_geoid(lat, lon):
    """EGM2008 undulation at the ERA5 grid points (exact posts of the 2.5' GeographicLib grid)."""
    path = os.path.join(os.environ.get("STW_DATA", "/data/stw"), "raw/egm2008/geoids/egm2008-2_5.pgm")
    with open(path, "rb") as f:
        assert f.readline().strip() == b"P5"
        offset = scale = None
        line = f.readline()
        while line.startswith(b"#"):
            if line.startswith(b"# Offset"):
                offset = float(line.split()[2])
            if line.startswith(b"# Scale"):
                scale = float(line.split()[2])
            line = f.readline()
        w, h = map(int, line.split())
        assert int(f.readline()) == 65535
        g = np.frombuffer(f.read(), dtype=">u2").reshape(h, w)
    assert (w, h) == (8640, 4321)
    # GeographicLib grid: row 0 = 90 N, col 0 = 0 E, step 2.5' = 1/24 deg; 0.25 deg = 6 posts.
    ri = np.rint((90.0 - lat) * 24).astype(int)
    ci = np.rint(lon * 24).astype(int) % w
    return offset + scale * g[np.ix_(ri, ci)].astype(np.float64)


def geometric_ellipsoidal(z_geopot, n_geoid):
    hgp = z_geopot / G0
    return R_IFS * hgp / (R_IFS - hgp) + n_geoid


def encode_height(h):
    return np.clip(np.rint((h - BASE_OFFSET_M) / HEIGHT_STEP_M), 0, 65535).astype("<u2")


def decode_height(q):
    return BASE_OFFSET_M + HEIGHT_STEP_M * q.astype(np.float64)


def encode_wp(w):
    q = np.zeros(w.shape, "<u2")
    pos = w > 10 ** WP_LOG10_MIN
    t = (np.log10(w[pos]) - WP_LOG10_MIN) / (WP_LOG10_MAX - WP_LOG10_MIN)
    q[pos] = 1 + np.clip(np.rint(t * 65534), 0, 65534).astype("<u2")
    return q


def decode_wp(q):
    q = q.astype(np.float64)
    return np.where(q > 0, 10 ** (WP_LOG10_MIN + (q - 1) / 65534 * (WP_LOG10_MAX - WP_LOG10_MIN)), 0.0)


def interp_columns(hgt, val, h):
    """Linear interpolation per column of val(hgt) at height h; hgt is (L, N), increasing with L."""
    L = hgt.shape[0]
    idx = np.clip((hgt < h[None, :]).sum(axis=0), 1, L - 1)
    n = np.arange(h.size)
    h0, h1 = hgt[idx - 1, n], hgt[idx, n]
    v0, v1 = val[idx - 1, n], val[idx, n]
    t = np.clip((h - h0) / np.maximum(h1 - h0, 1e-6), 0, 1)
    return v0 + (v1 - v0) * t


def build_hour(raw_dir, t, n_geoid):
    get = lambda v: arco.decode(v, arco.fetch_raw(v, t, cache_dir=raw_dir))  # noqa: E731 (cache only)
    nlat, nlon = arco.NLAT, arco.NLON
    N = nlat * nlon
    p = arco.LEVELS_HPA * 100.0  # (37,) Pa, top to bottom
    # Reorder levels bottom-up (index 0 = 1000 hPa) so heights increase with index.
    order = np.arange(36, -1, -1)
    p = p[order]
    cc = get("fraction_of_cloud_cover")[order].reshape(37, N).astype(np.float64)
    ql = get("specific_cloud_liquid_water_content")[order].reshape(37, N).astype(np.float64)
    qi = get("specific_cloud_ice_water_content")[order].reshape(37, N).astype(np.float64)
    z = get("geopotential")[order].reshape(37, N).astype(np.float64)
    u = get("u_component_of_wind")[order].reshape(37, N).astype(np.float64)
    v = get("v_component_of_wind")[order].reshape(37, N).astype(np.float64)
    two = {k: get(k).reshape(N).astype(np.float64) for k in
           ["low_cloud_cover", "medium_cloud_cover", "high_cloud_cover", "cloud_base_height",
            "surface_pressure", "geopotential_at_surface", "land_sea_mask",
            "total_column_cloud_liquid_water", "total_column_cloud_ice_water"]}
    ng = n_geoid.reshape(N)
    hgt = geometric_ellipsoidal(z, ng[None, :])  # (37, N)
    ps = two["surface_pressure"]
    h_sfc = geometric_ellipsoidal(two["geopotential_at_surface"], ng)
    above = p[:, None] < ps[None, :]
    # Water per level: trapezoid weights in p, levels below ground excluded.
    dp = np.zeros(37)
    dp[1:-1] = 0.5 * (p[:-2] - p[2:])
    dp[0] = 0.5 * (p[0] - p[1])
    dp[-1] = 0.5 * (p[-2] - p[-1]) + p[-1]
    wl = ql * dp[:, None] / G0 * 1000.0 * above  # g/m^2 per level
    wi = qi * dp[:, None] / G0 * 1000.0 * above
    sigma = p[:, None] / ps[None, :]
    layer_of = np.where(sigma > SIGMA_BOUNDS[0], 0, np.where(sigma > SIGMA_BOUNDS[1], 1, 2))
    # Layer bound heights: height at p = sigma_b * ps, log-p interpolation on level heights.
    logp = np.log(p)

    def height_at_p(pt):
        lp = np.log(pt)
        # logp decreases with index; count levels with logp > lp
        idx = np.clip((logp[:, None] > lp[None, :]).sum(axis=0), 1, 36)
        n = np.arange(N)
        t_ = (lp - logp[idx - 1]) / (logp[idx] - logp[idx - 1])
        return hgt[idx - 1, n] + (hgt[idx, n] - hgt[idx - 1, n]) * np.clip(t_, -1, 2)

    bounds = [h_sfc, np.maximum(height_at_p(SIGMA_BOUNDS[0] * ps), h_sfc),
              np.maximum(height_at_p(SIGMA_BOUNDS[1] * ps), h_sfc), None]
    bounds[3] = np.maximum(20000.0, bounds[2] + 100.0)  # high layer: up to 20 km (top of tropical tropopause)
    covers = [two["low_cloud_cover"], two["medium_cloud_cover"], two["high_cloud_cover"]]
    w_layer = np.zeros((3, N))
    wi_layer = np.zeros((3, N))
    for L in range(3):
        m = layer_of == L
        w_layer[L] = ((wl + wi) * m).sum(axis=0)
        wi_layer[L] = (wi * m).sum(axis=0)
    tot_true = (two["total_column_cloud_liquid_water"] + two["total_column_cloud_ice_water"]) * 1000.0
    tot_lev = w_layer.sum(axis=0)
    scale = np.where(tot_lev > 1e-6, tot_true / np.maximum(tot_lev, 1e-12), 1.0)
    stats = {"levels_vs_model_total_ratio_median": float(np.median(tot_lev[tot_true > 1] / tot_true[tot_true > 1]))}
    w_layer *= scale[None, :]
    wi_layer *= scale[None, :]
    cbh_abs = h_sfc + two["cloud_base_height"]
    cbh_ok = np.isfinite(two["cloud_base_height"])
    lowest_done = np.zeros(N, bool)
    out = {}
    idx_all = np.arange(37)[:, None]
    for L in range(3):
        f = np.clip(covers[L], 0, 1)
        cloudy = (layer_of == L) & above & (cc >= CC_MIN)
        anyc = cloudy.any(axis=0)
        k_lo = np.where(anyc, np.where(cloudy, idx_all, 99).min(axis=0), 0)
        k_hi = np.where(anyc, np.where(cloudy, idx_all, -1).max(axis=0), 0)
        n = np.arange(N)
        h_lo = hgt[k_lo, n]
        h_hi = hgt[k_hi, n]
        below = np.where(k_lo > 0, hgt[np.maximum(k_lo - 1, 0), n], h_sfc)
        below = np.where((k_lo > 0) & above[np.maximum(k_lo - 1, 0), n], below, h_sfc)
        abovev = np.where(k_hi < 36, hgt[np.minimum(k_hi + 1, 36), n], h_hi + 1000.0)
        lo_b, hi_b = bounds[L], bounds[L + 1]
        base = np.clip(0.5 * (h_lo + below), lo_b, hi_b)
        top = np.clip(0.5 * (h_hi + abovev), lo_b, hi_b)
        # Model-level cloud base for the lowest cloudy layer.
        use_cbh = anyc & ~lowest_done & cbh_ok & (cbh_abs >= lo_b) & (cbh_abs <= top)
        base = np.where(use_cbh, cbh_abs, base)
        lowest_done |= anyc | (f > 0.5 / 255)
        base = np.where(anyc, base, lo_b)
        top = np.where(anyc, top, hi_b)
        top = np.maximum(top, base + HEIGHT_STEP_M)
        has = f >= 0.5 / 255
        wp_in = np.where(has, w_layer[L] / np.maximum(f, 1e-6), 0.0)
        ice = np.where(w_layer[L] > 0, wi_layer[L] / np.maximum(w_layer[L], 1e-12), 0.0)
        hm = 0.5 * (base + top)
        uu = interp_columns(hgt, u, hm)
        vv = interp_columns(hgt, v, hm)
        out[L] = {"cover": np.rint(f * 255).astype("u1"), "base": encode_height(base),
                  "top": encode_height(top), "wp": encode_wp(wp_in),
                  "ice": np.rint(np.clip(ice, 0, 1) * 255).astype("u1"),
                  "wind_u": uu.astype("<f2"), "wind_v": vv.astype("<f2")}
        stats[f"layer{L}_cover_without_cloudy_level"] = int((has & ~anyc).sum())
        stats[f"layer{L}_cover_without_water"] = int((has & (w_layer[L] <= 0)).sum())
        stats[f"layer{L}_cbh_used"] = int(use_cbh.sum())
    land = np.rint(np.clip(two["land_sea_mask"], 0, 1) * 255).astype("u1")
    return out, land, covers, stats


def pack(out, land, valid: datetime, snap_id: str) -> tuple[bytes, int]:
    payload = b"".join(out[L][name].tobytes() for L in range(3) for name, _ in FIELDS) + land.tobytes()
    comp = zstandard.ZstdCompressor(level=12).compress(payload)
    attr = ATTRIBUTION.format(year=valid.year).encode()  # the data year (was fixed at 2012)
    sid = snap_id.encode().ljust(32, b"\0")
    hdr = struct.pack(HDR_FMT, MAGIC, VERSION, 0, arco.NLON, arco.NLAT, 3,
                      SOURCE_ERA5, CODEC_ZSTD, 0, int(valid.timestamp()), sid, BASE_OFFSET_M,
                      HEIGHT_STEP_M, WP_LOG10_MIN, WP_LOG10_MAX, len(comp), len(payload), len(attr))
    hdr = hdr[:6] + struct.pack("<H", len(hdr) + len(attr)) + hdr[8:]
    return hdr + attr + comp, len(payload)


def read_snapshot(path):
    """Reference decoder (Python); the Rust one in layers/clouds must agree."""
    with open(path, "rb") as f:
        data = f.read()
    fmt = HDR_FMT
    n0 = struct.calcsize(fmt)
    (magic, ver, hlen, nlon, nlat, nl, src, codec, _, vt, sid, off, step, lmin, lmax, clen, rlen,
     alen) = struct.unpack(fmt, data[:n0])
    assert magic == MAGIC and ver == VERSION
    attr = data[n0:n0 + alen].decode()
    raw = zstandard.ZstdDecompressor().decompress(data[hlen:hlen + clen], max_output_size=rlen)
    N = nlon * nlat
    pos = 0
    layers = []
    for L in range(nl):
        d = {}
        for name, dt in FIELDS:
            nb = np.dtype(dt).itemsize * N
            d[name] = np.frombuffer(raw[pos:pos + nb], dtype=dt).reshape(nlat, nlon)
            pos += nb
        layers.append(d)
    land = np.frombuffer(raw[pos:pos + N], dtype="u1").reshape(nlat, nlon)
    return {"id": sid.rstrip(b"\0").decode(), "valid_unix": vt, "source": src, "attribution": attr,
            "layers": layers, "land": land}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("day")
    ap.add_argument("--out", required=True)
    ap.add_argument("--hours", default="0-23")
    ap.add_argument("--raw", default=os.path.join(os.environ.get("STW_DATA", "/data/stw"), "raw", "era5_arco"))
    a = ap.parse_args()
    d = date.fromisoformat(a.day)
    raw_dir = os.path.join(a.raw, d.isoformat())
    os.makedirs(a.out, exist_ok=True)
    lat, lon = arco.grid()
    w = arco.cell_area_weights(lat)
    ng = load_geoid(lat, lon)
    h0, h1 = (int(x) for x in a.hours.split("-"))
    man_path = os.path.join(a.out, f"manifest-{d.isoformat()}.jsonl")
    for h in range(h0, h1 + 1):
        valid = datetime(d.year, d.month, d.day, h, tzinfo=timezone.utc)
        t = arco.time_index(valid)
        snap_id = f"era5-{valid:%Y-%m-%dT%H}"
        out, land, covers, stats = build_hour(raw_dir, t, ng)
        blob, rawlen = pack(out, land, valid, snap_id)
        path = os.path.join(a.out, f"{snap_id}.stwc")
        with open(path + ".part", "wb") as f:
            f.write(blob)
        os.replace(path + ".part", path)
        # Round-trip check: cover decoded from the file vs ERA5's own lcc, mcc, hcc.
        s = read_snapshot(path)
        mae = []
        for L in range(3):
            dec = s["layers"][L]["cover"].astype(np.float64) / 255.0
            src = np.clip(covers[L].reshape(arco.NLAT, arco.NLON), 0, 1)
            err = np.abs(dec - src)
            mae.append(float((err * w[:, None]).sum() / (w.sum() * arco.NLON)))
        rec = {"id": snap_id, "file": os.path.basename(path), "bytes": len(blob), "raw_bytes": rawlen,
               "sha256": hashlib.sha256(blob).hexdigest(), "cover_mae_lmh": mae, **stats}
        with open(man_path, "a") as f:
            f.write(json.dumps(rec) + "\n")
        print(json.dumps(rec), flush=True)


if __name__ == "__main__":
    main()
