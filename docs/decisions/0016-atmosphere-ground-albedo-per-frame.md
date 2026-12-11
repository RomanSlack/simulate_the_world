# ADR 0016: Atmosphere ground albedo per frame (two-layer multiple-scattering LUT), and the delta-M sky

**Status:** Accepted (2026-12-11, claude-lead under standing delegation). Albedo suppliers: ocean and water-lakes publish water albedo (0.06), ecology publishes land albedo; default 0.3 until a supplier exists. LUT rebuild slice raised to 0.1 ms (rebuild frames only). Layered density profile (aerosol first) approved, folded into atmosphere-0006.
**Date:** 2026-12-11
**Affects:** `atmosphere` (contract: `AtmosphereParams`, `atmosphere.multiscatter_lut`, `atmosphere.transmittance_lut` alpha, `SkyFrameInput`), `ocean` and `water-lakes` (suppliers of the albedo over water), `terrain` (supplier over land), `lighting-gi` (reads the same albedo later)

## Context

The atmosphere's multiple-scattering (MS) LUT (Hillaire 2020) folds the light reflected by the ground into the multiply scattered field. It was built for one albedo, `AtmosphereParams::ground_albedo = 0.3`, everywhere. ocean-0006 measured the cost against OSOAA: over the sea (diffuse albedo 0.06, Payne 1972; Jin et al. 2004) the top-of-atmosphere radiance off glint is 21% (440 nm) to 46% (680 nm) too bright, `ocean.toa_radiance_err` 32.4% against a 10% target. Water, snow (0.8), forest (0.1) and desert (0.35) all sit under the same sky, and `AtmosphereParams` is a world constant (hashed into determinism), so the albedo cannot live there.

Hillaire's MS term is psi = (L2_air + a G) / (1 - f_ms), where L2_air is second-order light from the air, G the sunlit ground seen from the texel (times 1/pi), a the albedo and f_ms the transfer factor. f_ms has no ground term, so psi is **exactly linear** in a. Folding ground reflection into f_ms as well was tried (atmosphere-0009 experiments): it breaks the linearity and made the land sky worse (8.4% to 9.6% luminance RMSE), so the linear form is kept.

atmosphere-0009, done in the same branch, changed the same LUT and the sky integral (all numbers in `layers/atmosphere/experiments.jsonl`, 2026-12-11):
- the MS LUT's 32 linear texels in cos sun zenith (3.7 deg apart) made the sky at sun -4 deg 35% too bright by interpolation alone;
- Hillaire's isotropic phase for the first scattering of sunlight loses 20 to 25% of the second-order light at sun 2 to 5 deg (brute-force check, `sky-bench second-order`);
- the forward-peaked aerosol phase (13% of OPAC scattering inside 10 deg) is treated as real extinction for light that scatters again, which darkens the horizon band 13 to 16% against MYSTIC.

## Decision

