"""Boundary-layer cumulus snapshot variant (clouds-0012, Valley View).

ERA5's cloud cover at 2012-06-25 21 UTC over Salt Lake City is a mid-level deck (KSLC:
FEW090 BKN120, TCU distant), not the fair-weather cumulus the Valley View goal asks for. This
derives a fair-weather cumulus layer from ERA5's boundary-layer fields of the same hour and
writes it as layer 0 (low) of a copy of the hour's snapshot, `<id>-blcu`:

  base  = lifting condensation level, z_sfc + 125 m/K (T2m - Td2m) (Espy; Lawrence 2005: within
          about 2% of the exact LCL for these humidities), as height above the ellipsoid,
          smoothed over land with a Gaussian of 2 cells (about 50 km) so neighbouring clouds
          share one flat base, as fair-weather cumulus do
  cover = 0.3 smoothstep(-400 m, 200 m, z_sfc + BLH - LCL) over land: cumulus where the mixed
          layer reaches its condensation level. PROVISIONAL: the 0.3 maximum and the ramp are
          chosen, not fitted (no cumulus-fraction field in ERA5); measured against KSLC METARs
          only (FEW at 21 UTC)
  top   = base + clamp(800 m + max(z_sfc + BLH - LCL, 0), 800 m, 1500 m) (humilis to
          mediocris; CAPE is 0 here). PROVISIONAL
  water = in-cloud adiabatic liquid water path 0.25 Gamma_ad H^2 (Gamma_ad = 2e-3 g/m^3/m),
          all liquid; wind kept from the ERA5 low layer
The mid layer is removed (`--keep-mid` keeps it); the high layer is ERA5's.

  python bl_cumulus.py 2012-06-25 21 --snapshots $STW_DATA/derived/clouds/snapshots
"""
from __future__ import annotations

import argparse
import json
import os
from datetime import datetime, timezone

import numpy as np

import arco
from build_snapshot import (decode_height, encode_height, encode_wp, geometric_ellipsoidal,
                            load_geoid, pack, read_snapshot, G0)


def smoothstep(a, b, x):
    t = np.clip((x - a) / (b - a), 0.0, 1.0)
    return t * t * (3 - 2 * t)


def gauss_land(f, land, sigma_cells=2.0):
    """Gaussian smoothing of f over land cells only (longitude wraps, latitude clamps)."""
    r = int(3 * sigma_cells)
    k = np.exp(-0.5 * (np.arange(-r, r + 1) / sigma_cells) ** 2)
    def sep(a):
        a = sum(k[i] * np.roll(a, i - r, axis=1) for i in range(2 * r + 1))
        pad = np.pad(a, ((r, r), (0, 0)), mode="edge")
        return sum(k[i] * pad[i:i + a.shape[0]] for i in range(2 * r + 1))
    w = land.astype(np.float64)
    return sep(f * w) / np.maximum(sep(w), 1e-9)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("day")
    ap.add_argument("hour", type=int)
    ap.add_argument("--snapshots", required=True)
    ap.add_argument("--raw", default=os.path.join(os.environ.get("STW_DATA", "/data/stw"), "raw", "era5_arco"))
    ap.add_argument("--keep-mid", action="store_true")
    a = ap.parse_args()
    d = datetime.fromisoformat(a.day).replace(hour=a.hour, tzinfo=timezone.utc)
    raw_dir = os.path.join(a.raw, d.date().isoformat())
    t = arco.time_index(d)
    get = lambda v: arco.decode(v, arco.fetch_raw(v, t, cache_dir=raw_dir)).astype(np.float64)  # noqa: E731
    src_id = f"era5-{d:%Y-%m-%dT%H}"
    s = read_snapshot(os.path.join(a.snapshots, f"{src_id}.stwc"))
    T, Td = get("2m_temperature"), get("2m_dewpoint_temperature")
    blh = get("boundary_layer_height")
    zs = get("geopotential_at_surface") / G0
    land = get("land_sea_mask") > 0.5
    lat, lon = arco.grid()
    ng = load_geoid(lat, lon)
    lcl = zs + 125.0 * np.maximum(T - Td, 0.0)
    over = (zs + blh) - lcl
    lcl_s = gauss_land(lcl, land)
    over_s = gauss_land(over, land)
    base = geometric_ellipsoidal(lcl_s * G0, ng)  # geopotential height -> height above ellipsoid
    depth = np.clip(800.0 + np.maximum(over_s, 0.0), 800.0, 1500.0)
    top = base + depth
    cover = np.where(land, 0.3 * smoothstep(-400.0, 200.0, over_s), 0.0)
    wp = 0.25 * 2e-3 * depth ** 2
    L0 = dict(s["layers"][0])
    L0["cover"] = np.rint(cover * 255).astype("u1")
    L0["base"] = encode_height(base)
    L0["top"] = encode_height(top)
    L0["wp"] = np.where(cover > 0.5 / 255, encode_wp(wp), 0).astype(L0["wp"].dtype)
    L0["ice"] = np.zeros_like(L0["ice"])
    layers = [L0, dict(s["layers"][1]), dict(s["layers"][2])]
    if not a.keep_mid:
        layers[1]["cover"] = np.zeros_like(layers[1]["cover"])
    out = {L: {k: np.ascontiguousarray(v) for k, v in layers[L].items()} for L in range(3)}
    snap_id = f"{src_id}-blcu"
    blob, _ = pack(out, s["land"], d, snap_id)
    path = os.path.join(a.snapshots, f"{snap_id}.stwc")
    with open(path + ".part", "wb") as f:
        f.write(blob)
    os.replace(path + ".part", path)
    # Report around the Valley View standpoint (+-1 deg).
    i, j = int(round((90 - 40.70) / 0.25)), int(round((-111.86 % 360) / 0.25))
    bi, bj = slice(i - 4, i + 5), slice(j - 4, j + 5)
    m = land[bi, bj]
    rep = {"id": snap_id, "from": src_id, "mid_removed": not a.keep_mid,
           "box_cover_mean": float(cover[bi, bj].mean()),
           "box_base_m_ellipsoid_p10_p50_p90": [float(np.percentile(decode_height(L0["base"][bi, bj])[m], q)) for q in (10, 50, 90)],
           "box_depth_m_median": float(np.median(depth[bi, bj][m])),
           "node_lcl_raw_msl": float(lcl[i, j]), "node_T_Td_C": [float(T[i, j] - 273.15), float(Td[i, j] - 273.15)]}
    print(json.dumps(rep))


if __name__ == "__main__":
    main()
