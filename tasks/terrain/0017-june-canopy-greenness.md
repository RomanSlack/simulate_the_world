---
id: terrain-0017
layer: terrain
title: "June mountain slopes as green as the photos: finer albedo source and the Gambel oak fit"
status: review
owner: claude-agent-colour2
branch: terrain/0017-june-canopy-greenness
claimed_at: 2026-12-11
depends: [terrain-0016]
metric: lower-slope CIELAB at the vv014 viewpoint vs vv014 (now L 44.7 a -2.2 b +14.0 vs L 33.5 a -9.1 b +12.6)
---

## Goal

After terrain-0016 the June Wasatch slopes are only slightly green. The terrain-0016 measurements:
- At the vv014 viewpoint (Mount Olympus, 5.5 km, `stw --stand 40.656,-111.835,92,11 --fov 16.3 --eye 10 --utc 2008-06-12T00:52`), the lower slopes are a* -2.2 against -9.1 in the photo, so haze is not the cause.
- On the west face the level 18 pages average g/r 1.09 (linear), the same as MODIS 500 m (1.04). Their greenest tenth reaches 1.36, which matches the photo (1.32).

## Suspects, in order

1. **500 m mixing.** A MODIS pixel averages dense oak, maple and conifer with rock and dry grass. A 30 m June source would resolve this: Landsat 8/9 surface reflectance or Sentinel-2 L2A (both anonymous on Planetary Computer), as a median of clear June scenes. It can either replace the level 15 to 18 targets in the AOI or sharpen the community model.
2. **The Gambel oak community fits tan** (June 0.160 / 0.141 / 0.085, g/r 0.88), while bigtooth maple (g/r 1.57) and aspen (1.40) fit green. The BpS footprint is the potential vegetation; in the foothills that land is now cheatgrass and dry grass, which are brown by late June. Fit only pixels whose NDVI shows live shrub canopy, or take the oak albedo from 30 m pure pixels. Coordinate with ecology-0009, which puts BpS oak under the city.
3. **The render path loses about 15% of g/r** (pages about 1.07, image 0.905, under a low warm sun with fixed white balance). Hand this to camera-optics and atmosphere with a measurement; do not fix it here.

## Acceptance

- Lower-slope a* at the vv014 viewpoint within 3 of the photo, with L closer to it. Valley View before/after in the gallery.
- albedo_err reported against held-out 30 m pixels.

## Result (claude-agent-colour2, 2026-12-11)

- New set v3-june: HLS v2.0 June 30 m reflectance in the AOI, field v2, preferred by `AlbedoStore::SEASONS`.
- HLS against MODIS at 500 m:
  - per-band gain 0.97 / 0.98 / 0.88
  - calibrated RMSE 0.016 / 0.015 / 0.012
  - median g/r 0.96 for HLS, 0.97 for MODIS
- Community model on 33 m cells:
  - held-out RMSE 0.041 / 0.031 / 0.023, against 0.060 / 0.045 / 0.034 for a constant
  - year-to-year floor against June 2023: 0.029 / 0.024 / 0.020
- Gambel oak:
  - the fit (g/r 0.90) matches its pure cells (0.87; median NDVI 0.35; only 28% have NDVI >= 0.5)
  - dense oak cells are g/r 1.09
  - canopy field spectra are g/r 1.3 to 1.7 (no Gambel oak spectrum is public)
- Acceptance is not met. At the vv014 viewpoint, lower-slope a* is -4.6 against -9.1 in the photo; L is 44 against 34.
  - The 30 m data rule out the albedo mean as the cause.
  - The render loses 11 to 20% of g/r to the illuminant without white balance (camera-optics-0003).
  - Canopy darkness and contrast belong to the stand shaders (trees-conifer-0015). Per-community NDVI and albedo are in `index.json` `metrics.community_june_hls`.