1. **Ground albedo is a per-frame input, not a world parameter.** `AtmosphereParams::ground_albedo` is removed (preset versions 1 to 2). `SkyFrameInput::ground_albedo: [f32; 3]` carries the mean diffuse albedo of the region under the camera, linear Rec.709 channels at 630/550/445 nm. Default `DEFAULT_GROUND_ALBEDO = 0.3` until suppliers exist. Changing it costs nothing: no LUT rebuild.
2. **`atmosphere.multiscatter_lut` becomes 64 x 32 x 2 layers `Rgba16Float` (array).** Layer 0: psi at albedo 0; layer 1: d psi / d albedo. Readers evaluate `layer0 + albedo * layer1` (shader `multiscatter_h`, CPU `Luts::multiscatter`). The cos-sun-zenith axis is quadratic, mu = t |t| with t = 2x - 1 (`ms_mu_from_unit` / `ms_unit_from_mu` in `atmosphere.slang` and `model.rs`), which puts the texels where psi changes fastest, around the horizon. 64 quadratic texels are within 1 point of a 512 x 128 linear LUT at sun -4 deg.
3. **Delta-M truncation of the aerosol forward peak, with the TMS correction (Nakajima and Tanaka 1988).** The fraction f of aerosol scattering inside `FORWARD_PEAK_DEG = 10` deg (0.13 for the OPAC table, computed from the phase table, carried in `AtmosphereGpu::misc.xyz`) is taken out of the extinction for in-scattered sky light: along the view ray, along the sun path of scattered light, and in the MS LUT (whose first scattering of sunlight now uses the real, truncated phase). Single scattering keeps the full phase. The direct sun, transmittance queries and the ground seen through the air keep the true extinction. To evaluate this, the transmittance LUT's **alpha channel now holds ln(aerosol density integral in km)** (it was a constant 1.0), read by `transmittance_dm_from_lut`. rgb is unchanged.
4. **CPU model:** `Model::albedo` (per frame) and `Model::ground_hit` (off when the caller adds the surface itself, as `ocean-toa` does) replace the params field.
5. **Who supplies the albedo:** a regional mean, one value per frame, from the surface layers through their published outputs. Proposed: `terrain` (land cover albedo), `ocean` / `water-lakes` (0.06 diffuse water), and later snow and ice. Until the composition code exists, the app sets it; the default stays 0.3.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| A second MS LUT built for water | Two fixed albedos; snow, forest and desert still wrong. The two-layer form is exact for every albedo at the same memory |
| Albedo in `AtmosphereParams`, rebuild the LUT when it changes | Albedo is a property of the place, not the world: it would change the world hash per frame and rebuild LUTs while flying over a coastline |
| Per-pixel albedo map for the MS term | Right answer for B0 orbit views (the sky over a coast differs by side). Later: the LUT layers make it a per-pixel blend, no new LUT. Needs a regional albedo texture contract from terrain/ocean |
| Ground reflection inside f_ms | Measured worse (land sky 8.4% to 9.6%) and breaks exact linearity |
| 512 x 128 linear MS LUT | Same twilight result as 64 x 32 quadratic at 32x the texels |
| Delta-M with exact single scattering only for Mie (true extinction for the single-scattering term) | Measured: sky 9.0%, horizon vs MYSTIC 17%; the standard TMS form (scaled extinction everywhere for scattered light) is what matches |
| Truncation angle 15 deg (f = 0.21) | Better at sun 5 to 30 deg, 5.6% too bright at 60 deg; 10 deg chosen on physical grounds (the radiance field is smooth over 10 deg), not tuned |

## Consequences

- Measured (CPU path, the GPU path agrees within 0.4% rms): `ocean.toa_radiance_err` 32.4% to **3.2% off glint** (p95 8.5%) and 21.3% to **2.7% in glint** at albedo 0.06. Sky over land (albedo 0.3): luminance RMSE 8.50% to **5.9%**, u'v' 0.0081 to 0.0075; twilight 36.9% to **19.5%**; horizon band (view zenith 75 to 89.5 deg) vs MYSTIC 16.4% to 6.9% at sun 5 deg; diffuse irradiance at sun 5 deg -7.6% to -1.6%.
- The MS LUT recompute costs twice the texels (64 x 32 x 2 outputs from the same 64-thread kernel per texel), only on frames where params change: 0.057 -> 0.085 ms p99 on the RTX 4070 SUPER (over its provisional 0.05 ms slice; worst frame 0.141 ms against the 0.5 ms budget). Sky + composite 0.049 -> 0.056 ms p99.
- Every reader of `atmosphere.multiscatter_lut` must bind it as a 2D array and apply the albedo. Every reader of the transmittance LUT's alpha (none before this) gets the aerosol column.
- `AtmosphereParams` hash changes (preset version 2): any cached artefact keyed on it regenerates.
- Surface layers gain an obligation: publish a regional diffuse albedo. Until they do, scenes over water need the app to set 0.06.
- Delta-M couples the forward fraction to the phase table: a new aerosol (maritime, follow-up) recomputes f automatically.

## How we would know we were wrong

- `ocean.toa_radiance_err` off glint rises above 10% with the albedo supplied, or the error grows with view zenith (the open ocean-0006 trend) in a way a per-pixel albedo would fix: then the regional mean is too coarse.
- A mixed coast/sea B0 view shows a visible sky discontinuity or colour error at the coastline: then move to the per-pixel albedo map.
- Spectral or MYSTIC checks at other sun elevations or aerosols show delta-M overshooting (sky too bright at high sun, as f = 0.21 did): revisit the truncation angle.
