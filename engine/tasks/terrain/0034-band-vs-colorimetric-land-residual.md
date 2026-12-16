---
id: terrain-0034
layer: terrain
title: "Land residual of band-as-channel vs colorimetric albedo (ADR 0034 falsification test)"
status: open
owner:
branch:
claimed_at:
depends: []
metric: terrain/albedo_convention_residual
---

## Goal

Measure how far terrain's band-as-channel albedo (MODIS bands 1 / 4 / 3 and HLS B4 / B3 / B2 used directly as linear R, G, B; ADR 0016) is from the colorimetric Rec.709 colour of the same surfaces, per ecology community. This is the test that decides ADR 0034 (Proposed): if every community's residual is under 3% per channel, band-as-channel stays for land and only water changes; otherwise terrain gets a per-community 3x3 band-to-colorimetric matrix.

## Context

ADR 0034 (`docs/decisions/0034-one-colour-convention-for-measured-reflectance.md`). Over water the gap is 1.20 to 1.44 (red) and 0.59 to 0.80 (blue), measured on the lake IOP spectra (water-lakes-0009). For land it has not been measured. CPU only, no GPU.

- Spectra: USGS Spectral Library v7 (splib07, public domain) and ECOSTRESS spectral library (public); pick soils, rock types of the AOI (geology layer's classes), dry and green grass, sagebrush, Gambel oak, maple, aspen and conifer needles/canopy, snow. Data under `$STW_DATA/raw/spectral_libraries/`, manifests in git, nothing large in git.
- Band responses: MODIS Terra bands 1, 3, 4 and Landsat 8/9 OLI B2 to B4 (the lake tools already read `oli_rsr_b234.csv`), Sentinel-2 MSI B2 to B4 for HLS S30.
- Colorimetric: `stw_ocean::bio::band_effective` (Rec.709 colour matching under the TSIS sun), the reference convention ADR 0034 proposes.
- Mix spectra per community with the cover shares from ecology's field (`index.json` `metrics.community_june_hls` has the per-community medians to check against).

## Acceptance criteria

- Per community and channel: colorimetric / band-as-channel ratio, for MODIS and HLS band sets, in terrain's README metrics table and `index.json`.
- A fitted 3x3 per community (least squares over its spectra) with its residual, and the identity's residual, so the ADR's 3% rule can be applied.
- A short result note appended to ADR 0034's Context (numbers only; the decision stays with the human).
