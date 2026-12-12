---
id: water-lakes-0010
layer: water-lakes
title: "Top-of-atmosphere glint reference over Gilbert Bay (Sentinel-2 L1C with per-scene ERA5 wind)"
status: open
owner:
branch:
claimed_at:
depends: [water-lakes-0005]
metric: lakes.glint_toa_err
---

## Goal

Measure the Great Salt Lake's sun glint, separated from atmospheric correction, so the lake's slope variance can be tested against data instead of a biased reference. Step A of water-lakes-0005 found the engine's GSL overpass colour 2.0x too bright in red, but the Landsat L2 reference over Gilbert Bay has a negative median NIR Rrs (B5 -0.0017 /sr), so LaSRC over-subtracts and glint cannot be told from that bias (README, "Wind and slope variance").

## Context

- Sentinel-2 MSI L1C (TOA reflectance, Copernicus, free; also on AWS/Planetary Computer) over the open-water boxes of `bench/refs/public/lakes/gsl_open_water_polygons.json`, all months, preferring dates with natural salinity (13 to 17 wt%, `gsl_south_arm_salinity.csv`).
- Per scene: sun and view geometry from the granule metadata (Sentinel-2's view zenith varies across the swath, which gives a glint gradient within one scene), ERA5 10 m wind at the overpass hour at the lake cell (`tools/wind_clim.py` fetches ERA5 via Open-Meteo; extend it to arbitrary dates).
- Glint lives in the NIR and SWIR bands (B8A, B11, B12) where clear brine leaves almost nothing; TOA minus a Rayleigh and aerosol path radiance (6S or OSOAA, ocean-0006) gives surface glint plus residual. The glint's angular width across the swath constrains slope variance directly, independent of the absolute calibration.
- No data in git; manifests and a small per-scene table only.

## Acceptance criteria

- Per scene: retrieved total slope variance (from the across-swath glint profile) vs the engine's model (Cox-Munk x fetch factor x any hypersaline damping) at the scene's ERA5 wind; table and plot in the README, gallery copy.
- `lakes.glint_toa_err` defined and measured: median relative error of slope variance over at least 10 scenes, target <= 25% (provisional).
- States whether the step A finding (GSL smoother than clean Cox-Munk) holds once atmospheric correction is out of the loop.
