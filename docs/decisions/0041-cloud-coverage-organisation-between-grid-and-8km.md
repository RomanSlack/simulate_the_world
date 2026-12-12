# ADR 0041: Cloud organisation between the ERA5 grid and 8 km (coarse coverage octaves, optional observed conditioning)

**Status:** Accepted (2026-12-12, lead under owner delegation; order: A, then C (orographic) as the primary path, B optional)
**Date:** 2026-12-12
**Affects:** `clouds` (the shared density field: `cl_coverage`, calibration, the snapshot's GPU columns, the parameter block), the clouds-0016 shadow pass and the dynamics work (they read the field through `cl_layer_sigma`, so they follow without code changes, but their data layout moves), `data-pipeline` (only for option B: satellite cloud masks), `bench` (held-out references)

## Context

Owner request 2026-12-12: the clouds from orbit look wrong, and the cloud field must be one field from space to the ground. Research and diagnosis: `docs/research/clouds-orbit-to-ground.md`. Scorecard: `layers/clouds/tools/orbit/` (clouds-0021).

The coverage field today is ERA5 cover per 0.25 deg node (about 28 km, bilinear) thresholded against 3D coverage noise with octaves of 8, 4, 2 and 1 km (`noise.rs COVER_LAMBDA_M`, amplitudes 1, 0.6, 0.36, 0.216), calibrated per node so that each cell's generated cover equals ERA5's (`calibrate.rs`; MAE 0.0004, max 0.06). Between the 28 km grid and the 8 km octave there is **no structure at all**. A cell with ERA5 cover 0.4 becomes a uniform scatter of 8 km blobs. Real cloud fields have most of their variance at the largest scales:
- cloud sizes follow n(l) ~ l^-1.66 from 0.1 to over 1,000 km (Wood and Field 2011);
- reflectance spectra follow about k^-5/3 down to about 0.3 km (Davis et al. 1997);
- 10 to 50 km mesoscale cells, cloud streets and anvils dominate every satellite image.

That gap is visible as the speckled grey texture from 1,000 to 60 km (gallery 1433; scorecard: engine cells per 10^4 km^2 and spectral slope vs MODIS and GOES, clouds-0021 log).

clouds-0021 step 1 (no contract change) fixes how a coarse pixel *mixes* cloud and clear air. It cannot create structure the field does not have. This ADR is about the field.

## Decision

**A. Coarse coverage octaves (the base field, every date).**
- Add three coverage octaves with wavelengths 64, 32 and 16 km to each layer's coverage noise. Their amplitudes continue a power law matched to the observed spectrum: the existing octaves fall by 0.6 per halving of wavelength, which is about k^-0.74 in amplitude, or k^-2.5 in 2D power. The coarse octaves get the slope that brings the engine's scorecard `psd_slope` and cell-size slope to the MODIS and GOES values at 1,000 and 300 km, fitted once and fixed.
- Calibration keeps its contract: every 0.25 deg cell's generated cover equals ERA5's (`clouds.cover_vs_source` gates unchanged: MAE <= 0.03, max <= 0.10). The states grow from 5 (0 to 4 octaves resolved) to 8. The per-node offsets keep their meaning (one for the coarsest resolved state, one shared by the finer states, which average out within a cell), plus one for the 16 km state if the residual needs it (measured, not assumed).
- Layout, appended so that nothing existing moves:
  - the 9 new octaves' parameter records (3 per layer, 15 words each) go after the billow octaves (`PARAM_WORDS` +135, `CL_PARAM_VEC4` 177 to 211);
  - at most one more offset per layer and node (cl_columns 8 to 9 slices, +8.3 MB as f16);
  - the calibration cache becomes `STWCAL2`.
- Signatures of `cl_column`, `cl_col_layer`, `cl_layer_sigma`, `cl_height` and `cl_dcov` do not change.
- Noise periods: the 64 km octave samples the existing 128^3 volume with a period of at least 1,024 km (the tiling repeat must exceed the view at 3,000 km; checked with the scorecard's spectrum for a peak at the period).

**C. Orographic conditioning of A (every date, over land).** MODIS on the snapshot day (gallery 2152, 300 km row) shows the Wasatch and Uinta cumulus lined up along the ranges, while the engine's are uniform noise. Summer daytime convection starts over ridges (elevated heating) and on the windward side of the flow. The terrain is in the engine for every date. So the coarse octave sum gets a bias, the band-passed (16 to 64 km) terrain elevation anomaly, weighted by the ERA5 convective indicators (CAPE, boundary-layer height, already fetched for clouds-0012) and fitted on the scorecard. Calibration still sets each cell's cover, so C only moves cloud within a cell toward the ridges. It needs `terrain` elevation at 1 to 4 km resolution, which the planet-scale terrain pages already hold: a read of a published output, no new contract.

**B. Observed conditioning (optional, where an observation exists, after A).**
- Where a satellite cloud mask exists within a tolerance of the world instant, the coarse octaves (16 to 64 km) are conditioned on it. Sources: GOES-East or West ABI clear-sky mask, 2 km, every 5 to 10 min, 2017 onward; MODIS Terra or Aqua, 1 km, twice a day, 2000 onward.
- Conditioning means: the observed mask's signed distance to its edge, low-passed at 16 km and scaled to the octaves' variance, replaces the coarse octave sum. ERA5 still sets the cover per cell through the calibration, unless the owner chooses "observed cover wins" (then ERA5 keeps heights, water and phase, and the observation sets cover per cell).
- It is stored as one more pipeline product per instant (`stw.clouds.obsmask/1`, a few MB per hour regionally), never as an image the renderer draws.
- Without an observation, or outside the tolerance, the field is A. Same calibration, same code path.

**Order:** A first (needed for every date, including future and synthetic ones), then C, each measured on the scorecard (cell sizes, spectrum, the 8 x 8 block correlation with MODIS where the clouds are). B is a separate task, and its acceptance needs the human decision below.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| More ERA5 resolution (0.1 deg products, km-scale models) | ERA5 is 0.25 deg; km-scale global reanalyses do not exist for 1991 to 2020. A storm-resolving model run (ICON, SCREAM, 2.5 to 5 km) for one day is possible later; still needs A below 5 km |
| Stochastic weather generator for organisation (cells, streets) | Unsolved; would not match a real day |
| Satellite reflectance or optical depth as the coverage texture | Principle 3 (no satellite imagery as texture); contrails and ship tracks included; swath gaps. B uses a binary mask only to place ERA5's cover |
| B instead of A | No observation exists for pre-2017 geostationary 2 km data, for night (visible mask), for future or synthetic dates; the scorecard would compare the field against its own input (circular) |
| Do nothing at the field level, only fix mixing (clouds-0021 step 1) | Step 1 fixes brightness and contrast, not the missing 10 to 50 km structure |

Lead's proposal (2026-12-12), B as the primary path, weighed:
- For: it makes the field match what a satellite actually saw, which is literally the owner's sentence.
- Against, as the primary path:
  - README Decision 1 rejected satellite retrievals as input, and that decision would need a human to revisit it.
  - Contrails appear in ABI masks over the US (Natural Present: no human-made clouds), so the mask needs a linear-feature filter or an accepted error.
  - Evaluation must be held out (input GOES-West, score against MODIS or GOES-East at another view angle), or the scorecard's "where" metrics become meaningless.
  - Visible masks do not exist at night, and IR masks miss low cloud over cold ground.

Hence B as conditioning on top of A, not a replacement.

## Consequences

- One shared change to the field, coordinated through the lead with clouds-0016 (shadows) and the dynamics work. Their code does not change; their data layout and calibration cache do.
- Calibration time grows with the number of states: about 13 min today on 4 desktop threads, so about 20 to 25 min (estimate) per snapshot.
- Every snapshot hour (hourly dynamics) needs a calibration; this pushes the open question of running calibration on the GPU at load (README open question 10).
- Coarse octaves change the field everywhere, including Valley View and the owner view, because clouds move: the look of today's cumulus at a given place changes. Those profiles must be re-checked, and their goals re-scored, after A.
- B adds a pipeline product, a tolerance rule (ADR 0020 style: GOES 15 min, MODIS 1 h) and a held-out reference set.

## How we would know we were wrong

- After A, the scorecard's cell-size and spectral slopes at 1,000 and 300 km do not move toward MODIS and GOES, or the cross-scale IoU drops: organisation is not the missing piece.
- `clouds.cover_vs_source` cannot hold max 0.10 with the coarse octaves (cells smaller than 64 km cannot be calibrated): the octave amplitudes must shrink, or calibration must move to a finer unit.
- With B, held-out agreement (MODIS vs the engine where GOES conditioned it) is no better than A's: the observation adds cost without fidelity.
