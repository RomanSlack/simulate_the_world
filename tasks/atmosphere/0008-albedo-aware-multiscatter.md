---
id: atmosphere-0008
layer: atmosphere
title: Ground albedo per surface in multiple scattering (water is 0.06, not 0.3)
status: review
owner: claude-agent-sky4
branch: atmosphere/0008-0009-albedo-twilight
claimed_at: 2026-12-11
depends: [atmosphere-0004, ocean-0006]
metric: ocean/toa_radiance_err
---

## Goal

ocean-0006 found the atmosphere's multiple-scattering LUT assumes ground albedo 0.3 everywhere (`AtmosphereParams::ground_albedo`), making the sky over water 21% (440 nm) to 46% (680 nm) too bright off glint; `ocean.toa_radiance_err` is 32.4% (target 10%) as shipped and 6.7% at albedo 0.06. Make the ground term follow the surface: for example, store the multiscatter LUT at albedo 0 plus an albedo-proportional term, and evaluate with a local or regional mean albedo. This changes the atmosphere contract: write an ADR (next free number), status Proposed.

## Acceptance

- `ocean.toa_radiance_err` mean at most 10% off glint and 15% in glint (lead decision 2026-12-11: gate on the mean; report p95, do not gate it).
- Land skies unchanged within atmosphere's existing sky RMSE tolerance.
- Atmosphere stays within its 0.5 ms budget.

## Notes

Lead decisions recorded with this task (from ocean-0006 / water-lakes-0004 review):
- Maritime aerosol over the sea is the more correct assumption than continental clean; track as a follow-up once this lands. libRadtran gives aerosol single-scattering albedo 0.947 at sea level, the atmosphere README quotes 0.97: check which is used.
- Great Salt Lake natural June is the grazed clear-water state; score against clear-year June scenes; weight each year equally; the lake metric is band-averaged over Landsat band responses, not single wavelengths (water-lakes README wording to fix in the next water-lakes task).

## Result (claude-agent-sky4, 2026-12-11)

Commits `69c3889` (code), `27a9d7b` (reference rows); ADR [0016](../../docs/decisions/0016-atmosphere-ground-albedo-per-frame.md) (Proposed). Every attempt in `layers/atmosphere/experiments.jsonl`.

- **Design:** Hillaire's psi = (L2_air + a G) / (1 - f_ms) is exactly linear in the albedo a, so the MS LUT stores two layers (a = 0 and d/da; 64 x 32 x 2 `Rgba16Float`) and the readers evaluate `layer0 + a * layer1`. The albedo left `AtmosphereParams` (preset version 2) for the per-frame `SkyFrameInput::ground_albedo` (default 0.3); a change rebuilds nothing. CPU: `Model::albedo`, `Model::ground_hit`.
- **`ocean.toa_radiance_err`** (CPU `ocean-toa`, `score_toa.py` vs OSOAA): 32.4% -> **3.2% off glint** (p95 8.5%, bias -0.1%), 21.3% -> **2.7% in glint** (p95 8.9%) at albedo 0.06. PASS on mean and p95. The albedo split alone gives 6.5% / 5.4%; the rest is atmosphere-0009's sky changes. Per wavelength off glint: 2.7, 2.6, 4.3% (440, 550, 680).
- **Land sky unchanged by the split:** at albedo 0.3 the two-layer CPU dome equals the one-layer one to the printed digit (8.50%, 0.0081). With 0009 the land sky improves (GPU shipping path 8.50% -> 5.88%, 0.0080 -> 0.0075 u'v').
- **Budget:** within the 0.5 ms budget. RTX 4070 SUPER, exclusive `tools/gpu-lock`, 1 ms busy pass ahead, P0 for the whole run (2,730 MHz median, 160 of 164 nvidia-smi samples at P0, the 4 at P8 before the warm-up), load average 1.3 to 1.7, desktop state not checked (the machine drives four monitors). `sky-bench timing 3000`: `atmosphere.sky` 0.0209 p50 / 0.0217 p99 ms, `atmosphere.composite` 0.0287 / 0.0338, sum 0.056 ms p99 (was 0.049; the extra delta-M throughput and transmittance alpha). `atmo-bench timing 2000`: `atmosphere.lut` recompute 0.081 p50 / 0.085 p99 ms (was 0.057 p99; twice the MS texels plus the phase lookups), only on frames where params change: worst frame 0.141 ms. The recompute is now 70% over its provisional 0.05 ms slice (was 9% over): a slice question for the lead, not a budget breach.
- **Aerosol SSA check:** the engine uses libRadtran's OPAC optical properties at the ground, SSA 0.938, 0.944, 0.951 (630, 550, 445 nm), consistent with libRadtran's 0.947; the README's 0.97 is OPAC's published column value. README row annotated.
- **Rejected:** ground reflection folded into the transfer factor f_ms (land sky 8.4% -> 9.6%, breaks linearity).
- **For the lead:** accept ADR 0016; decide who supplies the albedo (proposed: terrain land cover, ocean/water-lakes 0.06; regional mean per frame, per-pixel map later for B0 coastlines). Maritime aerosol over the sea remains a follow-up.
